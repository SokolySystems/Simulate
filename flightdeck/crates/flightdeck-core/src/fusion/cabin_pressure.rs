//! Initial, unvalidated pressure checks. Inputs are changes over the same interval,
//! never comparisons between absolute altitudes. Start every flight at Unknown.

mod monitor;
pub use monitor::{Evidence, Monitor};

/// Starting limits in feet, seconds and feet per minute.
mod limits {
    pub const STATIC: f64 = 50.;
    pub const MOTION: f64 = 300.;
    pub const GPS_ONLY: f64 = 500.;
    pub const LEVEL: f64 = 150.;
    pub const WINDOW: f64 = 180.;
    pub const LEAK: f64 = 500.;
    pub const RATE: f64 = 300.;
    pub const DRIFT: f64 = 150.;
    pub const JUMP: f64 = 100.;
    pub const SHORT: f64 = 5.;
}
use limits::*;

/// Minimum GPS climb in feet for learning the cabin response.
pub use flightdeck_ownship::altimetry::limits::LEARNING_CLIMB_FT;
use flightdeck_ownship::altimetry::limits::{OUTSIDE, PRESSURIZED};
/// Minimum level observation time for leak detection.
pub const LEAK_OBSERVATION_SECONDS: f64 = WINDOW;

/// Cabin response learned from a climb.
#[derive(serde::Serialize, Debug, PartialEq, Eq, Clone, Copy, Default)]
pub enum Behaviour {
    /// Insufficient or ambiguous climb.
    #[default]
    Unknown,
    /// Cabin follows outside air.
    Outside,
    /// Cabin moves substantially less than GPS.
    Pressurized,
}

/// Synchronized altitude changes in feet.
#[derive(Clone, Copy, Debug)]
pub struct Changes {
    /// Outside static pressure altitude.
    pub panel: f64,
    /// Geometric altitude.
    pub gps: f64,
    /// Cabin pressure altitude.
    pub cabin: f64,
    /// Duration of the common interval.
    pub seconds: f64,
    /// Change of baro minus GPS since the last setting, if known.
    pub drift: Option<f64>,
}

/// One candidate finding in a window.
#[derive(serde::Serialize, Debug, PartialEq, Eq, Clone, Copy)]
pub enum Finding {
    /// No rule fired.
    Clear,
    /// Panel static pressure may be frozen.
    StaticBlocked,
    /// Cabin altitude is rising while the aircraft remains level.
    CabinLeak,
    /// Review the last altimeter setting.
    OldSetting,
    /// Short cabin pressure transient. Log only.
    Vent,
}

/// Classify a complete GPS climb by the magnitude of cabin response.
#[must_use]
pub fn learn(gps: f64, cabin: f64) -> Behaviour {
    if !gps.is_finite() || !cabin.is_finite() || gps < LEARNING_CLIMB_FT {
        return Behaviour::Unknown;
    }
    match cabin.abs() / gps {
        r if r >= OUTSIDE && cabin > 0. => Behaviour::Outside,
        r if r <= PRESSURIZED => Behaviour::Pressurized,
        _ => Behaviour::Unknown,
    }
}

/// Apply the starting limits to a continuous window. For leak checks the caller
/// must also verify that intermediate samples stayed level.
#[must_use]
pub fn check(mode: Behaviour, d: Changes) -> Finding {
    let Changes {
        panel,
        gps,
        cabin,
        seconds,
        drift,
    } = d;
    if seconds <= 0. || ![panel, gps, cabin, seconds].into_iter().all(f64::is_finite) {
        return Finding::Clear;
    }
    let motion = if mode == Behaviour::Pressurized {
        gps.abs() >= GPS_ONLY
    } else {
        gps.abs() >= MOTION && cabin.abs() >= MOTION && gps.signum() == cabin.signum()
    };
    if panel.abs() < STATIC && motion {
        return Finding::StaticBlocked;
    }
    if !level(panel, gps) {
        return Finding::Clear;
    }
    if mode == Behaviour::Pressurized
        && seconds >= WINDOW
        && cabin >= LEAK
        && cabin * 60. / seconds >= RATE
    {
        return Finding::CabinLeak;
    }
    if drift.is_some_and(|v| v.is_finite() && v.abs() > DRIFT) {
        return Finding::OldSetting;
    }
    if mode == Behaviour::Outside
        && seconds <= SHORT
        && cabin.abs() >= JUMP
        && (cabin - panel).abs() >= JUMP
        && (cabin - gps).abs() >= JUMP
    {
        return Finding::Vent;
    }
    Finding::Clear
}

/// True within the starting level-flight tolerances.
#[must_use]
pub fn level(panel: f64, gps: f64) -> bool {
    panel.abs() <= LEVEL && gps.abs() <= LEVEL
}
