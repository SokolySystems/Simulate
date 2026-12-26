//! Extra movements on preprinted conventional faces and fixed-width text for
//! their windows. The mesh supplies the journals, glass and graduated arcs.

use sim_core::{InstrumentNeedles, TickSpan};

mod receivers;
pub use receivers::ReceiverMotion;
use sim_core::analog::auxiliary::{Environment, TimeField, Timing, Windows};

#[cfg(test)]
mod tests;

/// The installed opposed scales use 62 degrees, measured clockwise from
/// twelve. The sweep is mirrored about the vertical between movements.
#[derive(Clone, Copy, Debug, Default)]
pub struct Movements {
    /// Left and right usable fuel in US gallons.
    pub usable_gal: [Option<f64>; 2],
    /// Oil temperature in °F.
    pub oil_temp_f: Option<f64>,
    /// Oil pressure in psi.
    pub oil_psi: Option<f64>,
    /// Thermocouple °F.
    pub egt_f: Option<f64>,
    /// Fuel flow in US gallons/hour.
    pub flow_gph: Option<f64>,
    /// Common suction inHg.
    pub suction_inhg: Option<f64>,
    /// Signed battery current in amperes.
    pub battery_a: Option<f64>,
    /// Manual peak index in scale divisions.
    pub peak_divisions: u8,
}

impl Movements {
    /// Use spare slots 29–31 of this installation, after its twelve
    /// shared layout slots. Never bind these channels on other panels.
    pub fn pose(self, needles: &mut InstrumentNeedles) {
        write_angles(needles, self.targets());
    }

    fn targets(self) -> [f64; 9] {
        let sweep = |value: Option<f64>, low: f64, high: f64, side: f64| {
            let deg = value
                .filter(|x| x.is_finite() && *x >= low)
                .map_or(126., |x| 121. - 62. * ((x - low) / (high - low)).min(1.));
            (side * deg).to_radians()
        };
        let [left, right] = self.usable_gal;
        // Cold oil can legitimately be below the first graduation.
        let at_stop = |x: f64| if x.is_finite() { x.max(0.) } else { x };
        // The shunt is centre-zero with no current. Overload stops at the peg.
        let amps = self
            .battery_a
            .filter(|v| v.is_finite())
            .map_or(0., |v| v.clamp(-60., 60.));
        [
            sweep(left, 0., 26.5, -1.),
            sweep(right, 0., 26.5, 1.),
            sweep(self.oil_temp_f.map(at_stop), 0., 250., -1.),
            sweep(self.oil_psi.map(at_stop), 0., 120., 1.),
            // Provisional EGT endpoints, 18 unnumbered divisions, 25 °F each.
            sweep(self.egt_f, 1200., 1650., -1.),
            sweep(self.flow_gph, 0., 18., 1.),
            sweep(self.suction_inhg, 3., 7., -1.),
            sweep(Some(amps), -60., 60., 1.),
            sweep(Some(f64::from(self.peak_divisions)), 0., 18., -1.),
        ]
    }
}

fn write_angles(needles: &mut InstrumentNeedles, angles: [f64; 9]) {
    for (i, angle) in angles.into_iter().enumerate() {
        needles.set(29 + i / 4, i % 4, angle);
    }
}

/// Physical hand positions saved with the fitted bank.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HandMotion {
    angles: Option<[f64; 9]>,
}

impl HandMotion {
    /// Follow independent movements after each plant step. Assume 120°/s
    /// on the electrical movements. Leave the suction gauge, thermocouple
    /// and manual reference on their independent drives.
    pub fn step(&mut self, span: TickSpan, input: Movements) {
        let targets = input.targets();
        let travel = span.as_seconds() * 120_f64.to_radians();
        let angles = self.angles.get_or_insert(targets);
        for (i, (position, target)) in angles.iter_mut().zip(targets).enumerate() {
            *position = if matches!(i, 4 | 6 | 8) {
                target
            } else {
                *position + (target - *position).clamp(-travel, travel)
            };
        }
    }

    /// Project a frozen sample, parking absent movements.
    pub fn pose(&self, needles: &mut InstrumentNeedles) {
        write_angles(
            needles,
            self.angles
                .unwrap_or_else(|| Movements::default().targets()),
        );
    }
}

/// An independent display surface, using the panel's existing glyph atlas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// OAT or volts.
    Environment,
    /// Selected time and mode.
    Time,
    /// Mechanical tachometer register.
    Tach,
    /// Pressure switch register.
    Hours,
    /// Paired low fuel message.
    Fuel,
    /// Oil pressure warning.
    Oil,
    /// Paired vacuum message.
    Vacuum,
    /// Low voltage warning.
    Volts,
}

