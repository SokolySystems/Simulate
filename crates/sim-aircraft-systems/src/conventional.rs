//! Early 172S engine bank. Step once per successful dynamics tick. Read
//! the same state any number of times between ticks, including while paused.

mod clock;
mod gyros;
pub use gyros::Gyros;
mod supply;
#[cfg(test)]
mod tests;
mod warnings;

use sim_core::analog::auxiliary::{Warnings, Windows};
use sim_core::{EngineGauges, SystemControls, TICKS_PER_SECOND, TickSpan};

/// §7-20 and MM 77-10-00 identify the cable drive and tenths register,
/// but give no turns per hour. Assume 2400 rpm calibration pending a bench
/// check. Both counters start at zero for a new simulation.
const TACH_RPM: f64 = 2400.;

/// Readings of the paired instruments in the units on their faces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Readings {
    /// Thermocouple temperature, °F.
    pub egt_f: Option<f64>,
    /// Electrically indicated fuel flow, US gallons per hour.
    pub flow_gph: Option<f64>,
    /// Common suction downstream of the check valves, inHg.
    pub suction_inhg: Option<f64>,
    /// Battery charge current in A, negative on discharge.
    pub battery_a: Option<f64>,
    /// Manual peak marker position in divisions.
    pub peak_divisions: u8,
    /// Main instrument feed, V.
    pub bus_v: Option<f64>,
    /// Usable US gallons at the left and right transmitters.
    pub usable_gal: [Option<f64>; 2],
    /// Oil temperature transmitter in °F.
    pub oil_temp_f: Option<f64>,
    /// Oil pressure transmitter in psi, separate from the warning switch.
    pub oil_psi: Option<f64>,
    /// Drives of the three installed gyros.
    pub gyros: Gyros,
    /// Clock, cumulative registers and illuminated legends.
    pub windows: Windows,
}

/// State saved with the plant for replay and rewind. Only fitted to the
/// conventional installation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bank {
    lamps: warnings::Lamps,
    rotors: gyros::Rotors,
    clock: clock::Clock,
    // Integrate in rpm × ticks so repeated constant-speed steps at the
    // calibration speed cross the register boundary on the exact tick.
    tach_rpm_ticks: Option<f64>,
    metered_ticks: Option<u64>,
    readings: Readings,
}

fn present(value: f64, connected: bool) -> Option<f64> {
    (connected && value.is_finite()).then_some(value)
}

fn gallons(gauges: &EngineGauges) -> [Option<f64>; 2] {
    let [left, right, ..] = gauges.fuel_tanks_lbs;
    let density = gauges.fuel_lb_per_gal;
    [left, right].map(|tank| {
        let pounds = tank?;
        present(
            pounds / density,
            density.is_finite() && density > 0. && pounds >= 0.,
        )
    })
}

// §7-25 and MM 28-20-00 pp 501–502: zero the transmitter with 1.5 US gal
// remaining in that wing. §2 specifies 53 usable gallons across two tanks.
fn usable(gross: [Option<f64>; 2], failed: [bool; 2], powered: bool) -> [Option<f64>; 2] {
    let [left, right] = gross;
    let [lf, rf] = failed;
    [(left, lf), (right, rf)].map(|(gal, fault)| {
        gal.filter(|_| powered && !fault)
            .map(|g| (g - 1.5).clamp(0., 26.5))
    })
}

impl Bank {
    /// Sample the engine and switches. A zero span initializes indications
    /// without accumulating time, as at the start of a flight.
    /// The end-of-step simulation UTC in seconds anchors local hour edits.
    pub fn step(
        &mut self,
        span: TickSpan,
        gauges: &EngineGauges,
        sys: &SystemControls,
        utc_s: Option<f64>,
    ) {
        let dt = span.ticks();
        let switches = sys.auxiliary;
        let [engine, ..] = gauges.engines;
        let source = engine.sources;
        let valid = gauges.engine_count > 0;
        let rpm = present(engine.rpm, valid && source.rpm).filter(|n| *n >= 0.);
        let pressure = present(engine.oil_pressure_psi, valid && source.pressure);
        let above = pressure.is_some_and(|p| p > 20.);
        let electrical = supply::electrical(sys, rpm, above);
        let bus = electrical.map(|(v, _)| v);
        let pumps = supply::suction(rpm, switches.failed_pumps);
        let [left, right] = pumps;
        let suction_inhg = left.zip(right).map(|(a, b)| a.max(b));
        let gyros = self.rotors.step(
            dt,
            rpm.is_some_and(|n| n > 0.),
            bus.is_some(),
            switches,
            suction_inhg,
        );
        let tanks = gallons(gauges);
        let lamps = self.lamps.step(dt, switches, bus, pressure, pumps, tanks);
        self.clock.step(dt, switches.buttons, bus.is_some(), utc_s);
        // §7-20: independent pressure switch. MM 31-30-00 p 201: WARN feed.
        if let Some(speed) = rpm {
            *self.tach_rpm_ticks.get_or_insert(0.) += speed * dt as f64;
        }
        if pressure.is_some() {
            let ticks = self.metered_ticks.get_or_insert(0);
            if above && bus.is_some() {
                *ticks = ticks.saturating_add(dt);
            }
        }
        self.readings = Readings {
            egt_f: present(engine.egt_deg_f, valid && source.egt),
            flow_gph: present(engine.fuel_flow_gph, valid && source.flow && bus.is_some())
                .filter(|v| *v >= 0.),
            suction_inhg,
            gyros,
            battery_a: electrical.map(|(_, i)| i),
            peak_divisions: switches.peak_divisions.min(18),
            usable_gal: usable(tanks, switches.failed_senders, bus.is_some()),
            oil_psi: pressure.filter(|_| bus.is_some() && !switches.failed_oil_pressure),
            oil_temp_f: present(
                engine.oil_temp_deg_f,
                valid && source.temperature && bus.is_some() && !switches.failed_oil_temperature,
            ),
            bus_v: bus,
            windows: Windows {
                avionics_powered: bus.is_some() && switches.avionics,
                ..self.registers(lamps)
            },
        };
    }

    /// Slave the heading card to a resolved magnetic sample after stepping.
    /// Call once per batch of plant steps. A second call has no travel budget.
    pub fn follow_heading(&mut self, magnetic_rad: Option<f32>) {
        self.rotors.follow(magnetic_rad, &mut self.readings.gyros);
    }

    fn registers(&self, warnings: Warnings) -> Windows {
        Windows {
            tach_tenths: self
                .tach_rpm_ticks
                .map(|r| (r / (TACH_RPM * (360 * TICKS_PER_SECOND) as f64)).floor() as u32),
            oil_tenths: self
                .metered_ticks
                .map(|t| (t / (360 * TICKS_PER_SECOND)) as u32),
            warnings,
            ..Windows::default()
        }
    }

    /// Read the current window selection against the simulation epoch and
    /// outside probe. Missing inputs blank only their selected fields.
    #[must_use]
    pub fn read(&self, utc_s: Option<f64>, oat_c: Option<f32>) -> Readings {
        let mut out = self.readings;
        if let Some(v) = out.bus_v {
            out.windows.upper = self.clock.upper(v, oat_c);
            out.windows.lower = self.clock.lower(utc_s);
        }
        out
    }
}
