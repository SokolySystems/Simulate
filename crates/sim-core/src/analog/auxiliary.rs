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
