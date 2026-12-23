//! What belongs under none of the other names.

use sim3x_avionics::suite::settings::MapSetup;

use super::super::super::forms::Row;
use super::switch;

pub(super) fn rows(setup: MapSetup) -> Vec<Row> {
    vec![switch(setup, "Field of View", |s| &mut s.field_of_view)]
}
