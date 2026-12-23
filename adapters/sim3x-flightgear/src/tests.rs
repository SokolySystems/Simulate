//! Lines as FlightGear writes them, and an aircraft flown through them.

mod flown;
mod reading;

use std::collections::BTreeMap;

use crate::protocol::Record;

/// The properties of an aircraft; those not named are ones it does not have.
#[derive(Debug, Clone, Default)]
struct Tree(BTreeMap<String, String>);

impl Tree {
    /// A Cessna on its way north-east over Delaware.
    fn flying() -> Self {
        let mut tree = Self::default();
        for (path, value) in [
            ("/sim/time/elapsed-sec", "81.25"),
            ("/sim/time/gmt", "2026-05-04T17:20:05"),
            ("/orientation/pitch-deg", "2.5"),
            ("/orientation/roll-deg", "-10"),
            ("/orientation/heading-magnetic-deg", "57"),
            ("/orientation/yaw-rate-degps", "-1.9"),
            ("/orientation/track-deg", "41"),
            ("/accelerations/pilot/y-accel-fps_sec", "3.2174"),
            ("/accelerations/pilot/z-accel-fps_sec", "-32.174"),
            (
                "/instrumentation/airspeed-indicator/indicated-speed-kt",
                "104",
            ),
            ("/instrumentation/altimeter/pressure-alt-ft", "3450"),
            ("/environment/temperature-degc", "8.5"),
            ("/environment/magnetic-variation-deg", "-12"),
            ("/position/latitude-deg", "39.1295"),
            ("/position/longitude-deg", "-75.4660"),
            ("/position/altitude-ft", "3520"),
            ("/velocities/groundspeed-kt", "112"),
            ("/velocities/vertical-speed-fps", "5"),
            ("/engines/engine[0]/rpm", "2310"),
            ("/consumables/fuel/tank[1]/level-gal_us", "19.5"),
            ("/controls/flight/aileron", "0.02"),
            ("/controls/flight/elevator", "-0.05"),
            ("/controls/flight/elevator-trim", "0.1"),
            ("/surface-positions/flap-pos-norm", "0.3333333333"),
        ] {
            tree.set(path, value);
        }
        tree
    }

    fn set(&mut self, path: &str, value: impl ToString) {
        self.0.insert(path.to_owned(), value.to_string());
    }

    /// The line FlightGear sends for it, made by its own rules from the file it is given.
    fn line(&self) -> String {
        let [out, ..] = crate::definitions();
        let between = |text: &str, from: &str, to: &str| {
            let (_, rest) = text.split_once(from).unwrap();
            rest.split_once(to).unwrap().0.to_owned()
        };
        let words = out
            .text
            .lines()
            .filter(|line| line.contains("<chunk>"))
            .map(|chunk| {
                let node = between(chunk, "<node>", "</node>");
                let value = self.0.get(&node).map_or("", String::as_str);
                between(chunk, "<format>", "</format>").replace("%s", value)
            });
        words.collect::<Vec<_>>().join("\t") + "\n"
    }

    fn record(&self) -> Record {
        Record::read(self.line().as_bytes()).unwrap()
    }
}
