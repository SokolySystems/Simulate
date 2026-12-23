//! The lines that go to and from FlightGear, and the files that tell it what is in them.
//!
//! Every value is sent as text. A property the aircraft does not have is then an empty
//! word, where a number would be a zero and look like a reading.

use std::fmt::Write as _;

use crate::error::ProtocolError;

/// The beginning of every line from FlightGear.
const GREETING: &str = "sim3x-1 ";
/// Aircraft around whose reports are sent.
pub(crate) const TRAFFIC: usize = 8;
/// The time the simulation has run, seconds. It stands still in a pause.
pub(crate) const CLOCK: &str = "/sim/time/elapsed-sec";

const FLIGHT: [&str; 25] = [
    CLOCK,
    "/sim/time/gmt",
    "/orientation/pitch-deg",
    "/orientation/roll-deg",
    "/orientation/heading-magnetic-deg",
    "/orientation/yaw-rate-degps",
    "/orientation/track-deg",
    "/accelerations/pilot/y-accel-fps_sec",
    "/accelerations/pilot/z-accel-fps_sec",
    "/instrumentation/airspeed-indicator/indicated-speed-kt",
    "/instrumentation/altimeter/pressure-alt-ft",
    "/environment/temperature-degc",
    "/environment/magnetic-variation-deg",
    "/position/latitude-deg",
    "/position/longitude-deg",
    "/position/altitude-ft",
    "/velocities/groundspeed-kt",
    "/velocities/vertical-speed-fps",
    "/gear/gear[0]/wow",
    "/gear/gear[1]/wow",
    "/gear/gear[2]/wow",
    "/instrumentation/marker-beacon/outer",
    "/instrumentation/marker-beacon/middle",
    "/instrumentation/marker-beacon/inner",
    "/surface-positions/flap-pos-norm",
];
const SYSTEMS: [&str; 20] = [
    "/engines/engine[0]/rpm",
    "/engines/engine[0]/mp-osi",
    "/engines/engine[0]/fuel-flow-gph",
    "/engines/engine[0]/fuel-pressure-psi",
    "/engines/engine[0]/oil-pressure-psi",
    "/engines/engine[0]/oil-temperature-degf",
    "/engines/engine[0]/cht-degf",
    "/engines/engine[0]/egt-degf",
    "/consumables/fuel/tank[0]/level-gal_us",
    "/consumables/fuel/tank[1]/level-gal_us",
    "/systems/electrical/volts",
    "/systems/electrical/amps",
    "/controls/flight/aileron",
    "/controls/flight/elevator",
    "/controls/flight/elevator-trim",
    "/instrumentation/dme/in-range",
    "/instrumentation/dme/frequencies/selected-mhz",
    "/instrumentation/dme/indicated-distance-nm",
    "/sim3x/yoke/disconnect",
    "/sim3x/yoke/trim",
];
const RECEIVER: [&str; 8] = [
    "in-range",
    "nav-loc",
    "nav-id",
    "frequencies/selected-mhz",
    "radials/actual-deg",
    "radials/target-radial-deg",
    "gs-in-range",
    "gs-needle-deflection-deg",
];
const TARGET: [&str; 8] = [
    "valid",
    "callsign",
    "position/latitude-deg",
    "position/longitude-deg",
    "position/altitude-ft",
    "velocities/true-airspeed-kt",
    "velocities/vertical-speed-fps",
    "orientation/true-heading-deg",
];
/// The controls the servos move.
const CONTROLS: [&str; 3] = [
    "/controls/flight/aileron",
    "/controls/flight/elevator",
    "/controls/flight/elevator-trim",
];
/// What is set on the panel and used by FlightGear.
const SETTINGS: [&str; 10] = [
    "/instrumentation/comm[0]/frequencies/selected-mhz",
    "/instrumentation/comm[0]/frequencies/standby-mhz",
    "/instrumentation/comm[1]/frequencies/selected-mhz",
    "/instrumentation/comm[1]/frequencies/standby-mhz",
    "/instrumentation/nav[0]/frequencies/selected-mhz",
    "/instrumentation/nav[0]/frequencies/standby-mhz",
    "/instrumentation/nav[1]/frequencies/selected-mhz",
    "/instrumentation/nav[1]/frequencies/standby-mhz",
    "/instrumentation/transponder/id-code",
    "/instrumentation/altimeter/setting-inhg",
];

/// The property `name` of navigation receiver `index`.
pub(crate) fn receiver(index: usize, name: &str) -> String {
    format!("/instrumentation/nav[{index}]/{name}")
}

