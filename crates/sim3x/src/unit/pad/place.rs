//! Typing a place: a latitude and a longitude, a figure at a time.

use sim_glass::{ButtonLook, Rect, Rgba8, Theme, Ui, polar, pt};

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavDb, NavPoint, PointKind};

use super::super::act::{Act, KeyCap, Pad};
use super::super::style::bold;

/// The letter of the longitude: before it stand that of the latitude, two figures of
/// degrees and five of minutes and thousandths; after it three of degrees and five.
const EAST: usize = 8;
/// The last figure.
const LAST: usize = 16;

/// `at` as it stands on the keypad.
pub(super) fn typed(at: LatLon) -> String {
    let part = |deg: f64, [plus, minus]: [char; 2], figures: usize| {
        let letter = if deg < 0.0 { minus } else { plus };
        let thousandths = (deg.abs() * 60_000.0).round();
        let whole = (thousandths / 60_000.0).floor();
        let rest = thousandths - whole * 60_000.0;
        format!("{letter}{whole:0figures$.0}{rest:05.0}")
    };
    let north = part(at.lat_deg, ['N', 'S'], 2);
    let east = part(at.lon_deg, ['E', 'W'], 3);
    format!("{north}{east}")
}

/// The place that stands on the keypad, or why it is none.
pub(super) fn meant(typed: &str) -> Result<LatLon, &'static str> {
    let part = |from: usize, figures: usize| {
        let minutes = from + figures;
        let whole: f64 = typed.get(from..minutes)?.parse().ok()?;
        let thousandths: f64 = typed.get(minutes..minutes + 5)?.parse().ok()?;
        Some((whole, thousandths / 1_000.0))
    };
    let (lat, lat_min) = part(1, 2).ok_or("Enter a location")?;
    let (lon, lon_min) = part(EAST + 1, 3).ok_or("Enter a location")?;
    if lat_min >= 60.0 || lon_min >= 60.0 {
        return Err("Minutes must be below 60");
    }
    let (lat, lon) = (lat + lat_min / 60.0, lon + lon_min / 60.0);
    if lat > 90.0 {
        return Err("Latitude must not exceed 90°");
    }
    if lon > 180.0 {
        return Err("Longitude must not exceed 180°");
    }
    let south = typed.starts_with('S');
    let west = typed.get(EAST..=EAST) == Some("W");
    Ok(LatLon::new(
        if south { -lat } else { lat },
        if west { -lon } else { lon },
    ))
}

/// What a place without a name is called: its degrees and minutes, `3905N07532W`.
fn name(at: LatLon) -> String {
    let part = |deg: f64, [plus, minus]: [char; 2], figures: usize| {
        let letter = if deg < 0.0 { minus } else { plus };
        let minutes = (deg.abs() * 60.0).round();
        let whole = (minutes / 60.0).floor();
        format!("{whole:0figures$.0}{:02.0}{letter}", minutes - whole * 60.0)
    };
    let north = part(at.lat_deg, ['N', 'S'], 2);
    let east = part(at.lon_deg, ['E', 'W'], 3);
    format!("{north}{east}")
}

/// A waypoint at a place that has none.
pub(crate) fn unnamed(at: LatLon, db: &dyn NavDb) -> NavPoint {
    let mut point = NavPoint::new(name(at), PointKind::User, at);
    point.elevation_ft = db.terrain_ft(at);
    point
}

/// The letter on the other side of the equator or of the first meridian.
const fn opposite(letter: char) -> char {
    match letter {
        'N' => 'S',
        'S' => 'N',
        'E' => 'W',
        _ => 'E',
    }
}

impl Pad {
    fn under_cursor(&self) -> char {
        self.typed.chars().nth(self.cursor).unwrap_or('0')
    }

    fn put_at(&mut self, at: usize, letter: char) {
        let old = self.typed.chars().enumerate();
        self.typed = old
            .map(|(index, kept)| if index == at { letter } else { kept })
            .collect();
    }

    fn move_cursor(&mut self, by: i32) {
        let to = self.cursor as i32 + by;
        self.cursor = to.clamp(0, LAST as i32) as usize;
    }

