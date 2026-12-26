//! The paired engine instruments use dedicated channels alongside the shared tachometer.

use sim_aircraft_systems::conventional::Readings;
use sim_core::AirframeArticulation;
use sim_indicate::analog::auxiliary::Movements;

use super::{PanelGauges, Source};
use crate::flight::{Flight, mode::Mode};
use crate::vehicles::FreeFlightVehicle;

impl Flight {
    /// Only the early 172S has the paired round engine instruments.
    pub(crate) fn conventional_panel(&self) -> bool {
        self.free_vehicle().and_then(FreeFlightVehicle::aircraft_id) == Some("c172s")
            && self.liveries.active_livery_id("c172s") == Some("n172sp")
    }

    /// Fit or suspend the installation on a livery change.
    pub(in crate::flight) fn sync_engine_bank(&mut self) {
        if self.free_vehicle().and_then(FreeFlightVehicle::aircraft_id) == Some("c172s") {
            let active = self.conventional_panel();
            if let Some(block) = self.plant_block_mut() {
                block.fit_bank(active);
            }
        }
    }

    /// Resolve the physical card once per heading sample, never per render.
    pub(in crate::flight) fn follow_heading(&mut self) {
        if self.conventional_panel() {
            let heading = self.gauges.needles().analog.magnetic_rad;
            if let Some(block) = self.plant_block_mut() {
                block.follow_heading(heading);
            }
        }
    }

    /// Project the latest physics sample into the display pose without stepping.
    pub(in crate::flight) fn pose_engine_bank(&self, art: &mut AirframeArticulation) {
        if !self.conventional_panel() {
            return;
        }
        let Mode::Free { world, .. } = &self.mode else {
            return;
        };
        let block = world.session().map(|s| s.block());
        let bank = block.and_then(|b| b.engine_bank());
        if let Some(hands) = block.and_then(|b| b.bank_hands()) {
            hands.pose(&mut art.instrument_needles);
        } else {
            Movements::default().pose(&mut art.instrument_needles);
        }
        let readings = bank.map(|b| {
            let utc = self.epoch.utc_at(self.now()).ok().map(|t| t.unix_seconds());
            b.read(
                utc,
                art.instrument_needles.analog.airframe.air_temperature_c,
            )
        });
        self.gauges.pose_bank(art, readings.unwrap_or_default());
    }
}