/// The property `name` of the aircraft around numbered `index`.
pub(crate) fn target(index: usize, name: &str) -> String {
    format!("/ai/models/aircraft[{index}]/{name}")
}

fn sent() -> Vec<String> {
    let mut paths: Vec<String> = FLIGHT
        .iter()
        .chain(&SYSTEMS)
        .map(ToString::to_string)
        .collect();
    paths.extend((0..2).flat_map(|n| RECEIVER.map(|name| receiver(n, name))));
    paths.extend((0..TRAFFIC).flat_map(|n| TARGET.map(|name| target(n, name))));
    paths
}

/// What FlightGear's properties were in one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    paths: Vec<String>,
    values: Vec<String>,
}

impl Record {
    /// Reads the `line` FlightGear sent.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError`] when it is no whole line of this protocol. Nothing of it
    /// can be used then.
    pub fn read(line: &[u8]) -> Result<Self, ProtocolError> {
        let text = std::str::from_utf8(line)?;
        let cut_off = ProtocolError::CutOff { length: line.len() };
        let text = text.strip_suffix('\n').ok_or(cut_off)?;
        let text = text.strip_prefix(GREETING).ok_or(ProtocolError::Foreign)?;
        let values: Vec<String> = text.split('\t').map(str::to_owned).collect();
        let paths = sent();
        if values.len() != paths.len() {
            return Err(ProtocolError::Values {
                expected: paths.len(),
                found: values.len(),
            });
        }
        Ok(Self { paths, values })
    }

    /// How long the simulation has run, seconds.
    #[must_use]
    pub fn clock_s(&self) -> Option<f64> {
        self.number(CLOCK)
    }

    /// The word at `path`, if the aircraft has the property.
    pub(crate) fn word(&self, path: &str) -> Option<&str> {
        let index = self.paths.iter().position(|sent| sent == path)?;
        self.values
            .get(index)
            .map(String::as_str)
            .filter(|word| !word.is_empty())
    }

    /// The number at `path`, if there is one.
    pub(crate) fn number(&self, path: &str) -> Option<f64> {
        let number: f64 = self.word(path)?.parse().ok()?;
        number.is_finite().then_some(number)
    }

    /// Whether the property at `path` is set.
    pub(crate) fn flag(&self, path: &str) -> bool {
        self.word(path) == Some("true") || self.number(path).is_some_and(|number| number != 0.0)
    }
}

/// A file for the folder `Protocol` of FlightGear's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// Its name, which FlightGear is given without the ending.
    pub name: &'static str,
    /// What is in it.
    pub text: String,
}

/// The files FlightGear reads to send and understand the lines.
#[must_use]
pub fn definitions() -> [Definition; 3] {
    let out: Vec<(String, &str)> = sent().into_iter().map(|path| (path, "string")).collect();
    let taken = |paths: &[&str], kind| paths.iter().map(|path| (path.to_string(), kind)).collect();
    let (controls, settings): (Vec<_>, Vec<_>) =
        (taken(&CONTROLS, "double"), taken(&SETTINGS, "double"));
    [
        define("sim3x-out.xml", "output", &out),
        define("sim3x-servos.xml", "input", &controls),
        define("sim3x-settings.xml", "input", &settings),
    ]
}

fn define(name: &'static str, direction: &str, chunks: &[(String, &str)]) -> Definition {
    let mut text = format!(
        "<?xml version=\"1.0\"?>\n<PropertyList>\n  <generic>\n    <{direction}>\n      \
         <line_separator>newline</line_separator>\n      <var_separator>tab</var_separator>\n"
    );
    for (index, (path, kind)) in chunks.iter().enumerate() {
        let format = match (direction, index) {
            ("output", 0) => format!("<format>{GREETING}%s</format>"),
            ("output", _) => "<format>%s</format>".to_owned(),
            _ => String::new(),
        };
        // Writing to a string cannot fail.
        writeln!(
            text,
            "      <chunk><name>{path}</name><type>{kind}</type>{format}<node>{path}</node></chunk>"
        )
        .ok();
    }
    text.push_str(&format!(
        "    </{direction}>\n  </generic>\n</PropertyList>\n"
    ));
    Definition { name, text }
}

/// A line for FlightGear with `values`.
pub(crate) fn line(values: &[f64]) -> String {
    let words: Vec<String> = values.iter().map(|value| format!("{value:.6}")).collect();
    words.join("\t") + "\n"
}
