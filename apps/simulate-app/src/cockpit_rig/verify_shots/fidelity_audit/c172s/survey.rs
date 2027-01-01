//! Reproduce owner survey cameras without shipping the photographs.
//! Poses use right, down, forward in the stationary, installed USD frame.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::DVec3;
use serde::Deserialize;
use sim_core::ControlInputs;
use sim_maplibre::UsdAircraftAsset;
use sim_render::{Camera, CameraPose};
use sim_scenario::{OperatorViewportMode, SimTimeScale};

use super::super::super::vehicle_views::draw_camera_lit;
use super::super::{FreeFlightVehicle, audit_sun, model_to_body};
use super::{AppSimError, SpawnMode, VerifyHarness, candidate, out_dir, settle, spawn};

/// A selected livery on the same airframe used for detail and photo shots.
pub(super) struct Mounted {
    /// Live offscreen simulation and submitted scene.
    pub(super) h: VerifyHarness,
    /// Model mounted on both the selected vehicle and its renderer.
    pub(super) model: Arc<UsdAircraftAsset>,
    /// Tail used for the panel-specific reference shots.
    pub(super) tail: String,
}

/// Start the aircraft at the threshold and allow the rigid body to settle.
pub(super) fn mount() -> Result<Mounted, AppSimError> {
    mount_at(super::SHOT_SIZE)
}

fn mount_at(size: [u32; 2]) -> Result<Mounted, AppSimError> {
    let mut h = VerifyHarness::with_size(size)?.ok_or_else(|| AppSimError::Screenshot {
        detail: "C172S detail shots require an offscreen GPU".to_owned(),
    })?;
    h.flight.select_vehicle(FreeFlightVehicle::JsbsimC172)?;
    h.rig
        .supervisor_mut()
        .set_free_aerodrome(sim_scenery::AerodromeId::NewarkKewr);
    h.rig.set_show_instruments(false);
    h.rig.set_show_conformal_hud(false);
    h.rig.set_hide_cockpit_controls(false);
    h.rig
        .supervisor_mut()
        .set_viewport_mode(OperatorViewportMode::Chase);
    let tail = match std::env::var("SIMULATE_C172_TAIL") {
        Ok(tail) => tail,
        Err(std::env::VarError::NotPresent) => "n642sp".to_owned(),
        Err(error) => return Err(invalid(error)),
    };
    let mut model = candidate(&tail)?;
    if let Some(value) = std::env::var_os("SIMULATE_C172_SURVEY_FLASH_M") {
        let range = value
            .to_str()
            .ok_or_else(|| invalid("invalid flash range"))?
            .parse::<f32>()
            .map_err(invalid)?;
        if !(0.0..=2.0).contains(&range) {
            return Err(invalid("unit flash range must be 0 to 2 m"));
        }
        Arc::make_mut(&mut model).set_survey_flash_range_m(range);
    }
    if let Some(value) = std::env::var_os("SIMULATE_C172_SURVEY_WATER") {
        let fraction = value
            .to_str()
            .ok_or_else(|| invalid("invalid survey water"))?
            .parse::<f32>()
            .map_err(invalid)?;
        if !(0.0..=1.0).contains(&fraction) {
            return Err(invalid("survey wetness must be zero to one"));
        }
        Arc::make_mut(&mut model).set_survey_water(fraction);
    }
    // The conventional engine instruments follow the livery the flight wears.
    h.flight
        .select_livery_candidate("c172s", &tail, Arc::clone(&model))?;
    let parked = match std::env::var("SIMULATE_C172_SURVEY_RAMP") {
        Err(std::env::VarError::NotPresent) => false,
        Ok(v) if v == "1" => true,
        Ok(v) if v == "0" => false,
        _ => return Err(invalid("survey ramp must be 0 or 1")),
    };
    if parked {
        spawn(&mut h, SpawnMode::Ramp)?;
        settle(&mut h, 10)?;
        let at_rest = h.flight.display_articulation();
        assert!(!at_rest.engine_running && !at_rest.starter_engaged);
        assert_eq!(at_rest.lights.landing_light_norm, 0.);
        assert!(at_rest.propeller_rpm < 1.);
        assert_eq!(at_rest.lights.beacon_flash_norm, 0.);
    } else {
        spawn(&mut h, SpawnMode::Threshold)?;
        settle(&mut h, 30)?;
    }
    let maps = h.rig.maps_mut().ok_or_else(|| AppSimError::Screenshot {
        detail: "C172S shot missing the aircraft renderer".to_owned(),
    })?;
    maps.truth_mut()
        .set_ownship_livery_asset(Arc::clone(&model))?;
    Ok(Mounted { h, model, tail })
}

