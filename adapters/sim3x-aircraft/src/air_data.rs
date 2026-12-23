//! The air data computer: pressures and the vertical accelerometer in, airspeed,
//! pressure altitude and vertical speed out.

use sim_indicate::pressure_altitude_m;
use sim3x_avionics::earth::FEET_PER_METRE;
use sim3x_avionics::sensed::AirData;

const KNOTS_PER_M_S: f64 = 3_600.0 / 1_852.0;
const STANDARD_GRAVITY_M_S2: f64 = 9.806_65;
const FREEZING_K: f64 = 273.15;
/// Bandwidth of the filter that joins the pressure altitude, true over a long time, to
/// the accelerometer, true over a short one, radians per second.
const BANDWIDTH_RAD_S: f64 = 0.8;
const DAMPING: f64 = 0.8;
/// A pressure altitude this far from the filter's is a new start, not a climb, metres.
const RESTART_M: f64 = 150.0;

/// What the pressure sensors, the temperature probe and the accelerometer read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pressures {
    /// Airspeed the pitot pressure shows, metres per second.
    pub(crate) indicated_m_s: f64,
    /// Static pressure, pascals.
    pub(crate) static_pa: f64,
    /// Temperature at the probe, kelvin.
    pub(crate) temperature_k: Option<f64>,
    /// Acceleration upward, gravity removed, metres per second squared.
    pub(crate) upward_m_s2: Option<f64>,
    /// Acceleration along the lift, in g.
    pub(crate) normal_g: Option<f64>,
}

/// The computer's memory: its altitude and vertical speed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct AirDataComputer {
    motion: Option<[f64; 2]>,
}

impl AirDataComputer {
    /// The readings after `dt_s` with `pressures`, for a wing that stalls at `stall_kt`.
    /// Without a usable static pressure there are none.
    pub(crate) fn step(
        &mut self,
        pressures: Option<Pressures>,
        stall_kt: f64,
        dt_s: f64,
    ) -> Option<AirData> {
        let read = pressures.and_then(|p| Some((p, pressure_altitude_m(p.static_pa)?)));
        let Some((pressures, measured_m)) = read else {
            self.motion = None;
            return None;
        };
        let [mut height_m, mut climb_m_s] = self
            .motion
            .filter(|[height, _]| (height - measured_m).abs() < RESTART_M)
            .unwrap_or([measured_m, 0.0]);
        let error_m = measured_m - height_m;
        climb_m_s += (pressures.upward_m_s2.unwrap_or(0.0)
            + BANDWIDTH_RAD_S * BANDWIDTH_RAD_S * error_m)
            * dt_s;
        height_m += (climb_m_s + 2.0 * DAMPING * BANDWIDTH_RAD_S * error_m) * dt_s;
        self.motion = Some([height_m, climb_m_s]);
        let ias_kt = (pressures.indicated_m_s * KNOTS_PER_M_S).max(0.0);
        Some(AirData {
            ias_kt,
            pressure_alt_ft: height_m * FEET_PER_METRE,
            vs_fpm: climb_m_s * FEET_PER_METRE * 60.0,
            oat_c: pressures.temperature_k.map(|kelvin| kelvin - FREEZING_K),
            aoa: pressures
                .normal_g
                .and_then(|normal_g| lift_used(normal_g, ias_kt, stall_kt)),
        })
    }
}

/// How much of the lift the wing can give at `ias_kt` it is giving, one at the stall.
/// Too slow for the probe to feel the air there is no reading.
fn lift_used(normal_g: f64, ias_kt: f64, stall_kt: f64) -> Option<f64> {
    const LEAST_KT: f64 = 25.0;
    (ias_kt >= LEAST_KT).then(|| (normal_g * (stall_kt / ias_kt).powi(2)).clamp(0.0, 1.2))
}

/// Acceleration upward of a body feeling the specific force `down_m_s2` along the local
/// vertical, positive down, gravity removed.
pub(crate) fn upward(down_m_s2: f64) -> f64 {
    -down_m_s2 - STANDARD_GRAVITY_M_S2
}

/// `m_s2` in g.
pub(crate) fn in_g(m_s2: f64) -> f64 {
    m_s2 / STANDARD_GRAVITY_M_S2
}
