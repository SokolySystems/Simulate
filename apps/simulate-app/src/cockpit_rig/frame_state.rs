//! Shared cockpit state for visible frames and occluded simulation pulses.

use sim_core::SensorExposureEvent;
use sim_geo::BodyEllipsoid;
use sim_maplibre::ViewSlotMask;
use sim_render::Camera;
use sim_scenario::OperatorViewportMode;
use tracing::warn;

use super::{CockpitRig, PFD_SVS_MAP, layout, page_map};
use crate::avionics::AvionicsFrameInput;
use crate::error::AppSimError;
use crate::flight::Flight;
use crate::sky_rig::SkyFrame;

impl CockpitRig {
    /// Steps supervisor radio belief, renders the physical scene and instrument maps when on
    /// Earth, publishes the guidance host's report, updates `Indicate` PFD/HSI/HUD, and returns
    /// whether the caller should run the fallback 3D `GlobeScene` pass.
    ///
    /// The physical world (the window scene and `camera`) is drawn on truth,
    /// [`Flight::display_vehicle_state`], since light reaches the windshield from where the
    /// aircraft really is. When required, the `800×600` sensor slot renders the newest of
    /// `sensor_exposures` (drained from [`Flight::drain_sensor_exposures`]) at its exact
    /// instant and truth state. Everything onboard (guidance host, PFD/HSI, SVS, charts, and
    /// the conformal HUD's symbology) reads [`Flight::onboard_sensors`] instead, so a
    /// navigation error shows as HUD and SVS symbology misregistered against the window.
    pub fn prepare_frame(
        &mut self,
        queue: &wgpu::Queue,
        surface_size: [u32; 2],
        flight: &Flight,
        camera: &Camera,
        sky: &SkyFrame<'_>,
        sensor_exposures: &[SensorExposureEvent],
    ) -> Result<bool, AppSimError> {
        let globe = self.advance_cockpit(
            Some(queue),
            surface_size,
            flight,
            camera,
            sky,
            sensor_exposures,
        )?;
        self.draw_glass(queue, flight);
        Ok(globe)
    }

    /// Advances the receivers, guidance, lighting and alerts without a render queue.
    /// After the window has drained the sensor clock, return false if a consumer
    /// or the ground model still needs the normal per-frame work.
    pub(crate) fn advance_hidden(
        &mut self,
        flight: &Flight,
        camera: &Camera,
        sky: &SkyFrame<'_>,
    ) -> Result<bool, AppSimError> {
        if !self.can_skip_presentation(flight) {
            return Ok(false);
        }
        self.advance_cockpit(None, self.surface_size, flight, camera, sky, &[])?;
        Ok(true)
    }

    fn advance_cockpit(
        &mut self,
        queue: Option<&wgpu::Queue>,
        surface_size: [u32; 2],
        flight: &Flight,
        camera: &Camera,
        sky: &SkyFrame<'_>,
        sensor_exposures: &[SensorExposureEvent],
    ) -> Result<bool, AppSimError> {
        let truth_vehicle = flight.display_vehicle_state();
        let sensed = flight.onboard_sensors();
        let estimated = sensed.estimated_vehicle;
        let profile = flight.profile();
        self.surface_size = surface_size;
        self.sync_supervisor(flight, &truth_vehicle, profile)?;

        let body = flight.world().body();
        let earth = body == BodyEllipsoid::WGS84;
        if !earth || queue.is_none() || self.maps.is_none() {
            self.presentation.invalidate_window();
        }
        let viewport_mode = self.supervisor.viewport_mode();
        let (map_sphere_active, svs_underlay_active, terrain_patch, earth_runway) = if earth {
            self.step_earth_maps(flight, camera, sky, sensor_exposures, queue.is_some())
        } else {
            (false, false, None, None)
        };
        self.sources = layout::FlightSources::of(flight);
        let show_hud = queue.is_some() && self.should_show_hud(viewport_mode);
        let traffic = if show_hud {
            self.supervisor.belief_entities(ViewSlotMask::ALL)
        } else {
            Vec::new()
        };
        let runway = if map_sphere_active {
            earth_runway
        } else {
            self.active_landing_runway(earth, profile)
        };
        let dock_panel_px = self.dock_panel_px(earth, viewport_mode);
        let hud = show_hud.then(|| {
            layout::hud_view(
                self.surface_size,
                body,
                map_sphere_active,
                camera,
                &truth_vehicle,
                &traffic,
                self.supervisor.vertical_datum(),
            )
        });
        let guidance = self
            .host
            .publish(flight, runway.as_ref(), layout::heading_rad(&estimated));
        let input = AvionicsFrameInput {
            profile,
            timestamp: flight.display_instant(),
            utc: flight.sim_epoch().utc_at(flight.display_instant()).ok(),
            vehicle: estimated,
            cockpit: sensed.cockpit,
            air_data: sensed.air_data,
            specific_force_frd_m_s2: sensed.specific_force_frd_m_s2,
            svs_underlay_active,
            direct_mode: self.uses_direct_avionics(),
            dock_panel_px,
            hud,
            runway: runway.as_ref(),
            guidance: &guidance,
            viewport_mode,
            terrain_patch: terrain_patch.as_ref(),
            airspeed_envelope: flight.resolved_airspeed_envelope(),
        };
        let Some(queue) = queue else {
            self.avionics.observe(&input)?;
            return Ok(false);
        };
        self.avionics.update(&self.device, queue, &input)?;
        let full_map_covered = map_sphere_active && self.full_window_map_view().is_some();
        Ok(!full_map_covered)
    }

