//! Loading and validating an aircraft package's optional 3D cockpit manifest.

use std::borrow::Cow;
use std::sync::Arc;

use sim_aircraft_systems::{Cockpit, Positions};
use sim_cockpit_3d::{AirframeCamera, CONTROLS_ASSET_PATH, CockpitScene, Ray, ray_from_screen};
use sim_scenario::OperatorViewportMode;
use tracing::{info, warn};

use super::Flight;
use super::avionics_bay::UnitId;
use crate::camera_view::LookOffset;

/// Validated 3D cockpit scene for the active flight, if the aircraft ships one.
#[derive(Default)]
pub(super) struct LoadedCockpit3d {
    scene: Option<Arc<CockpitScene>>,
    generation: u32,
    /// The avionics whose controls are placed in it.
    of: Option<UnitId>,
}

impl Flight {
    /// Loads and validates `cockpit/controls.json` from the active aircraft's package
    /// against the controls of its systems and its avionics. Aircraft without one (or whose
    /// manifest is refused) keep `scene = None` and run exactly as before.
    pub(super) fn reload_cockpit_3d(&mut self) {
        let json = (|| {
            let aircraft_id = self.vehicle_aircraft_id(self.free_vehicle()?)?;
            let variant = self.liveries.variant(aircraft_id)?;
            let bytes = variant.package.asset(CONTROLS_ASSET_PATH)?;
            match std::str::from_utf8(bytes) {
                Ok(text) => Some(text.to_owned()),
                Err(error) => {
                    warn!(
                        aircraft = aircraft_id,
                        %error,
                        "3D cockpit controls are not valid UTF-8; falling back to static cockpit"
                    );
                    None
                }
            }
        })();
        self.place_controls(json.as_deref());
    }

    /// Places the controls aboard where the manifest `json` says, if there is one.
    pub(super) fn place_controls(&mut self, json: Option<&str>) {
        let scene = json.and_then(|json| {
            let (cockpit, _) = self.cockpit_3d_state()?;
            match CockpitScene::from_json(json, cockpit) {
                Ok(scene) => Some(Arc::new(scene)),
                Err(error) => {
                    warn!(%error, "3D cockpit controls refused; falling back to static cockpit");
                    None
                }
            }
        });
        if let Some(scene) = &scene {
            info!(
                controls = scene.control_count(),
                left_out = ?scene.left_out(),
                "loaded 3D cockpit controls"
            );
        }
        self.cockpit_3d.scene = scene;
        self.cockpit_3d.of = self.bay.desk_of();
        self.cockpit_3d.generation = self.cockpit_3d.generation.wrapping_add(1);
        let unplaced = self.unplaced_controls();
        if !unplaced.is_empty() {
            warn!(
                ?unplaced,
                "the aircraft's cockpit has no place for controls of its avionics; only the \
                 keyboard may reach them"
            );
        }
    }

    /// Places the controls anew when other avionics are installed than those they were
    /// placed for, as after a change of livery in flight. No hand is on anything then.
    pub(super) fn follow_desk(&mut self) {
        if self.cockpit_3d.of != self.bay.desk_of() {
            self.take_hands_off();
            self.reload_cockpit_3d();
        }
    }

    /// The names of the controls of the avionics installed that the drawn cockpit has no
    /// place for. They still stand where the set reads them, at rest.
    #[must_use]
    pub(crate) fn unplaced_controls(&self) -> Vec<String> {
        let Some(desk) = self.bay.desk() else {
            return Vec::new();
        };
        let scene = self.cockpit_3d.scene.as_ref();
        let reached = |id| scene.is_some_and(|scene| scene.reaches(id));
        let own = desk.cockpit().controls();
        own.filter(|(id, _)| id.panel >= desk.first_panel() && !reached(*id))
            .map(|(_, control)| control.id.clone())
            .collect()
    }

    /// The validated 3D cockpit scene for the active flight, when the package ships one.
    #[must_use]
    pub fn cockpit_3d_scene(&self) -> Option<&Arc<CockpitScene>> {
        self.cockpit_3d.scene.as_ref()
    }

    /// The controls of the active flight, those of the aircraft's systems and after them those
    /// of its avionics, and where they stand; `None` when it has neither.
    #[must_use]
    pub fn cockpit_3d_state(&self) -> Option<(&Cockpit, Cow<'_, Positions>)> {
        let systems = self.fitted();
        let Some(desk) = self.bay.desk() else {
            let fitted = systems?;
            return Some((fitted.cockpit(), Cow::Borrowed(fitted.positions())));
        };
        let none = Positions::default();
        let aircraft = systems.map_or(&none, |fitted| fitted.positions());
        Some((desk.cockpit(), Cow::Owned(desk.positions_after(aircraft))))
    }

    /// The line of sight through the pixel `at_px` of a window of `window_px`, in the rest
    /// frame of the airframe, for a crew that turns its head by `look`.
    pub(crate) fn cockpit_ray(
        &self,
        look: &LookOffset,
        at_px: [f64; 2],
        window_px: [u32; 2],
    ) -> Option<Ray> {
        let mode = OperatorViewportMode::Cockpit;
        let vehicle = self.display_vehicle_state();
        let ahead = self.display_camera(mode).ok()?;
        let camera = look.apply_on(self.world().body(), mode, ahead, &vehicle);
        let camera = AirframeCamera {
            eye_ecef: camera.pose.position_ecef,
            orientation_ecef: camera.pose.orientation,
            fov_y_rad: camera.fov_y_rad,
            vehicle_ecef: vehicle.position_ecef,
            vehicle_attitude: vehicle.attitude,
            model_origin_from_cg_frd_m: self.model_origin_from_cg_frd_m(),
        };
        ray_from_screen(&camera, at_px, window_px)
    }

    /// Generation bumped whenever the flight reloads its 3D cockpit scene.
    #[must_use]
    pub const fn cockpit_3d_generation(&self) -> u32 {
        self.cockpit_3d.generation
    }
}
