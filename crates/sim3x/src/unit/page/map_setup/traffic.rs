//! What the map shows of the traffic.

use sim3x_avionics::suite::settings::{MapSetup, Shown};

use super::super::super::View;
use super::super::super::forms::Row;
use super::super::map::{changed, layer};
use super::super::traffic;
use super::ranges;

/// The rows of the tab.
pub(super) fn rows(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.map;
    let auto = [("Auto", Shown::Auto)];
    let fewer = [("Off", Shown::Off), ("Auto", Shown::Auto)];
    let vectors = changed(setup, |setup: &mut MapSetup| {
        setup.traffic.relative_vectors = !setup.traffic.relative_vectors;
    });
    vec![
        layer(setup, "Traffic Data", |l| &mut l.traffic),
        ranges(setup, "Traffic Symbol", &auto, |s| &mut s.traffic.symbols),
        ranges(setup, "Traffic Label", &fewer, |s| &mut s.traffic.labels),
        ranges(setup, "Traffic Identifier", &fewer, |s| {
            &mut s.traffic.idents
        }),
        Row::switch("Relative Vectors", setup.traffic.relative_vectors, vectors),
        traffic::shown(view),
    ]
}
