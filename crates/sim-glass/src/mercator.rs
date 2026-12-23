//! Where a place falls on a top-down map.
//!
//! The map engine draws the ground in Web Mercator; a panel draws its symbols over that
//! picture with this projection, so a symbol stands on the ground it names.

use serde::{Deserialize, Serialize};

use crate::{Point, Rect, pt};

/// Pixels across the whole world at zoom 0.
pub const TILE_PX: f64 = 512.0;
/// Latitude the projection ends at, degrees.
const LIMIT_LAT_DEG: f64 = 85.051_128;
/// Metres along the equator.
const EQUATOR_M: f64 = 40_075_016.686;

/// A top-down map: where it looks, how it is turned and how large it draws.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MapProjection {
    /// Latitude of the middle, degrees.
    pub lat_deg: f64,
    /// Longitude of the middle, degrees.
    pub lon_deg: f64,
    /// Web Mercator zoom of 512-pixel tiles.
    pub zoom: f64,
    /// The true bearing that points up the screen, degrees.
    pub up_true_deg: f64,
    /// The map's rectangle; its middle is where the map looks.
    pub rect: Rect,
}

fn world(lat_deg: f64, lon_deg: f64) -> [f64; 2] {
    let lat = lat_deg.clamp(-LIMIT_LAT_DEG, LIMIT_LAT_DEG).to_radians();
    let y = 0.5 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::TAU;
    [lon_deg / 360.0 + 0.5, y]
}

impl MapProjection {
    /// The zoom at which `metres` on the ground at `lat_deg` spans `pixels`.
    #[must_use]
    pub fn zoom_for(lat_deg: f64, metres: f64, pixels: f64) -> f64 {
        let span = EQUATOR_M * lat_deg.to_radians().cos().max(0.01) * pixels;
        (span / (TILE_PX * metres.max(1.0))).log2()
    }

    /// Metres of ground one pixel spans at the map's middle.
    #[must_use]
    pub fn metres_per_pixel(&self) -> f64 {
        EQUATOR_M * self.lat_deg.to_radians().cos() / (TILE_PX * self.zoom.exp2())
    }

    /// Where a place falls on the screen.
    #[must_use]
    pub fn project(&self, lat_deg: f64, lon_deg: f64) -> Point {
        let scale = TILE_PX * self.zoom.exp2();
        let [cx, cy] = world(self.lat_deg, self.lon_deg);
        let [px, py] = world(lat_deg, lon_deg);
        // The short way round when the map straddles the date line.
        let east = (px - cx + 0.5).rem_euclid(1.0) - 0.5;
        let (dx, dy) = (east * scale, (py - cy) * scale);
        let (sin, cos) = (-self.up_true_deg.to_radians()).sin_cos();
        let middle = self.rect.centre();
        pt(
            middle.x + (dx * cos - dy * sin) as f32,
            middle.y + (dx * sin + dy * cos) as f32,
        )
    }

    /// The latitude and longitude under a point of the screen, degrees.
    #[must_use]
    pub fn unproject(&self, at: Point) -> [f64; 2] {
        let scale = TILE_PX * self.zoom.exp2();
        let middle = self.rect.centre();
        let (x, y) = (f64::from(at.x - middle.x), f64::from(at.y - middle.y));
        let (sin, cos) = self.up_true_deg.to_radians().sin_cos();
        let (dx, dy) = (x * cos - y * sin, x * sin + y * cos);
        let [cx, cy] = world(self.lat_deg, self.lon_deg);
        let (wx, wy) = (cx + dx / scale, cy + dy / scale);
        let lat = (std::f64::consts::PI * (1.0 - 2.0 * wy)).sinh().atan();
        [lat.to_degrees(), (wx.rem_euclid(1.0) - 0.5) * 360.0]
    }

    /// The screen angle of a true bearing, radians clockwise from straight up.
    #[must_use]
    pub fn screen_angle(&self, true_deg: f64) -> f32 {
        (true_deg - self.up_true_deg).to_radians() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(up_true_deg: f64) -> MapProjection {
        MapProjection {
            lat_deg: 39.13,
            lon_deg: -75.47,
            zoom: 9.0,
            up_true_deg,
            rect: Rect::new(100.0, 50.0, 560.0, 640.0),
        }
    }

    #[test]
    fn a_screen_point_returns_to_itself_under_any_turn() {
        for up in [0.0, 37.0, 180.0, 301.5] {
            let map = map(up);
            let at = pt(222.0, 401.0);
            let [lat, lon] = map.unproject(at);
            let back = map.project(lat, lon);
            assert!((back.x - at.x).abs() < 0.01 && (back.y - at.y).abs() < 0.01);
        }
    }

    #[test]
    fn a_place_to_the_east_is_up_when_east_is_up() {
        let map = map(90.0);
        let east = map.project(39.13, -75.0);
        let middle = map.rect.centre();
        assert!(east.y < middle.y - 10.0);
        assert!((east.x - middle.x).abs() < 0.5);
    }

    #[test]
    fn the_zoom_for_a_range_draws_that_range() {
        let zoom = MapProjection::zoom_for(39.13, 10_000.0, 200.0);
        let map = MapProjection { zoom, ..map(0.0) };
        assert!((map.metres_per_pixel() - 50.0).abs() < 0.01);
    }

    #[test]
    fn a_map_on_the_date_line_draws_both_sides_together() {
        let map = MapProjection {
            lon_deg: 179.9,
            ..map(0.0)
        };
        let across = map.project(39.13, -179.9);
        assert!((across.x - map.rect.centre().x).abs() < 200.0);
    }
}
