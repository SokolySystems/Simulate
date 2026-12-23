//! What the map shows of the traffic.

use sim3x_avionics::suite::settings::{MapSetup, Shown};

use super::super::super::View;
use super::super::super::forms::Row;
use super::super::map::{changed, layer};
use super::super::traffic;
use super::shown;

/// The rows of the tab.
pub(super) fn rows(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.map;
    let now = setup.traffic;
    let auto = [("Auto", Shown::Auto)];
    let fewer = [("Off", Shown::Off), ("Auto", Shown::Auto)];
    let vectors = changed(setup, |setup: &mut MapSetup| {
        setup.traffic.relative_vectors = !setup.traffic.relative_vectors;
    });
    vec![
        layer(setup, "Traffic Data", |l| &mut l.traffic),
        shown(setup, "Traffic Symbol", now.symbols, &auto, |s, v| {
            s.traffic.symbols = v;
        }),
        shown(setup, "Traffic Label", now.labels, &fewer, |s, v| {
            s.traffic.labels = v;
        }),
        shown(setup, "Traffic Identifier", now.idents, &fewer, |s, v| {
            s.traffic.idents = v;
        }),
        Row::switch("Relative Vectors", now.relative_vectors, vectors),
        traffic::shown(view),
    ]
}
