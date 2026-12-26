//! Early split master and common suction manifold. No integration or display filtering.

use sim_core::{MagnetoSwitch, SystemControls};

/// MM 37-10-00 pp 209–210 specifies 4.5–5.5 inHg from 1200 rpm through full
/// throttle. Assume linear displacement until the regulator holds mid-band.
/// Each pump can carry the system alone (§7-43, 45). Upstream switches are
/// isolated by check valves, so pressures never add at the tee.
pub(super) fn suction(rpm: Option<f64>, failed: [bool; 2]) -> [Option<f64>; 2] {
    failed.map(|broken| {
        if broken {
            Some(0.)
        } else {
            rpm.map(|n| 5. * (n / 1200.).clamp(0., 1.))
        }
    })
}

/// MM 24-70-00 Tables 1–2, 24 V column. Fixed loads are the battery relay,
/// bus sense, turn coordinator and engine gauges. Assume the higher-power
/// landing lamp, maximum field load, both radios receiving and a powered
/// fan, audio panel, encoder and transponder. Omit unmodelled accessories.
pub(super) fn load(sys: &SystemControls, metering: bool) -> f64 {
    let switches = sys.auxiliary;
    let mut amps = 0.29 + 0.02 + 0.38;
    if !switches.failed_turn_feed {
        amps += 0.27;
    }
    if switches.alternator {
        amps += 0.29 + 1.63;
    }
    if switches.avionics {
        amps += 0.43 + 1.5 + 0.2 + 0.6 + 2. * 0.8;
    }
    if sys.landing_light {
        amps += 7.65;
    }
    if sys.pitot_heat {
        amps += 3.33;
    }
    if sys.starter || sys.magnetos == MagnetoSwitch::Start {
        amps += 86. + 0.85;
    }
    if metering {
        amps += 0.015; // Table note M
    }
    if switches.test {
        amps += 0.35;
    }
    amps
}

/// Available current, not the ammeter reading. §7-29 rates the alternator
/// at 60 A. Interpolate from no useful output at 600 rpm (pack idle) to
/// rated at 1500 rpm, an assumed curve through the §4 charging check.
fn capacity(rpm: f64) -> f64 {
    60. * ((rpm - 600.) / 900.).clamp(0., 1.)
}

/// Bus volts and battery shunt amps, positive into the battery. MM 24-00-00
/// interlocks ALT with BAT. §7-29,34–35 and MM 24-60-01 p 201 give the
/// 24 V battery and 28.5 V regulator. Quasi-static approximation: assume
/// 30 milliohms discharge resistance and 2 A charge acceptance, blending
/// to regulation as that current is reached. No battery depletion model.
pub(super) fn electrical(
    sys: &SystemControls,
    rpm: Option<f64>,
    metering: bool,
) -> Option<(f64, f64)> {
    let switches = sys.auxiliary;
    if !switches.battery {
        return None;
    }
    let available = if switches.alternator {
        capacity(rpm?)
    } else {
        0.
    };
    let current = (available - load(sys, metering)).min(2.);
    let voltage = 24. + current.min(0.) * 0.03 + current.max(0.) * (28.5 - 24.) / 2.;
    Some((voltage, current))
}
