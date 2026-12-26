//! Electrical controls and indications for a conventional engine instrument bank.

/// Which properties exist on this engine, independently of legacy fallback values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EngineSources {
    /// Crankshaft speed.
    pub rpm: bool,
    /// Exhaust probe.
    pub egt: bool,
    /// Volumetric flow.
    pub flow: bool,
    /// Oil pressure.
    pub pressure: bool,
    /// Oil temperature.
    pub temperature: bool,
}

/// Held clock buttons. Select and control can be pressed together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    /// Upper button.
    pub environment: bool,
    /// Lower left button.
    pub select: bool,
    /// Lower right button.
    pub control: bool,
}

/// Split master, auxiliary panel controls and individual failures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// Battery contactor.
    pub battery: bool,
    /// Alternator field switch.
    pub alternator: bool,
    /// Avionics load switch.
    pub avionics: bool,
    /// Left and right pump failures.
    pub failed_pumps: [bool; 2],
    /// Diagnosed left and right tank sender faults.
    pub failed_senders: [bool; 2],
    /// Failed oil temperature transmitter.
    pub failed_oil_temperature: bool,
    /// Failed oil pressure transmitter, independent of the pressure switch.
    pub failed_oil_pressure: bool,
    /// Open turn coordinator feed.
    pub failed_turn_feed: bool,
    /// Loss of the electric heading reference.
    pub failed_heading: bool,
    /// Annunciator dim detent.
    pub dim: bool,
    /// Momentary annunciator test.
    pub test: bool,
    /// Clock keys.
    pub buttons: Buttons,
    /// Manual EGT reference, divisions above the bottom of the arc.
    pub peak_divisions: u8,
}

impl Switches {
    /// Initial detents when starting in flight or parked.
    #[must_use]
    pub const fn new(powered: bool) -> Self {
        Self {
            battery: powered,
            alternator: powered,
            avionics: powered,
            failed_pumps: [false; 2],
            failed_senders: [false; 2],
            failed_oil_temperature: false,
            failed_oil_pressure: false,
            failed_turn_feed: false,
            failed_heading: false,
            dim: false,
            test: false,
            peak_divisions: 0,
            buttons: Buttons {
                environment: false,
                select: false,
                control: false,
            },
        }
    }
}

/// The upper field displays one connected source at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Environment {
    /// Main bus voltage.
    Volts(f32),
    /// Outside air in °F.
    Fahrenheit(f32),
    /// Outside air in °C.
    Celsius(f32),
}

/// Labels on the bottom clock field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Timing {
    /// Universal time.
    #[default]
    Universal,
    /// Local time.
    Local,
    /// Flight hours and minutes.
    Flight,
    /// Stopwatch.
    Elapsed,
    /// LCD segment test.
    Test,
}

/// Lower window and its active mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeField {
    /// Selected label.
    pub mode: Timing,
    /// Seconds since midnight or timer origin.
    pub seconds: u32,
    /// Zero-based digit to blank during the dark phase of setting.
    pub hide_digit: Option<u8>,
}

/// Instantaneous illumination after power, individual timers and test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Warnings {
    /// Low fuel or sender failure, left then right.
    pub fuel: [bool; 2],
    /// Oil pressure switch.
    pub oil: bool,
    /// Low pump suction, left then right.
    pub vacuum: [bool; 2],
    /// Low bus voltage.
    pub volts: bool,
    /// Reduced intensity.
    pub dim: bool,
}

/// Live windows carried with the mechanical pointer poses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Windows {
    /// Switched receiver supply on this installation.
    pub avionics_powered: bool,
    /// Upper LCD, blank when disconnected.
    pub upper: Option<Environment>,
    /// Lower LCD, blank when disconnected.
    pub lower: Option<TimeField>,
    /// Tachometer counter in tenths of an hour.
    pub tach_tenths: Option<u32>,
    /// Oil switch counter in tenths of an hour.
    pub oil_tenths: Option<u32>,
    /// Warning and caution lamps.
    pub warnings: Warnings,
}

impl crate::InstrumentNeedles {
    /// Apply receiver power after sampling the radios, retaining mechanical OBS
    /// settings. A panel without this installation has its own power logic.
    pub fn apply_receiver_power(&mut self) {
        if self.auxiliary.is_some_and(|w| !w.avionics_powered) {
            let panel = &mut self.analog;
            for radio in &mut panel.receivers {
                *radio = super::Receiver {
                    course_rad: radio.course_rad,
                    ..Default::default()
                };
            }
            panel.adf = super::DirectionFinder::default();
            panel.dme = None;
            panel.markers = super::MarkerLamps::default();
            panel.transponder = super::TransponderHead::default();
        }
    }
}

/// Mechanical positions during withdrawal. A visible remnant is never a valid radio sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deflections {
    /// Last physical lateral deviation in fractions of full scale.
    pub right: f32,
    /// Last physical vertical deviation in fractions of full scale.
    pub up: f32,
    /// Fraction of lateral needle exposed, complementary to the warning flag.
    pub lateral: f32,
    /// Fraction of vertical needle exposed, complementary to the warning flag.
    pub vertical: f32,
    /// Fraction of TO visible.
    pub to: f32,
    /// Fraction of FROM visible.
    pub from: f32,
}

/// Presentation only, isolated from receiver validity and autopilot guidance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Travel {
    /// Relative direction finder needle angle clockwise from the nose.
    pub bearing_rad: f32,
    /// Fraction of the heading warning visible.
    pub heading_flag: f32,
    /// Fraction of the turn warning visible.
    pub turn_flag: f32,
    /// Fraction of the attitude warning visible.
    pub attitude_flag: f32,
    /// NAV1 and NAV2 movements.
    pub nav: [Deflections; 2],
}

#[cfg(test)]
mod tests {
    use super::Windows;
    use crate::{InstrumentNeedles, analog::Receiver};

    #[test]
    fn receiver_outage_preserves_courses_and_other_installations() {
        let mut n = InstrumentNeedles::default();
        n.analog.receivers = [Receiver {
            course_rad: 1.5,
            right: Some(0.3),
            up: Some(0.1),
            ..Default::default()
        }; 2];
        n.analog.adf.bearing_rad = Some(0.7);
        n.analog.markers.middle = true;
        n.analog.magnetic_rad = Some(0.6);
        let raw = n.analog;
        n.apply_receiver_power();
        assert_eq!(n.analog, raw);
        n.auxiliary = Some(Windows {
            avionics_powered: true,
            ..Default::default()
        });
        n.apply_receiver_power();
        assert_eq!(n.analog, raw);
        n.auxiliary = Some(Windows::default());
        n.apply_receiver_power();
        for r in n.analog.receivers {
            assert_eq!((r.course_rad, r.right, r.up), (1.5, None, None));
        }
        assert_eq!(n.analog.adf.bearing_rad, None);
        assert!(!n.analog.markers.middle);
        assert_eq!(n.analog.magnetic_rad, Some(0.6));
    }
}
