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

    /// Project the latest physics sample into the display pose without stepping.
    pub(in crate::flight) fn pose_engine_bank(&self, art: &mut AirframeArticulation) {
        if !self.conventional_panel() {
            return;
        }
        let Mode::Free { world, .. } = &self.mode else {
            return;
        };
        let bank = world.session().and_then(|s| s.block().engine_bank());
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
        Movements {
            usable_gal: data.usable_gal,
            oil_psi: data.oil_psi,
            oil_temp_f: data.oil_temp_f,
            egt_f: data.egt_f,
            flow_gph: data.flow_gph,
            suction_inhg: data.suction_inhg,
            battery_a: data.battery_a,
            peak_divisions: data.peak_divisions,
        }
        .pose(needles);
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

    #[test]
    fn live_clock_uses_epoch_and_sender_fault_parks_only_one_hand()
    -> Result<(), crate::error::AppSimError> {
        let mut f = Flight::new()?;
        f.select_livery("c172s", "n172sp")?;
        f.update_system_controls(|s| {
            s.auxiliary = Switches::new(true);
            s.auxiliary.failed_senders = [true, false];
        });
        f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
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
        assert!(
            n.auxiliary
                .is_some_and(|w| w.warnings.fuel == [true, false])
        );
        assert!((n.angle_rad(116).to_degrees() + 126.).abs() < 0.001);
        assert!((58.999..=121.001).contains(&n.angle_rad(117).to_degrees()));
        assert_eq!(n, f.display_articulation().instrument_needles);
        f.update_system_controls(|s| s.auxiliary.battery = false);
        f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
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
        f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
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
}
