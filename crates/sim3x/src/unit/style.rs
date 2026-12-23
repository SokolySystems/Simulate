//! The lettering of the display.

use sim_glass::{FaceId, Rgba8, Text};

/// Digits and labels of the flight instruments.
pub(crate) const fn flight(size: f32, colour: Rgba8) -> Text {
    Text::new(FaceId::Flight, size, colour)
}

/// Labels and values of pages and buttons.
pub(crate) const fn bold(size: f32, colour: Rgba8) -> Text {
    Text::new(FaceId::Bold, size, colour)
}

/// Running text.
pub(crate) const fn plain(size: f32, colour: Rgba8) -> Text {
    Text::new(FaceId::Regular, size, colour)
}

/// Names that must fit narrow places.
pub(crate) const fn narrow(size: f32, colour: Rgba8) -> Text {
    Text::new(FaceId::Condensed, size, colour)
}

/// Pounds in a kilogram.
pub(crate) const LB_PER_KG: f64 = 2.204_622_6;

/// The see-through plate behind the tapes.
pub(crate) const TAPE: Rgba8 = Rgba8::rgba(0, 0, 0, 92);
/// The darker plate behind a readout.
pub(crate) const PLATE: Rgba8 = Rgba8::rgba(8, 10, 12, 200);
/// The edge of a readout.
pub(crate) const PLATE_EDGE: Rgba8 = Rgba8::rgb(150, 158, 164);
/// The blue of the mode annunciator.
pub(crate) const MODE_TOP: Rgba8 = Rgba8::rgb(20, 44, 120);
/// Its lower edge.
pub(crate) const MODE_BOTTOM: Rgba8 = Rgba8::rgb(8, 20, 66);
/// The dark ground of the bars.
pub(crate) const BAR: Rgba8 = Rgba8::rgb(18, 20, 23);

/// Whether something that flashes shows now: half a second on, half off.
pub(crate) fn flash(now_s: f64) -> bool {
    now_s.rem_euclid(1.0) < 0.5
}

/// `degrees` as three digits, north being 360.
pub(crate) fn compass(degrees: f64) -> String {
    let whole = degrees.round().rem_euclid(360.0);
    let whole = if whole < 0.5 { 360.0 } else { whole };
    format!("{whole:03.0}")
}

/// `seconds` as minutes and seconds, or hours and minutes from an hour on.
pub(crate) fn duration(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    let (hours, minutes, secs) = (whole / 3_600, whole / 60 % 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

/// A distance with the figures that matter: tenths below a hundred miles.
pub(crate) fn distance(nm: f64) -> String {
    if nm < 99.95 {
        format!("{nm:.1}")
    } else {
        format!("{nm:.0}")
    }
}