    /// Presses a key of the keypad of a place.
    pub(super) fn press_place(&mut self, key: KeyCap) {
        match key {
            KeyCap::Type(letter @ ('N' | 'S')) => self.put_at(0, letter),
            KeyCap::Type(letter @ ('E' | 'W')) => self.put_at(EAST, letter),
            KeyCap::Type(figure) if figure.is_ascii_digit() => {
                // The letters have keys of their own: a figure goes in the place after one.
                if !self.under_cursor().is_ascii_digit() {
                    self.move_cursor(1);
                }
                self.put_at(self.cursor, figure);
                self.move_cursor(1);
            }
            KeyCap::Backspace => self.move_cursor(-1),
            KeyCap::Cursor(by) => self.move_cursor(by),
            KeyCap::Spin(by) => {
                let now = self.under_cursor();
                let next = match now.to_digit(10) {
                    Some(figure) => (figure as i32 + by).rem_euclid(10) as u8,
                    None if by == 0 => return,
                    None => {
                        self.put_at(self.cursor, opposite(now));
                        return;
                    }
                };
                self.put_at(self.cursor, char::from(b'0' + next));
            }
            KeyCap::Type(_)
            | KeyCap::Sign
            | KeyCap::Enter
            | KeyCap::Transfer
            | KeyCap::EnterIdent => {}
        }
    }

    /// The key that turns the latitude or the longitude to the other side.
    pub(super) fn side(&self, longitude: bool) -> char {
        let at = if longitude { EAST } else { 0 };
        opposite(self.typed.chars().nth(at).unwrap_or('S'))
    }
}

/// The place as it stands, the figure the next key replaces lit.
pub(super) fn field(ui: &mut Ui<'_, '_, Act>, pad: &Pad, area: Rect) {
    ui.canvas.fill(area, Rgba8::rgb(64, 68, 72));
    ui.canvas.frame(area, 1.5, Theme::EDGE);
    let style = bold(17.0, Theme::CYAN);
    let step = ui.canvas.width(style, "0") + 1.5;
    let (upper, lower) = area.inset(3.0).split_top((area.h - 6.0) / 2.0);
    let start = |line: Rect| pt(line.x + 26.0, line.centre().y);
    let mut at = start(upper);
    for (index, letter) in pad.typed.chars().enumerate() {
        let (figures, longitude) = if index < EAST {
            (index, false)
        } else {
            (index - EAST, true)
        };
        if index == EAST {
            at = start(lower);
        }
        if index == pad.cursor {
            let behind = Rect::centred(at, step + 1.0, 23.0);
            ui.canvas.fill(behind, Rgba8::rgb(0, 106, 128));
        }
        ui.canvas.text(at, style, &letter.to_string());
        at.x += step;
        let degrees = if longitude { 3 } else { 2 };
        let mark = match figures {
            0 => " ",
            f if f == degrees => "°",
            f if f == degrees + 2 => ".",
            f if f == degrees + 5 => "'",
            _ => continue,
        };
        ui.canvas.text(pt(at.x - step * 0.25, at.y), style, mark);
        at.x += step * 0.5;
    }
}

/// The keys that move the cursor and turn the figure under it.
pub(super) fn arrows(ui: &mut Ui<'_, '_, Act>, area: Rect) {
    let keys = [
        (KeyCap::Cursor(-1), 270.0_f32),
        (KeyCap::Cursor(1), 90.0),
        (KeyCap::Spin(1), 0.0),
        (KeyCap::Spin(-1), 180.0),
    ];
    for (index, (key, toward)) in keys.into_iter().enumerate() {
        let cell = area.cell([4, 1], [index, 0], 6.0);
        ui.button_body(cell, ButtonLook::default());
        let corners = [0.0_f32, 120.0, 240.0]
            .map(|turn| polar(cell.centre(), 11.0, (toward + turn).to_radians()));
        ui.canvas.polygon(&corners, Theme::WHITE);
        ui.hit(cell, Act::Key(key));
    }
}
