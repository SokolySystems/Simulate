//! FlightDeckPad's altitude tag layout using the simulator's offline instrument face.

use flightdeck_map::navdata::RenderedAeroSprite;
use indicate_instrument_glyphs::{ADVANCE, CELL_H, CELL_W, PANEL_GLYPHS};

/// The same tag key drives the iPad CoreText and browser image providers.
pub(super) fn render(key: &str, ratio: f32) -> Option<RenderedAeroSprite> {
    let mut fields = key.split('|');
    let (class, theme) = (fields.next()?, fields.next()?);
    let top = fields.next()?;
    let bottom = fields.next().unwrap_or("");
    if !ratio.is_finite()
        || fields.next().is_some()
        || top.is_empty()
        || top.len().max(bottom.len()) > 8
    {
        return None;
    }
    let ink: [u8; 3] = match (class, theme) {
        ("B" | "D", "paper") => [22, 107, 181],
        ("B" | "D", "dark") => [42, 130, 214],
        ("C", "paper") => [158, 42, 124],
        ("C", "dark") => [190, 62, 147],
        _ => return None,
    };
    let scale = ratio.clamp(2.0, 3.0);
    let layout = Layout::new(class == "D", top, bottom)?;
    let width = (layout.width * scale).ceil() as u32;
    let height = (layout.height * scale).ceil() as u32;
    let anchor_x = width as f32 * 0.5;
    let anchor_y = height as f32 * 0.5;
    let mut rgba = Vec::with_capacity((4 * width * height) as usize);
    for row in 0..height {
        let y = (row as f32 + 0.5 - anchor_y) / scale;
        for col in 0..width {
            let x = (col as f32 + 0.5 - anchor_x) / scale;
            let dist = layout.distance(x, y);
            let fg = (0.5 - dist * scale).clamp(0., 1.);
            let halo = (0.5 - (dist - 0.73) * scale).clamp(0., 1.) * 0.94 * (1. - fg);
            let alpha = fg + halo;
            for (color, edge) in ink.into_iter().zip([7., 13., 22.]) {
                let channel = (f32::from(color) * fg + edge * halo) / alpha.max(f32::EPSILON);
                rgba.push(channel.round() as u8);
            }
            rgba.push((alpha * 255.).round() as u8);
        }
    }
    Some(RenderedAeroSprite {
        width,
        height,
        pixel_ratio: scale,
        anchor_x,
        anchor_y,
        rgba,
    })
}

struct Layout {
    width: f32,
    height: f32,
    corners: bool,
    bar: Option<f32>,
    cell: f32,
    dots: Vec<[f32; 2]>,
}

impl Layout {
    fn new(corners: bool, top: &str, bottom: &str) -> Option<Self> {
        let cell = if corners { 1.56 } else { 1.48 };
        let cap = CELL_H as f32 * cell;
        let advance = f32::from(ADVANCE) * cell;
        let text_width = advance * top.len().max(bottom.len()) as f32;
        let stacked = !bottom.is_empty();
        let bar = stacked.then_some(text_width + if corners { 5. } else { 7. });
        let mut width = bar.unwrap_or(text_width) + if corners { 16. } else { 11. };
        let content_h = if stacked { 2. * cap + 6. } else { cap };
        let mut height = content_h + if corners { 14.4 } else { 7.6 };
        if corners && !stacked {
            width = (text_width + 17.).max(cap + 18.);
            height = height.max(0.9 * width);
        }
        let mut dots = Vec::new();
        for (line, start) in [(top, -content_h / 2.), (bottom, 3.)] {
            for (i, symbol) in line.chars().enumerate() {
                let glyph = match symbol {
                    '+' => indicate_instrument_glyphs::Glyph::new('+', [0, 0, 4, 14, 4, 0, 0]),
                    _ => PANEL_GLYPHS.lookup(symbol)?.glyph,
                };
                let x = (i as f32 - line.len() as f32 / 2.) * advance;
                for row in 0..CELL_H {
                    for col in 0..CELL_W {
                        if glyph.pixel(col, row) {
                            dots.push([
                                x + (col as f32 + 1.) * cell,
                                start + (row as f32 + 0.5) * cell,
                            ]);
                        }
                    }
                }
            }
        }
        Some(Self {
            width,
            height,
            corners,
            bar,
            cell,
            dots,
        })
    }

    fn distance(&self, x: f32, y: f32) -> f32 {
        let mut d = f32::INFINITY;
        for &[cx, cy] in &self.dots {
            d = d.min((x - cx).abs().max((y - cy).abs()) - self.cell * 0.56);
        }
        let half = if self.corners { 1.225 } else { 1.175 };
        if let Some(bar) = self.bar {
            d = d.min((x.abs() - 0.5 * bar).max(y.abs() - half));
        }
        if self.corners {
            let inset_x = 0.5 * self.width - 2.6;
            let inset_y = 0.5 * self.height - 2.6;
            let leg = 7.2_f32.min(0.68 * inset_x.min(inset_y));
            let dx = inset_x - x.abs();
            let dy = inset_y - y.abs();
            let horizontal = (dy.abs() - half).max(dx - leg);
            let vertical = (dx.abs() - half).max(dy - leg);
            d = d.min(horizontal.min(vertical).max(-dx - half).max(-dy - half));
        }
        d
    }
}
