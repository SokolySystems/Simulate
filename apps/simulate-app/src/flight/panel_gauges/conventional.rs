//! The conventional installation shares the normal pack's oil, tank and
//! tachometer mechanisms. Only the additional preprinted arcs are direct.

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
        Movements {
            egt_f: data.egt_f,
            flow_gph: data.flow_gph,
            suction_inhg: data.suction_inhg,
            battery_a: data.battery_a,
            peak_divisions: data.peak_divisions,
        }
        .pose(needles);
        let [engine, ..] = art.gauges.engines;
        let powered = data.bus_v.is_some();
        // The existing shared scales start at −120 degrees. A failed sender
        // goes below zero (§7-25). Keep all other pack installations intact.
        for g in &self.gauges {
            let live = match g.source {
                Source::FuelTank(t) => {
                    powered
                        && data.failed_senders.get(t) == Some(&false)
                        && art
                            .gauges
                            .fuel_tanks_lbs
                            .get(t)
                            .copied()
                            .flatten()
                            .is_some_and(|v| v.is_finite() && v >= 0.)
                        && art.gauges.fuel_lb_per_gal.is_finite()
                        && art.gauges.fuel_lb_per_gal > 0.
                }
                Source::OilPressure(0) => {
                    powered && engine.sources.pressure && engine.oil_pressure_psi.is_finite()
                }
                Source::OilTemperature(0) => {
                    powered && engine.sources.temperature && engine.oil_temp_deg_f.is_finite()
                }
                Source::Rpm(0) => {
                    if !engine.sources.rpm || !engine.rpm.is_finite() || engine.rpm < 0. {
                        needles.set_visible(g.slot, g.pointer, true);
                        needles.set(g.slot, g.pointer, (-135_f64).to_radians());
                    }
                    continue;
                }
                _ => continue,
            };
            if !live {
                needles.set_visible(g.slot, g.pointer, true);
                needles.set(g.slot, g.pointer, (-126_f64).to_radians());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{
        ControlInputs, InstrumentNeedles,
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
        let tank = |t| {
            f.gauges
                .gauges
                .iter()
                .find(|g| g.source == Source::FuelTank(t))
                .and_then(|g| InstrumentNeedles::channel(g.slot, g.pointer))
                .map(|c| n.angle_rad(c).to_degrees())
        };
        assert!(tank(0).is_some_and(|v| (v + 126.).abs() < 0.001));
        assert!(tank(1).is_some_and(|v| v > -125.));
        assert_eq!(n, f.display_articulation().instrument_needles);
        f.update_system_controls(|s| s.auxiliary.battery = false);
        f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
        let off = f.display_articulation().instrument_needles;
        assert!(
            off.auxiliary
                .is_some_and(|w| w.lower.is_none() && w.upper.is_none() && !w.avionics_powered)
        );
        assert!((off.angle_rad(121).to_degrees() - 126.).abs() < 0.001);
        Ok(())
    }
}
