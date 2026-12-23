//! The symbols a pilot may give a waypoint.

use sim_glass::{Canvas, Point, Rgba8, Theme, pt};

use sim3x_avionics::navdata::UserSymbol;

use super::style::bold;

const BLUE: Rgba8 = Rgba8::rgb(70, 140, 230);
const GREY: Rgba8 = Rgba8::rgb(150, 156, 162);
const TOWN: Rgba8 = Rgba8::rgb(238, 200, 84);

/// Draws one, `half` its size.
pub(crate) fn draw(c: &mut Canvas<'_>, at: Point, half: f32, symbol: UserSymbol) {
    let place = |x: f32, y: f32| pt(at.x + x * half, at.y + y * half);
    let square = |x: f32, top: f32, bottom: f32| {
        [
            place(-x, top),
            place(x, top),
            place(x, bottom),
            place(-x, bottom),
        ]
    };
    match symbol {
        UserSymbol::Waypoint => {
            c.edged_polygon(&square(0.8, -0.8, 0.8), Theme::WHITE, 1.0, Theme::BLACK);
            c.text(at, bold(half, Theme::BLACK), "U");
        }
        UserSymbol::Flag => {
            c.line(place(-0.5, -1.0), place(-0.5, 1.0), 2.5, Theme::WHITE);
            let cloth = [place(-0.4, -1.0), place(0.9, -0.5), place(-0.4, 0.05)];
            c.edged_polygon(&cloth, Theme::RED, 1.0, Theme::BLACK);
        }
        UserSymbol::Airport => {
            c.disc(at, half * 0.95, Theme::BLACK);
            c.disc(at, half * 0.84, BLUE);
            c.line(place(-0.45, 0.45), place(0.45, -0.45), 3.0, Theme::WHITE);
        }
        UserSymbol::Heliport => {
            c.disc(at, half * 0.95, Theme::BLACK);
            c.disc(at, half * 0.84, BLUE);
            c.text(at, bold(half * 0.95, Theme::WHITE), "H");
        }
        UserSymbol::Fuel => {
            c.edged_polygon(&square(0.55, -0.9, 0.9), BLUE, 1.0, Theme::BLACK);
            c.polygon(&square(0.35, -0.7, -0.15), Theme::WHITE);
            let hose = [
                place(0.55, -0.3),
                place(0.95, -0.1),
                place(0.95, 0.6),
                place(0.55, 0.5),
            ];
            c.path(&hose, 1.5, Theme::WHITE);
        }
        UserSymbol::Tower => {
            let mast = [place(-0.6, 0.95), place(0.0, -0.8), place(0.6, 0.95)];
            c.path(&mast, 4.0, Theme::BLACK);
            c.path(&mast, 2.0, GREY);
            c.line(place(-0.35, 0.2), place(0.35, 0.2), 2.0, GREY);
            c.disc(place(0.0, -0.85), half * 0.22, Theme::RED);
        }
        UserSymbol::Town => {
            let house = |x: f32, top: f32| {
                [
                    place(x - 0.42, 0.85),
                    place(x - 0.42, top),
                    place(x, top - 0.45),
                    place(x + 0.42, top),
                    place(x + 0.42, 0.85),
                ]
            };
            c.edged_polygon(&house(0.45, -0.2), TOWN, 1.0, Theme::BLACK);
            c.edged_polygon(&house(-0.45, 0.15), TOWN, 1.0, Theme::BLACK);
        }
    }
}
