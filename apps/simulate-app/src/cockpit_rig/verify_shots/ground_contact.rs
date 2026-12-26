//! Parked aircraft stand on the terrain the physical scene draws: the airframe's lowest
//! point meets the drawn ground, and keeps meeting it after the simulation's live ground
//! evicts tiles and fetches them again.

use std::path::PathBuf;

use sim_core::ControlInputs;
use sim_geo::{Geodetic, LocalFrame, ecef_to_geodetic, geodetic_to_ecef};
use sim_maplibre::{PartRole, SlotCameraRole, UsdAircraftAsset};
use sim_scenario::{OperatorViewportMode, SimTimeScale};
use sim_scenery::{RunwayDatum, project_to_tile};

use super::{SHOT_SIZE, VerifyHarness, poll_gpu};
use crate::error::AppSimError;
use crate::esc_menu::SpawnMode;
use crate::sky_rig::SkyFrame;
use crate::vehicles::FreeFlightVehicle;

/// How far the wheels may sit off the drawn terrain.
const CONTACT_TOLERANCE_M: f64 = 0.05;

fn fail(detail: impl ToString) -> AppSimError {
    AppSimError::Screenshot {
        detail: detail.to_string(),
    }
}

/// Steps the flight and draws `frames` chase frames, so tiles stream in and drain.
fn run_frames(h: &mut VerifyHarness, frames: usize) -> Result<(), AppSimError> {
    let sky = SkyFrame::fixed_sun(
        h.flight.world().body(),
        h.flight.world().sun_direction_ecef(),
    );
    for _ in 0..frames {
        h.flight
            .advance_by(1.0 / 30.0, ControlInputs::default(), SimTimeScale::RealTime)?;
        let cam = h.flight.display_camera(OperatorViewportMode::Chase)?;
        let _globe = h
            .rig
            .prepare_frame(&h.gpu.queue, SHOT_SIZE, &h.flight, &cam, &sky, &[])?;
        poll_gpu(&h.gpu)?;
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    Ok(())
}

fn drawn_zoom_at(h: &VerifyHarness, at: &Geodetic) -> Option<u8> {
    h.rig
        .maps()?
        .truth()
        .drawn_dem_tiles()
        .into_iter()
        .filter(|tile| project_to_tile(at, tile.zoom).is_some_and(|c| c.tile == *tile))
        .map(|tile| tile.zoom)
        .max()
}

/// A streaming ancestor can miss the whole runway even after the suspension
/// settles. Wait for the resolution covered by the datum tests (about 7 m per
/// texel here), independently of the measured ground and wheel heights.
fn settle_on_runway(h: &mut VerifyHarness, code: &str) -> Result<(), AppSimError> {
    const RUNWAY_ZOOM: u8 = 14;
    let mut zoom = None;
    for _ in 0..30 {
        run_frames(h, 12)?;
        let own = ecef_to_geodetic(h.flight.display_vehicle_state().position_ecef);
        zoom = drawn_zoom_at(h, &own);
        if zoom.is_some_and(|z| z >= RUNWAY_ZOOM) {
            // A streamed runway profile can change the ground during loading.
            // Give the suspension four seconds on the resolved surface.
            return run_frames(h, 120);
        }
    }
    Err(fail(format!(
        "{code} still loading after 360 frames, drawn DEM under ownship at {zoom:?}, need z{RUNWAY_ZOOM}"
    )))
}

/// The ownship, the drawn terrain under it and the simulation's ground there, MSL.
fn contact(h: &VerifyHarness) -> Result<(Geodetic, f64, f64), AppSimError> {
    let own = ecef_to_geodetic(h.flight.display_vehicle_state().position_ecef);
    let surface = h.flight.world_surface();
    let undulation = surface.geoid_undulation_m(own.lat_rad, own.lon_rad);
    let drawn = h
        .rig
        .maps()
        .and_then(|maps| maps.truth().drawn_ground_msl(own.lat_deg(), own.lon_deg()))
        .ok_or_else(|| fail("no drawn terrain under the ownship"))?;
    let ground = surface
        .orthometric_ground_m(&own)
        .ok_or_else(|| fail("no ground under the ownship"))?;
    Ok((
        Geodetic {
            height_m: own.height_m - undulation,
            ..own
        },
        drawn,
        ground,
    ))
}

/// Rotate each articulated tyre into the local vertical. The nose and main wheels
/// have different unloaded heights and suspension travel on a nose-up aircraft.
fn wheel_contact_points(
    h: &VerifyHarness,
    asset: &UsdAircraftAsset,
) -> Result<Vec<(PartRole, Geodetic)>, AppSimError> {
    let state = h.flight.display_vehicle_state();
    let origin = state.position_ecef + state.attitude * h.flight.model_origin_from_cg_frd_m();
    let up = LocalFrame::at(&ecef_to_geodetic(origin)).up();
    let vertical = state.attitude.inverse() * up;
    let aircraft_up = glam::DVec3::new(vertical.y, vertical.x, -vertical.z);
    let art = h.flight.display_articulation();
    let draws = asset.evaluate_draws(&art, SlotCameraRole::External);
    let mut points = Vec::new();
    for role in [
        PartRole::NoseWheel,
        PartRole::WheelLeft,
        PartRole::WheelRight,
    ] {
        let mut lowest = None;
        for draw in &draws {
            let part = asset
                .parts()
                .get(draw.part_index)
                .ok_or_else(|| fail("invalid wheel draw"))?;
            if part.role != role {
                continue;
            }
            let plane = part.tread_plane(&art, aircraft_up, draw.part_to_aircraft);
            for vertex in &part.vertices {
                let mut p = glam::Vec3::from_array(vertex.position).as_dvec3();
                if let Some(surface) = plane {
                    let n = surface.truncate();
                    p += n * (surface.w - p.dot(n)).max(0.);
                }
                let v = draw.part_to_aircraft.transform_point3(p);
                let offset = state.attitude * glam::DVec3::new(v.y, v.x, -v.z);
                if lowest.is_none_or(|p: glam::DVec3| offset.dot(up) < p.dot(up)) {
                    lowest = Some(offset);
                }
            }
        }
        let bottom = lowest.ok_or_else(|| fail(format!("no visible {role:?}")))?;
        points.push((role, ecef_to_geodetic(origin + bottom)));
    }
    Ok(points)
}

/// Each tyre and the flight model’s ground must meet the drawn runway independently.
fn assert_parked_wheels_touch(
    vehicle: FreeFlightVehicle,
    asset: &UsdAircraftAsset,
) -> Result<(), AppSimError> {
    let Some((mut h, dir)) = chase_harness()? else {
        return Ok(());
    };
    let db = sim_scenery::builtin_airport_database();
    h.flight.select_vehicle(vehicle)?;
    for code in ["KEWR", "KDEN"] {
        let (idx, record) = db.by_code(code).ok_or_else(|| fail(code))?;
        h.rig.supervisor_mut().set_free_airport(idx, 0);
        h.flight
            .spawn_at_airport_record(record, 0, SpawnMode::Threshold)?;
        settle_on_runway(&mut h, code)?;
        let (own, drawn, ground) = contact(&h)?;
        let label = format!("{} {code}", vehicle.title());
        let mut report = format!(
            "{label} (m MSL) CG {:.3} ground {ground:.3} drawn {drawn:.3} compression {:?}\n",
            own.height_m,
            h.flight.display_articulation().gear_compression_m
        );
        let mut aligned = (ground - drawn).abs() < CONTACT_TOLERANCE_M;
        for (role, at) in wheel_contact_points(&h, asset)? {
            let terrain = h
                .rig
                .maps()
                .and_then(|maps| maps.truth().drawn_ground_msl(at.lat_deg(), at.lon_deg()))
                .ok_or_else(|| fail(format!("{label} no drawn terrain below {role:?}")))?;
            let wheel = at.height_m
                - h.flight
                    .world_surface()
                    .geoid_undulation_m(own.lat_rad, own.lon_rad);
            report.push_str(&format!("{role:?} wheel {wheel:.3} terrain {terrain:.3}\n"));
            aligned &= (wheel - terrain).abs() < CONTACT_TOLERANCE_M;
        }
        std::fs::write(dir.join(format!("contact_{vehicle:?}_{code}.txt")), &report)
            .map_err(fail)?;
        assert!(aligned, "{report}");
    }
    h.gpu.check_device()?;
    Ok(())
}

/// Compare the settled S model to the drawn terrain. The separate
/// `c172s_wheels_meet_the_fdm_gear` test checks each BOGEY in structural space.
#[test]
#[ignore = "checks parked wheels against drawn terrain on the GPU; needs $SIMULATE_VERIFY_OUT"]
fn c172_parked_wheels_touch_the_drawn_terrain() -> Result<(), AppSimError> {
    assert_parked_wheels_touch(
        FreeFlightVehicle::JsbsimC172,
        &UsdAircraftAsset::embedded_n642sp()?,
    )
}

/// The P-38G's drawn wheels stand on the drawn terrain where its flight model parks it.
#[test]
#[ignore = "checks parked wheels against drawn terrain on the GPU; needs $SIMULATE_VERIFY_OUT"]
fn p38g_parked_wheels_touch_the_drawn_terrain() -> Result<(), AppSimError> {
    assert_parked_wheels_touch(FreeFlightVehicle::JsbsimP38g, &UsdAircraftAsset::p38g()?)
}

/// With room for only a few live tiles, flying to another airport and back evicts the
/// ground under the first; it is fetched again and matches what is drawn.
#[test]
#[ignore = "checks live ground against drawn terrain on the GPU; needs $SIMULATE_VERIFY_OUT"]
fn live_ground_matches_the_drawn_terrain_through_eviction() -> Result<(), AppSimError> {
    let Some((mut h, _dir)) = chase_harness()? else {
        return Ok(());
    };
    let h = &mut h;
    h.flight.world_surface().set_live_dem_capacity(12);
    let db = sim_scenery::builtin_airport_database();
    for code in ["KEWR", "KDEN", "KEWR"] {
        let (idx, record) = db.by_code(code).ok_or_else(|| fail(code))?;
        h.rig.supervisor_mut().set_free_airport(idx, 0);
        h.flight
            .spawn_at_airport_record(record, 0, SpawnMode::Threshold)?;
        run_frames(h, 150)?;
        // Off the runway, where only resident terrain says where the ground is.
        let own = ecef_to_geodetic(h.flight.vehicle_state().position_ecef);
        let local = LocalFrame::at(&own);
        let mut compared = 0_u32;
        let datum = RunwayDatum::builtin();
        for step in 0..8 {
            let bearing = f64::from(step) * std::f64::consts::FRAC_PI_4;
            let offset = (local.north() * bearing.cos() + local.east() * bearing.sin()) * 250.0;
            let at = ecef_to_geodetic(geodetic_to_ecef(&own) + offset);
            // A runway's skirt can be steep where the terrain sits metres off the
            // charted runway; compare natural terrain only.
            if datum.height_and_weight(&at).is_some() {
                continue;
            }
            let surface = h.flight.world_surface();
            let drawn = h
                .rig
                .maps()
                .and_then(|maps| maps.truth().drawn_ground_msl(at.lat_deg(), at.lon_deg()));
            let (Some(drawn), Some(ground)) = (drawn, surface.orthometric_ground_m(&at)) else {
                continue;
            };
            compared = compared.wrapping_add(1);
            let drawn_zoom = drawn_zoom_at(h, &at);
            let ground_zoom = surface.finest_live_zoom_at(&at);
            let label = format!(
                "{code} after eviction, {:.0}° 250 m out",
                bearing.to_degrees()
            );
            assert!(
                ground_zoom >= drawn_zoom,
                "{label}: ground from z{ground_zoom:?}, drawn from z{drawn_zoom:?}"
            );
            // maplibre meshes every other texel and places texels half a pixel off, so
            // natural terrain agrees to decimetres, not centimetres.
            assert!(
                (ground - drawn).abs() < 0.75,
                "{label}: ground {ground:.3} m vs drawn {drawn:.3} m"
            );
        }
        assert!(
            compared >= 2,
            "{code}: only {compared} points drawn around the ownship"
        );
    }
    h.gpu.check_device()?;
    Ok(())
}

/// A verify harness in the chase view, which draws the ground under the ownship; `None`
/// without `$SIMULATE_VERIFY_OUT` or a GPU.
fn chase_harness() -> Result<Option<(VerifyHarness, PathBuf)>, AppSimError> {
    let Some(dir) = std::env::var_os("SIMULATE_VERIFY_OUT").map(PathBuf::from) else {
        return Ok(None);
    };
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let Some(mut h) = VerifyHarness::new()? else {
        return Ok(None);
    };
    h.rig
        .supervisor_mut()
        .set_viewport_mode(OperatorViewportMode::Chase);
    Ok(Some((h, dir)))
}
