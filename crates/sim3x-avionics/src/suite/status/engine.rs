//! The crew alerts of the engine's gauges.

use alloc::vec::Vec;

use crate::aircraft::{BandKind, EngineLimits, Gauge};
use crate::sensed::EngineSensors;
use crate::suite::alerts::AlertLevel;
use crate::suite::engine::RUNNING_RPM;

/// The names of the alerts of a gauge below and above its limits.
type Names = [&'static str; 2];

/// A gauge's alert, if one of `readings` is in a yellow or a red range.
fn judge(
    gauge: &Gauge,
    names: Names,
    readings: impl IntoIterator<Item = Option<f64>>,
) -> Option<(&'static str, AlertLevel)> {
    let [low, high] = names;
    let normal = gauge
        .bands
        .iter()
        .find(|band| band.kind == BandKind::Normal);
    let judged = readings.into_iter().flatten().filter_map(|value| {
        let level = match gauge.judge(value) {
            BandKind::Warning => AlertLevel::Warning,
            BandKind::Caution => AlertLevel::Caution,
            BandKind::Normal | BandKind::Plain => return None,
        };
        let below = normal.is_some_and(|band| value < band.from);
        Some((if below { low } else { high }, level))
    });
    judged.max_by_key(|(_, level)| *level)
}

/// The alerts of the gauges out of their limits. What an engine at rest does not give is no
/// cause for alarm: oil and fuel pressure, and the alternator's volts and amperes.
pub(super) fn causes(
    engine: &EngineSensors,
    limits: &EngineLimits,
) -> Vec<(&'static str, AlertLevel)> {
    let running = engine.rpm.is_some_and(|rpm| rpm > RUNNING_RPM);
    let run = |reading: Option<f64>| [reading.filter(|_| running)];
    let one = |name| [name, name];
    let gauges = [
        judge(&limits.oil_pressure, one("OIL PRESS"), run(engine.oil_psi)),
        judge(&limits.oil_temperature, one("OIL TEMP"), [engine.oil_f]),
        judge(
            &limits.fuel_pressure,
            one("FUEL PRESS"),
            run(engine.fuel_psi),
        ),
        judge(&limits.rpm, ["LOW RPM", "HIGH RPM"], [engine.rpm]),
        judge(
            &limits.manifold,
            ["LOW MAN PRESS", "HIGH MAN PRESS"],
            run(engine.manifold_inhg),
        ),
        judge(&limits.cht, ["LOW CHT", "HIGH CHT"], engine.cht_f),
        judge(&limits.egt, ["LOW EGT", "HIGH EGT"], engine.egt_f),
        judge(
            &limits.fuel_flow,
            one("FUEL FLOW"),
            run(engine.fuel_flow_gph),
        ),
        judge(
            &limits.volts,
            ["LOW VOLTS", "HIGH VOLTS"],
            run(engine.volts),
        ),
        judge(&limits.amps, one("AMPS"), run(engine.amps)),
        judge(&limits.fuel, one("L FUEL LOW"), [engine.fuel_left_gal]),
        judge(&limits.fuel, one("R FUEL LOW"), [engine.fuel_right_gal]),
    ];
    gauges.into_iter().flatten().collect()
}