    fn sync_supervisor(
        &mut self,
        flight: &Flight,
        truth_vehicle: &sim_core::VehicleState,
        profile: Option<sim_scenario::ScenarioProfile>,
    ) -> Result<(), AppSimError> {
        let now = flight.now();
        let start_utc = flight.sim_epoch().start_utc()?;
        let npc_transponders = flight.evaluate_npcs(self.supervisor.active_anchor_msl(profile));
        self.supervisor
            .ingest_npc_transponders(&npc_transponders, now);
        self.supervisor
            .sync(truth_vehicle.position_ecef, now, start_utc, profile);
        Ok(())
    }

    fn step_earth_maps(
        &mut self,
        flight: &Flight,
        camera: &Camera,
        sky: &SkyFrame<'_>,
        sensor_exposures: &[SensorExposureEvent],
        render: bool,
    ) -> (
        bool,
        bool,
        Option<sim_maplibre::TerrainPatchSnapshot>,
        Option<sim_scenery::LandingRunwayGeometry>,
    ) {
        let surface_size = self.surface_size;
        let expanded_px = self.efb_expanded_px(surface_size);
        let preview_idle = self.preview_is_idle(flight);
        let Some(maps) = self.maps.as_mut() else {
            return (false, false, None, None);
        };
        let step = (|| -> Result<_, AppSimError> {
            if render {
                maps.set_efb_expanded_px(expanded_px)?;
            }
            let mut input = page_map::frame_input(
                &self.supervisor,
                surface_size,
                flight,
                (camera, sky),
                sensor_exposures,
                self.show_cockpit_interior,
            );
            #[cfg(test)]
            if let Some(pose) = self.photo_pose {
                input.articulation = pose;
            }
            let runway = maps.prepare_ground(&input);
            let record = self.supervisor.active_airport_record(input.profile);
            input.runway_lights =
                Some(
                    self.airport_lighting
                        .evaluate(input.timestamp, record, runway.as_ref(), sky),
                );
            self.host.observe_flight(flight);
            let position = input.vehicle.position_ecef;
            let geo = sim_geo::ecef_to_geodetic(position);
            self.host.sample_radios(
                &mut input.articulation.instrument_needles.analog,
                position,
                self.surface.geoid_undulation_m(geo.lat_rad, geo.lon_rad),
                runway.as_ref(),
            );
            if render {
                let (exposure, interval) =
                    self.presentation
                        .schedule(&mut input, flight, preview_idle, maps);
                input.sensor_exposures = exposure.as_slice();
                let frame = maps.render_earth_frame(&input, runway.as_ref())?;
                self.presentation.submitted(interval, frame);
            }
            Ok(runway)
        })();
        let runway = match step {
            Ok(runway) => runway,
            Err(error) => {
                self.presentation.invalidate_window();
                maps.invalidate_window_history();
                warn!(%error, "MapLibre frame failed; falling back for this frame");
                return (false, false, None, None);
            }
        };
        if !render {
            return (true, false, None, runway);
        }
        let svs = maps.instrument_view(PFD_SVS_MAP).is_some();
        let patch = (self.supervisor.viewport_mode() == OperatorViewportMode::VolumetricScene)
            .then(|| maps.sample_terrain_patch())
            .flatten();
        (true, svs, patch, runway)
    }

    fn active_landing_runway(
        &self,
        earth: bool,
        profile: Option<sim_scenario::ScenarioProfile>,
    ) -> Option<sim_scenery::LandingRunwayGeometry> {
        let datum = self.supervisor.vertical_datum();
        earth
            .then(|| self.supervisor.active_landing_runway(profile))
            .flatten()
            .map(|rwy| self.surface.runway_datum().touchdown_plane(&rwy, datum))
    }
}
