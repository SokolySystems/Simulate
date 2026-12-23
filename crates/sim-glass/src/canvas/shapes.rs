//! Shapes, by where they are and what they are painted with.

use indicate_instrument_scene::{PaintMode, Rgba8};

use super::{Canvas, reach};
use crate::{Point, Rect, Theme, polar};

/// Bands a shaded rectangle is painted in.
const SHADING_BANDS: u8 = 8;
/// Height of a band of a larger shaded area, pixels.
const BAND_PX: f32 = 7.0;
/// The most bands an area is shaded in.
const MOST_BANDS: u8 = 40;
/// Points that round one corner.
const CORNER_POINTS: usize = 4;

impl Canvas<'_> {
    /// Fills a rectangle.
    pub fn fill(&mut self, r: Rect, colour: Rgba8) {
        self.set_fill(colour);
        self.write(|w| w.rect(PaintMode::Fill, r.x, r.y, r.w, r.h));
    }

    /// Outlines a rectangle, the line centred on its edge.
    pub fn frame(&mut self, r: Rect, width: f32, colour: Rgba8) {
        self.set_stroke(colour, width);
        self.write(|w| w.rect(PaintMode::Stroke, r.x, r.y, r.w, r.h));
    }

    /// Fills a rectangle shaded from `top` to `bottom`.
    pub fn shade(&mut self, r: Rect, top: Rgba8, bottom: Rgba8) {
        let count = (r.h / BAND_PX).clamp(f32::from(SHADING_BANDS), f32::from(MOST_BANDS));
        let bands = count.floor();
        for band in 0..bands as u8 {
            let t = f32::from(band);
            let slice = Rect::new(r.x, r.y + r.h * t / bands, r.w, r.h / bands);
            self.fill(slice, Theme::mix(top, bottom, t / (bands - 1.0)));
        }
    }

    /// Draws a line.
    pub fn line(&mut self, from: Point, to: Point, width: f32, colour: Rgba8) {
        let Some([from, to]) = reach::line(from, to) else {
            return;
        };
        self.set_stroke(colour, width);
        self.write(|w| w.line(from.x, from.y, to.x, to.y));
    }

    /// Draws a line `width` wide with a darker edge, so it reads over a picture.
    pub fn edged_line(&mut self, from: Point, to: Point, width: f32, colour: Rgba8) {
        self.line(from, to, width + 2.0, Theme::with_alpha(Theme::BLACK, 170));
        self.line(from, to, width, colour);
    }

    /// Draws a chain of lines.
    pub fn path(&mut self, points: &[Point], width: f32, colour: Rgba8) {
        self.set_stroke(colour, width);
        if points.iter().copied().all(reach::reaches) {
            if points.len() > 1 {
                self.write(|w| w.polyline(&raw(points)));
            }
            return;
        }
        for part in reach::path(points) {
            self.write(|w| w.polyline(&raw(&part)));
        }
    }

    /// Fills a polygon.
    pub fn polygon(&mut self, points: &[Point], colour: Rgba8) {
        self.set_fill(colour);
        self.write_polygon(PaintMode::Fill, points);
    }

    /// Fills a polygon and draws its edge.
    pub fn edged_polygon(&mut self, points: &[Point], fill: Rgba8, width: f32, edge: Rgba8) {
        self.set_fill(fill);
        self.set_stroke(edge, width);
        self.write_polygon(PaintMode::FillStroke, points);
    }

    /// Draws a polygon's edge.
    pub fn outline(&mut self, points: &[Point], width: f32, colour: Rgba8) {
        self.set_stroke(colour, width);
        self.write_polygon(PaintMode::Stroke, points);
    }

    /// Fills a disc.
    pub fn disc(&mut self, centre: Point, radius: f32, colour: Rgba8) {
        if let Some(corners) = reach::far_circle(centre, radius) {
            return self.polygon(&corners, colour);
        }
        self.set_fill(colour);
        self.write(|w| w.circle(PaintMode::Fill, centre.x, centre.y, radius));
    }

    /// Draws a circle.
    pub fn ring(&mut self, centre: Point, radius: f32, width: f32, colour: Rgba8) {
        if let Some(corners) = reach::far_circle(centre, radius) {
            return self.path(&corners, width, colour);
        }
        self.set_stroke(colour, width);
        self.write(|w| w.circle(PaintMode::Stroke, centre.x, centre.y, radius));
    }

    /// Draws an arc from `start` through `sweep`, both radians clockwise from straight up.
    pub fn arc(
        &mut self,
        centre: Point,
        radius: f32,
        [start, sweep]: [f32; 2],
        width: f32,
        colour: Rgba8,
    ) {
        self.set_stroke(colour, width);
        // The scene measures its angles clockwise from +x.
        let from_x = start - std::f32::consts::FRAC_PI_2;
        self.write(|w| w.arc(centre.x, centre.y, radius, from_x, sweep));
    }

    /// Fills a rectangle with rounded corners and draws its edge, either of them optional.
    pub fn rounded(
        &mut self,
        r: Rect,
        radius: f32,
        fill: Option<Rgba8>,
        edge: Option<(f32, Rgba8)>,
    ) {
        let corners = rounded_corners(r, radius);
        match (fill, edge) {
            (Some(fill), Some((width, edge))) => self.edged_polygon(&corners, fill, width, edge),
            (Some(fill), None) => self.polygon(&corners, fill),
            (None, Some((width, edge))) => self.outline(&corners, width, edge),
            (None, None) => {}
        }
    }

    fn write_polygon(&mut self, paint: PaintMode, points: &[Point]) {
        let raw = if points.iter().copied().all(reach::reaches) {
            raw(points)
        } else {
            raw(&reach::polygon(points))
        };
        if raw.len() > 2 {
            self.write(|w| w.polygon(paint, &raw));
        }
    }
}

fn raw(points: &[Point]) -> Vec<[f32; 2]> {
    points.iter().map(|p| [p.x, p.y]).collect()
}

fn rounded_corners(r: Rect, radius: f32) -> Vec<Point> {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let quarter = std::f32::consts::FRAC_PI_2;
    let centres = [
        crate::pt(r.right() - radius, r.y + radius),
        crate::pt(r.right() - radius, r.bottom() - radius),
        crate::pt(r.x + radius, r.bottom() - radius),
        crate::pt(r.x + radius, r.y + radius),
    ];
    centres
        .iter()
        .enumerate()
        .flat_map(|(corner, centre)| {
            (0..CORNER_POINTS).map(move |step| {
                let t = step as f32 / (CORNER_POINTS as f32 - 1.0);
                polar(*centre, radius, (corner as f32 + t) * quarter)
            })
        })
        .collect()
}
