//! Starting pressure limits shared by the live display and flight-test replay.

/// Maximum live observation age. Stationary GPS has a separate display-only hold.
pub const FRESH_MS: u64 = 2500;
/// Maximum separation for learning, recovery and pressure comparisons.
pub const PAIR_MS: u64 = 500;
/// Maximum interval between observations in a continuous climb.
pub const GAP_MS: u64 = 2200;
/// Minimum uninterrupted GPS climb to learn or restore a cabin response.
pub const LEARNING_CLIMB_FT: f64 = 1500.;
/// Minimum fraction of signed GPS travel followed by outside air.
pub const OUTSIDE: f64 = 0.85;
/// Maximum fraction of GPS climb in a pressurized cabin.
pub const PRESSURIZED: f64 = 0.60;
/// Ground speed must be below this for a parked comparison.
pub const PARKED_KT: f64 = 2.;
/// Ground speed above this may be a launch, before flight is confirmed.
pub const MOVING_KT: f64 = 30.;

pub(super) const LOSS_MS: u64 = 4000;
pub(super) const STEADY_FT: f64 = 30.;
pub(super) const PARKED_FT: f64 = 200.;
pub(super) const SHIFT_FT: f64 = 300.;
pub(super) const GPS_MARGIN_FT: f64 = 100.;
pub(super) const DWELL_MS: u64 = 30_000;
// Exclude level GPS wander. The shortfall budget admits ordinary sensor
// staggering but catches a seal after about 142 ft of geometric motion.
pub(super) const CABIN_TRAVEL_FT: f64 = 120.;
pub(super) const CABIN_SHORTFALL_FT: f64 = 120.;
pub(super) const WEATHER_FPM: f64 = 15.;
pub(super) const RAISE_MS: u64 = 3000;
pub(super) const CLEAR_MS: u64 = 5000;
/// Maximum separation for the setting check and rejecting device pressure, including replay.
pub const MAX_SKEW_MS: u64 = 1500;
pub(super) const CHECK_FT: f64 = 150.;
pub(super) const TEMPERATURE: f64 = 0.06;
pub(super) const CLEAR_RATIO: f64 = 0.8;
pub(super) const LOWEST_FT: f64 = -1500.;

/// Shortest useful separation of local dial reports in inches of mercury.
pub(super) const OFFER_IN_HG: f64 = 0.02;
pub(super) const STD_UP_FT: f64 = 18_000.;
pub(super) const STD_DOWN_FT: f64 = 17_800.;
pub(super) const FIELD_NM: f64 = 2.;
pub(super) const HOLD_MS: u64 = 30_000;
/// Valid pressure settings accepted by both the dial and observation store.
pub const DIAL_HPA: std::ops::RangeInclusive<f64> = 850.0..=1100.;
/// Maximum radius of the METAR search.
pub const RANGE_NM: f64 = 100.;
/// Report age at which an observation expires.
pub const MAX_AGE_S: i64 = 90 * 60;
/// Maximum number of selectable observations on the page.
pub const ROWS: usize = 3;
/// Minimum improvement before switching the incumbent offered station.
pub const HANDOFF_NM: f64 = 5.;
