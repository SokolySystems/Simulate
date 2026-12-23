//! The obstacles on the maps.

use sim_glass::{Canvas, MapProjection, Point, Rgba8, Theme, polar, pt};

use sim3x_avionics::navdata::Obstacle;

use super::super::super::View;
use super::super::super::detail::Shows;
use super::super::super::style::narrow;
use super::super::layers::Bands;

/// Obstacles higher than this above the ground have the tall symbol, feet.
const TALL_FT: f64 = 1_000.0;
/// Obstacles one scene has room for.
const MOST: usize = 120;

/// The obstacles, coloured by how close their tops are to the aircraft's altitude, each
/// with the height of its top above the sea and above the ground.
pub(crate) fn draw(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let bands = Bands::of(view.suite);
    let ink = Shows::on(view, map).ground().ink();
    let shown = map.rect.inset(6.0);
    let near = view.cache.around.obstacles.iter();
    let near = near.map(|o| (o, map.project(o.at.lat_deg, o.at.lon_deg)));
    for (obstacle, at) in near.filter(|(_, at)| shown.contains(*at)).take(MOST) {
        let colour = bands.and_then(|bands| bands.colour(obstacle.top_msl_ft));
        symbol(c, at, obstacle, colour.unwrap_or(ink));
        let text = format!("{:.0}({:.0})", obstacle.top_msl_ft, obstacle.height_ft);
        let below = pt(at.x, at.y + 9.0);
        c.text(below, narrow(9.0, ink), &text);
    }
}

/// A tent, or a mast when it is tall, with rays round its top when it is lighted.
fn symbol(c: &mut Canvas<'_>, foot: Point, obstacle: &Obstacle, colour: Rgba8) {
    let tall = obstacle.height_ft > TALL_FT;
    let [half, high] = if tall { [4.5, 21.0] } else { [6.0, 12.0] };
    let top = pt(foot.x, foot.y - high);
    let shape = [pt(foot.x - half, foot.y), top, pt(foot.x + half, foot.y)];
    for (width, colour) in [(4.6, Theme::BLACK), (2.4, colour)] {
        c.path(&shape, width, colour);
        if tall {
            let bar = foot.y - high * 0.42;
            c.line(
                pt(foot.x - 2.6, bar),
                pt(foot.x + 2.6, bar),
                width * 0.8,
                colour,
            );
        }
        if obstacle.lighted {
            for ray in [-1.9_f32, -0.95, 0.0, 0.95, 1.9] {
                c.line(
                    polar(top, 4.0, ray),
                    polar(top, 8.0, ray),
                    width * 0.65,
                    colour,
                );
            }
        }
    }
    c.disc(pt(foot.x, foot.y - 1.0), 1.8, colour);
}