impl PanelGauges {
    fn pose_bank(&self, art: &mut AirframeArticulation, data: Readings) {
        let needles = &mut art.instrument_needles;
        needles.auxiliary = Some(data.windows);
        data.gyros.apply(&mut needles.analog);
        let [engine, ..] = art.gauges.engines;
        if !engine.sources.rpm || !engine.rpm.is_finite() || engine.rpm < 0. {
            for g in self.gauges.iter().filter(|g| g.source == Source::Rpm(0)) {
                needles.set_visible(g.slot, g.pointer, true);
                needles.set(g.slot, g.pointer, (-135_f64).to_radians());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{
        ControlInputs,
        analog::auxiliary::{Switches, Timing},
    };
    use sim_scenario::SimTimeScale;

    fn settle(f: &mut Flight) -> Result<(), crate::error::AppSimError> {
        for _ in 0..18 {
            f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
        }
        Ok(())
    }

    #[test]
    fn live_clock_uses_epoch_and_sender_fault_parks_only_one_hand()
    -> Result<(), crate::error::AppSimError> {
        let mut f = Flight::new()?;
        f.select_livery("c172s", "n172sp")?;
        f.update_system_controls(|s| {
            s.auxiliary = Switches::new(true);
            s.auxiliary.failed_senders = [true, false];
        });
        // The fault starts flashing immediately, before the needle parks.
        f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
        assert!(
            f.display_articulation()
                .instrument_needles
                .auxiliary
                .is_some_and(|w| w.warnings.fuel == [true, false])
        );
        settle(&mut f)?;
        let n = f.display_articulation().instrument_needles;
        let utc = f
            .epoch
            .utc_at(f.now())
            .ok()
            .map(|t| t.unix_seconds().rem_euclid(86400.) as u32);
        assert!(utc.is_some());
        assert_eq!(
            n.auxiliary
                .and_then(|w| w.lower)
                .map(|t| (t.mode, t.seconds)),
            utc.map(|s| (Timing::Universal, s))
        );
        assert!((n.angle_rad(116).to_degrees() + 126.).abs() < 0.001);
        assert!((58.999..=121.001).contains(&n.angle_rad(117).to_degrees()));
        assert_eq!(n, f.display_articulation().instrument_needles);
        f.update_system_controls(|s| s.auxiliary.battery = false);
        f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
        let moving = f.display_articulation().instrument_needles;
        assert!(moving.analog.turn_flag);
        assert!(moving.angle_rad(117) > n.angle_rad(117));
        assert!(moving.angle_rad(117).to_degrees() < 126.);
        assert_eq!(
            moving.analog.held_heading_rad,
            n.analog.held_heading_rad.or(n.analog.magnetic_rad)
        );
        settle(&mut f)?;
        let off = f.display_articulation().instrument_needles;
        assert!(
            off.auxiliary
                .is_some_and(|w| w.lower.is_none() && w.upper.is_none() && !w.avionics_powered)
        );
        assert!(off.analog.turn_flag && off.analog.magnetic_rad.is_none());
        for (ch, park) in [(116, -126.), (117, 126.), (118, -126.), (119, 126.)] {
            assert!((off.angle_rad(ch).to_degrees() - park).abs() < 0.001);
        }
        assert!((off.angle_rad(121).to_degrees() - 126.).abs() < 0.001);
        Ok(())
    }

    #[test]
    fn a_failed_heading_reference_leaves_rate_and_vacuum_live()
    -> Result<(), crate::error::AppSimError> {
        let mut f = Flight::new()?;
        f.select_livery("c172s", "n172sp")?;
        f.update_system_controls(|s| {
            s.auxiliary = Switches::new(true);
            s.auxiliary.failed_heading = true;
            s.auxiliary.failed_oil_temperature = true;
            s.auxiliary.failed_senders = [false, true];
        });
        settle(&mut f)?;
        let n = f.display_articulation().instrument_needles;
        assert!(n.analog.magnetic_rad.is_none());
        assert!(n.analog.coordinator_rad_s.is_some());
        assert!(n.analog.attitude_rad.is_some());
        assert!((n.angle_rad(117).to_degrees() - 126.).abs() < 0.001);
        assert!((n.angle_rad(118).to_degrees() + 126.).abs() < 0.001);
        assert!((-121.001..=-58.999).contains(&n.angle_rad(116).to_degrees()));
        assert!((58.999..=121.001).contains(&n.angle_rad(119).to_degrees()));
        Ok(())
    }

    #[test]
    fn glass_trainer_patrol_and_fighter_bypass_the_conventional_bank()
    -> Result<(), crate::error::AppSimError> {
        let mut flight = Flight::new()?;
        flight.select_livery("c172s", "n642sp")?;
        for vehicle in [
            FreeFlightVehicle::JsbsimC172,
            FreeFlightVehicle::JsbsimC172p,
            FreeFlightVehicle::JsbsimWp3d,
            FreeFlightVehicle::JsbsimP38g,
        ] {
            flight.select_vehicle(vehicle)?;
            assert!(!flight.conventional_panel());
            flight.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
            let needles = flight.display_articulation().instrument_needles;
            assert_eq!(needles.analog, flight.gauges.needles().analog);
            assert_eq!(needles.analog.held_heading_rad, None);
            assert_eq!(needles.analog.travel, None);
            assert_eq!(needles.auxiliary, None);
            assert!(
                flight
                    .plant_block_mut()
                    .is_some_and(|b| b.engine_bank().is_none() && b.bank_hands().is_none())
            );
        }
        Ok(())
    }
}