#[derive(Deserialize)]
struct View {
    eye: [f64; 3],
    axes: [[f64; 3]; 3],
    f: f64,
    size: [u32; 2],
    #[serde(default)]
    exterior: bool,
    /// Pilot wheel and column in stick units, in roll then pitch order.
    #[serde(default)]
    yoke: [f64; 2],
    /// Parked pitch trim in normalized JSBSim units, positive nose down.
    #[serde(default)]
    pitch_trim: f64,
    /// Elevation above the local horizon. Leave out for the standard sun.
    #[serde(default)]
    sun_elevation_deg: Option<f64>,
}

fn invalid(detail: impl ToString) -> AppSimError {
    AppSimError::Screenshot {
        detail: detail.to_string(),
    }
}

impl View {
    fn check(&self) -> Result<(), AppSimError> {
        let [right, down, forward] = self.axes.map(DVec3::from);
        if !DVec3::from(self.eye).is_finite()
            || ![right, down, forward]
                .into_iter()
                .all(|v| v.is_normalized())
            || right.dot(down).abs() > 1e-5
            || right.cross(down).distance(forward) > 1e-5
            || !self.f.is_finite()
            || self.f <= 0.0
            || self.size.contains(&0)
            || self
                .sun_elevation_deg
                .is_some_and(|e| !(-90.0..=90.0).contains(&e))
            || !(-1.0..=1.0).contains(&self.pitch_trim)
            || self.yoke.iter().any(|axis| !(-1.0..=1.0).contains(axis))
        {
            return Err(invalid("invalid survey camera"));
        }
        Ok(())
    }

    fn sun(&self, h: &VerifyHarness) -> DVec3 {
        let standard = audit_sun(h);
        let Some(deg) = self.sun_elevation_deg else {
            return standard;
        };
        let eye = h.flight.display_vehicle_state().position_ecef;
        let up = sim_geo::LocalFrame::at(&sim_geo::ecef_to_geodetic(eye)).up();
        let (height, reach) = deg.to_radians().sin_cos();
        let flat = standard - up * up.dot(standard);
        up * height + flat.normalize() * reach
    }

    fn hold(&self, h: &mut VerifyHarness, locked: bool) -> Result<(), AppSimError> {
        let [roll, pitch] = self.yoke;
        let at = h.flight.display_articulation();
        if locked && (at.engine_running || at.starter_engaged || pitch >= 0.) {
            return Err(invalid(
                "parked pin needs a stopped engine and forward column",
            ));
        }
        let [_, pitch_trim, _] = at.cockpit.trim_norm;
        if pitch_trim != self.pitch_trim {
            h.flight.update_system_controls(|sys| {
                let [lateral, _, yaw] = sys.trim_norm;
                sys.trim_norm = [lateral, self.pitch_trim, yaw];
            });
        }
        if [at.cockpit.roll_norm, at.cockpit.pitch_norm] != self.yoke
            || pitch_trim != self.pitch_trim
        {
            let held = ControlInputs {
                pitch,
                roll,
                ..ControlInputs::default()
            };
            h.flight.advance_by(0.1, held, SimTimeScale::RealTime)?;
            let controls = h.flight.display_articulation().cockpit;
            assert_eq!([controls.roll_norm, controls.pitch_norm], self.yoke);
            let [_, observed, _] = controls.trim_norm;
            assert!((observed - self.pitch_trim).abs() < 1e-6);
        }
        Ok(())
    }

    fn camera(&self, h: &VerifyHarness) -> Camera {
        let [right, down, forward] = self.axes.map(DVec3::from);
        let [width, height] = self.size;
        // Roll a vertical shot clockwise on the 16:9 target. The matching
        // pass undoes that roll, the principal offset and distortion in
        // one sample. A small overscan keeps the four corners available.
        let up = if width < height { -right } else { -down };
        let fov_y_rad = 2.0 * (0.54 * f64::from(width.min(height)) / self.f).atan();
        let state = h.flight.display_vehicle_state();
        let to_ecef = |p| state.attitude * model_to_body(p);
        let origin = h.flight.model_origin_from_cg_frd_m();
        let eye = state.position_ecef + state.attitude * origin + to_ecef(self.eye.into());
        Camera {
            pose: CameraPose::looking(eye, to_ecef(forward), to_ecef(up)),
            fov_y_rad,
            near_m: 0.005,
        }
    }
}