/// One fixed-length row of atlas codes and its ink or emitted colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// Printable ASCII, space padded.
    pub bytes: [u8; 16],
    /// Number of cells covering the physical window.
    pub columns: u8,
    /// Linear RGB.
    pub rgb: [f32; 3],
    /// Lit legend, as opposed to reflected LCD or counter text.
    pub lit: bool,
}

impl std::fmt::Write for Line {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        for (cell, byte) in self
            .bytes
            .iter_mut()
            .skip(usize::from(self.columns))
            .zip(text.bytes())
        {
            *cell = byte;
            self.columns = self.columns.saturating_add(1);
        }
        Ok(())
    }
}

impl Window {
    /// The receiver token for an engine-window instrument profile.
    #[must_use]
    pub fn from_token(name: &str) -> Option<Self> {
        Some(match name {
            "environment" => Self::Environment,
            "time" => Self::Time,
            "tach" => Self::Tach,
            "hours" => Self::Hours,
            "fuel" => Self::Fuel,
            "oil" => Self::Oil,
            "vacuum" => Self::Vacuum,
            "volts" => Self::Volts,
            _ => return None,
        })
    }

    /// Resolve live codes without allocating or rebaking a texture.
    #[must_use]
    pub fn line(self, windows: Option<&Windows>) -> Line {
        let mut line = Line {
            bytes: [b' '; 16],
            columns: 0,
            rgb: [0.006; 3],
            lit: false,
        };
        if let Some(w) = windows {
            match self {
                Self::Environment => line.environment(w.upper),
                Self::Time => line.time(w.lower),
                Self::Hours => line.counter(w.oil_tenths),
                Self::Tach => line.counter(w.tach_tenths),
                _ => self.message(&mut line, w),
            }
        }
        line.columns = line.columns.max(1);
        line
    }

    fn message(self, line: &mut Line, windows: &Windows) {
        let w = windows.warnings;
        line.lit = true;
        // Assumed dimmer ratio. Keep the side letters at fixed positions.
        let bright = if w.dim { 0.25 } else { 1. };
        let amber = matches!(self, Self::Fuel | Self::Vacuum);
        let rgb = if amber {
            [1.12, 0.38, 0.018]
        } else {
            [1.12, 0.018, 0.008]
        };
        line.rgb = rgb.map(|v| v * bright);
        match self {
            Self::Fuel | Self::Vacuum => {
                let ([l, r], word) = if self == Self::Fuel {
                    (w.fuel, "LOW FUEL")
                } else {
                    (w.vacuum, "VAC")
                };
                if l || r {
                    line.print(format_args!(
                        "{} {word} {}",
                        if l { 'L' } else { ' ' },
                        if r { 'R' } else { ' ' }
                    ));
                }
            }
            Self::Oil if w.oil => {
                line.print(format_args!("OIL PRESS"));
            }
            Self::Volts if w.volts => {
                line.print(format_args!("VOLTS"));
            }
            _ => {}
        }
    }
}

impl Line {
    /// Appends text. The row truncates at its end and never reports an error.
    fn print(&mut self, text: std::fmt::Arguments<'_>) {
        let written = std::fmt::Write::write_fmt(self, text);
        debug_assert!(written.is_ok(), "a row accepts any text");
    }

    fn environment(&mut self, value: Option<Environment>) {
        match value {
            Some(Environment::Volts(v)) if v.is_finite() => {
                self.print(format_args!("{v:4.1} E"));
            }
            Some(Environment::Celsius(v)) if v.is_finite() => {
                self.print(format_args!("{v:4.0} C"));
            }
            Some(Environment::Fahrenheit(v)) if v.is_finite() => {
                self.print(format_args!("{v:4.0} F"));
            }
            _ => {}
        }
    }

    fn counter(&mut self, tenths: Option<u32>) {
        if let Some(t) = tenths {
            self.rgb = [0.86, 0.84, 0.77];
            self.print(format_args!("{:04}.{}", (t / 10) % 10_000, t % 10));
        }
    }

    fn time(&mut self, value: Option<TimeField>) {
        let Some(field) = value else { return };
        let label = match field.mode {
            Timing::Universal => "UT",
            Timing::Local => "LT",
            Timing::Flight => "FT",
            Timing::Elapsed => "ET",
            Timing::Test => {
                self.print(format_args!("88:88 UT LT FTET"));
                return;
            }
        };
        let n = if field.mode == Timing::Elapsed && field.seconds < 3600 {
            field.seconds
        } else {
            field.seconds / 60
        };
        self.print(format_args!("{:02}:{:02} {label}", n / 60, n % 60));
        if let Some(digit) = field.hide_digit {
            let pos = usize::from(digit);
            if let Some(cell) = self.bytes.get_mut(pos + usize::from(pos >= 2)) {
                *cell = b' ';
            }
        }
    }
}