#[test]
#[ignore = "draw the measured poses in SIMULATE_C172_SURVEY under SIMULATE_VERIFY_OUT"]
fn render_c172_survey() -> Result<(), AppSimError> {
    let Some(dir) = out_dir()? else {
        return Ok(());
    };
    let path = std::env::var_os("SIMULATE_C172_SURVEY")
        .ok_or_else(|| invalid("set SIMULATE_C172_SURVEY to the camera JSON"))?;
    let views: BTreeMap<String, View> =
        serde_json::from_slice(&std::fs::read(path).map_err(invalid)?).map_err(invalid)?;
    if views.is_empty() {
        return Err(invalid("empty survey"));
    }
    for (name, view) in &views {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(invalid("invalid survey frame name"));
        }
        view.check()?;
    }
    let scale = match std::env::var("SIMULATE_C172_SURVEY_SCALE") {
        Err(std::env::VarError::NotPresent) => 1,
        Ok(s) => s.parse::<u32>().map_err(invalid)?,
        Err(e) => return Err(invalid(e)),
    };
    if !(1..=3).contains(&scale) {
        return Err(invalid("survey scale must be 1, 2 or 3"));
    }
    let Mounted { mut h, model, .. } = mount_at(super::SHOT_SIZE.map(|v| v * scale))?;
    let locked = model
        .parts()
        .iter()
        .any(|part| part.prim_path.starts_with("/C172/Cabin/ControlLock/"));
    for (name, view) in views {
        view.hold(&mut h, locked)?;
        h.rig.supervisor_mut().set_viewport_mode(if view.exterior {
            OperatorViewportMode::Chase
        } else {
            OperatorViewportMode::Cockpit
        });
        let sun = view.sun(&h);
        crate::map_rig::MapLibreRig::with_macro_lens(|| {
            draw_camera_lit(
                &mut h,
                |h| Some(view.camera(h)),
                sun,
                &dir.join(format!("{name}.png")),
            )
        })?;
    }
    let active = h
        .rig
        .maps_mut()
        .and_then(|m| m.truth_mut().active_ownship_asset());
    assert!(active.is_some_and(|a| Arc::ptr_eq(&model, &a)));
    h.gpu.check_device()?;
    Ok(())
}

#[test]
fn survey_camera_rejects_reflection_and_zero_focal_length() -> Result<(), AppSimError> {
    let mut view = View {
        eye: [0.0; 3],
        axes: [DVec3::X, -DVec3::Z, DVec3::Y].map(|v| v.to_array()),
        f: 1150.0,
        size: [1080, 1440],
        exterior: false,
        yoke: [0.0; 2],
        pitch_trim: 0.,
        sun_elevation_deg: None,
    };
    view.check()?;
    for deg in [-90., 0., 90.] {
        view.sun_elevation_deg = Some(deg);
        view.check()?;
    }
    view.sun_elevation_deg = Some(-90.1);
    assert!(view.check().is_err());
    view.sun_elevation_deg = None;
    view.axes.swap(0, 2);
    assert!(view.check().is_err());
    view.axes.swap(0, 2);
    view.axes = [
        DVec3::X,
        (DVec3::X * 0.002 - DVec3::Z).normalize(),
        DVec3::Y,
    ]
    .map(|v| v.to_array());
    assert!(view.check().is_err());
    view.axes = [DVec3::X, -DVec3::Z, DVec3::Y].map(|v| v.to_array());
    view.yoke = [1.0, -1.0];
    view.check()?;
    for axes in [[1.01, 0.], [0., -1.2], [0., f64::NAN]] {
        view.yoke = axes;
        assert!(view.check().is_err());
    }
    view.yoke = [0.0; 2];
    for trim in [-1., 0., 1.] {
        view.pitch_trim = trim;
        view.check()?;
    }
    for trim in [-1.001, 1.2, f64::NAN] {
        view.pitch_trim = trim;
        assert!(view.check().is_err());
    }
    view.pitch_trim = 0.;
    view.f = 0.0;
    assert!(view.check().is_err());
    Ok(())
}
