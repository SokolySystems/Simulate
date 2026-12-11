//! FAA AC 150/5340-1M Appendix A Fig. A-1 / A-2 condensed aviation block
//! numerals and parallel-runway designator letters (`L` / `C` / `R`).

use super::super::runways_iac::append_ring_polygon_feature;
use super::{EndSpec, RunwayMarkContext};

type Quad = [(f64, f64); 4];

const fn rect_quad(u0: f64, u1: f64, v0: f64, v1: f64) -> Quad {
    [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
}

const TOP_CAP: Quad = [(0.00, 0.835), (1.00, 0.835), (0.80, 1.00), (0.20, 1.00)];
const BOT_CAP: Quad = [(0.20, 0.00), (0.80, 0.00), (1.00, 0.165), (0.00, 0.165)];

const GLYPH_0: &[Quad] = &[
    BOT_CAP,
    TOP_CAP,
    rect_quad(0.00, 0.25, 0.165, 0.835),
    rect_quad(0.75, 1.00, 0.165, 0.835),
];

const GLYPH_1: &[Quad] = &[
    rect_quad(0.42, 0.78, 0.00, 1.00),
    [(0.10, 0.72), (0.42, 0.835), (0.42, 1.00), (0.10, 0.86)],
];

const GLYPH_2: &[Quad] = &[
    TOP_CAP,
    rect_quad(0.00, 0.25, 0.72, 0.835),
    rect_quad(0.75, 1.00, 0.56, 0.835),
    [(0.00, 0.165), (0.34, 0.165), (1.00, 0.56), (0.70, 0.56)],
    rect_quad(0.00, 1.00, 0.00, 0.165),
];

const GLYPH_3: &[Quad] = &[
    BOT_CAP,
    TOP_CAP,
    rect_quad(0.00, 0.25, 0.73, 0.835),
    rect_quad(0.00, 0.25, 0.165, 0.27),
    rect_quad(0.75, 1.00, 0.57, 0.835),
    rect_quad(0.32, 0.88, 0.43, 0.57),
    rect_quad(0.75, 1.00, 0.165, 0.43),
];

const GLYPH_4: &[Quad] = &[
    rect_quad(0.66, 0.92, 0.00, 1.00),
    rect_quad(0.00, 0.66, 0.27, 0.44),
    rect_quad(0.92, 1.00, 0.27, 0.44),
    [(0.00, 0.44), (0.28, 0.44), (0.66, 1.00), (0.40, 1.00)],
];

const GLYPH_5: &[Quad] = &[
    rect_quad(0.00, 1.00, 0.835, 1.00),
    rect_quad(0.00, 0.25, 0.46, 0.835),
    [(0.25, 0.46), (1.00, 0.46), (0.84, 0.62), (0.25, 0.62)],
    rect_quad(0.75, 1.00, 0.165, 0.46),
    BOT_CAP,
    rect_quad(0.00, 0.25, 0.165, 0.28),
];

const GLYPH_6: &[Quad] = &[
    BOT_CAP,
    TOP_CAP,
    rect_quad(0.00, 0.25, 0.165, 0.835),
    rect_quad(0.75, 1.00, 0.72, 0.835),
    [(0.25, 0.44), (1.00, 0.44), (0.84, 0.59), (0.25, 0.59)],
    rect_quad(0.75, 1.00, 0.165, 0.44),
];

const GLYPH_7: &[Quad] = &[
    rect_quad(0.00, 1.00, 0.835, 1.00),
    [(0.14, 0.00), (0.43, 0.00), (1.00, 0.835), (0.71, 0.835)],
];

const GLYPH_8: &[Quad] = &[
    BOT_CAP,
    TOP_CAP,
    rect_quad(0.00, 0.25, 0.57, 0.835),
    rect_quad(0.75, 1.00, 0.57, 0.835),
    rect_quad(0.10, 0.90, 0.43, 0.57),
    rect_quad(0.00, 0.25, 0.165, 0.43),
    rect_quad(0.75, 1.00, 0.165, 0.43),
];

const GLYPH_9: &[Quad] = &[
    BOT_CAP,
    TOP_CAP,
    rect_quad(0.75, 1.00, 0.165, 0.835),
    rect_quad(0.00, 0.25, 0.165, 0.28),
    [(0.16, 0.41), (0.75, 0.41), (0.75, 0.56), (0.00, 0.56)],
    rect_quad(0.00, 0.25, 0.56, 0.835),
];

const GLYPH_L: &[Quad] = &[
    rect_quad(0.00, 0.28, 0.165, 1.00),
    rect_quad(0.00, 1.00, 0.00, 0.165),
];

const GLYPH_C: &[Quad] = &[
    BOT_CAP,
    TOP_CAP,
    rect_quad(0.00, 0.26, 0.165, 0.835),
    rect_quad(0.74, 1.00, 0.72, 0.835),
    rect_quad(0.74, 1.00, 0.165, 0.28),
];

const GLYPH_R: &[Quad] = &[
    rect_quad(0.00, 0.26, 0.00, 1.00),
    [(0.26, 0.835), (1.00, 0.835), (0.80, 1.00), (0.26, 1.00)],
    rect_quad(0.74, 1.00, 0.57, 0.835),
    [(0.26, 0.43), (0.84, 0.43), (1.00, 0.57), (0.26, 0.57)],
    [(0.68, 0.00), (0.98, 0.00), (0.68, 0.43), (0.40, 0.43)],
];

/// Emits painted FAA AC 150/5340-1M runway designators (`04R`, `22L`, `19`, etc.) and returns
/// the offset (metres inward from `end.start_ecef`) at which the markings end.
pub(super) fn append_designator_markings(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
    piano_end_offset_m: f64,
) -> f64 {
    let Some((digits, suffix)) = parse_runway_designator(end.desig) else {
        return piano_end_offset_m.max(6.0);
    };
    let mut scale = (ctx.width_m / 30.0).clamp(0.42, 1.0);
    let digit_adv = 6.1_f64;
    let gap = 3.0_f64;
    let char_h = 18.3_f64;
    let raw_row_w = f64::from(digits.len() as u32) * digit_adv
        + f64::from(digits.len().saturating_sub(1) as u32) * gap;
    let max_row_w = (ctx.width_m * 0.68).max(8.0);
    if raw_row_w * scale > max_row_w {
        scale = (max_row_w / raw_row_w).clamp(0.30, scale);
    }
    let row_gap = if suffix.is_some() { 6.1 * scale } else { 0.0 };
    let total_h = char_h * scale * if suffix.is_some() { 2.0 } else { 1.0 } + row_gap;
    let base_pad = if piano_end_offset_m > 1.0 {
        12.0 * scale
    } else {
        10.0 * scale
    };
    let y0 = end.disp_m + piano_end_offset_m + base_pad;
    if y0 + total_h + 24.0 > end.disp_m + end.usable_len_m * 0.48 {
        return piano_end_offset_m.max(6.0);
    }

    let mut cur_y = y0;
    if let Some(ltr) = suffix {
        let lw = digit_adv * scale;
        emit_glyph_char(
            out,
            first,
            ctx,
            end,
            "ltr",
            0,
            ltr,
            cur_y,
            -0.5 * lw,
            lw,
            char_h * scale,
        );
        cur_y += char_h * scale + row_gap;
    }

    let dw = digit_adv * scale;
    let dgap = gap * scale;
    let row_w = raw_row_w * scale;
    let mut cur_x = -0.5 * row_w;
    for (idx, ch) in digits.chars().enumerate() {
        emit_glyph_char(
            out,
            first,
            ctx,
            end,
            "num",
            idx,
            ch,
            cur_y,
            cur_x,
            dw,
            char_h * scale,
        );
        cur_x += dw + dgap;
    }
    (cur_y + char_h * scale) - end.disp_m
}

fn parse_runway_designator(raw: &str) -> Option<(String, Option<char>)> {
    let upper = raw.trim().to_ascii_uppercase();
    let mut digits = String::with_capacity(2);
    let mut suffix = None;
    for ch in upper.chars() {
        if ch.is_ascii_digit() && suffix.is_none() && digits.len() < 2 {
            digits.push(ch);
        } else if matches!(ch, 'L' | 'C' | 'R') && !digits.is_empty() && suffix.is_none() {
            suffix = Some(ch);
        } else {
            return None;
        }
    }
    (!digits.is_empty()).then_some((digits, suffix))
}

fn glyph_quads(ch: char) -> &'static [Quad] {
    match ch {
        '0' => GLYPH_0,
        '1' => GLYPH_1,
        '2' => GLYPH_2,
        '3' => GLYPH_3,
        '4' => GLYPH_4,
        '5' => GLYPH_5,
        '6' => GLYPH_6,
        '7' => GLYPH_7,
        '8' => GLYPH_8,
        '9' => GLYPH_9,
        'L' => GLYPH_L,
        'C' => GLYPH_C,
        'R' => GLYPH_R,
        _ => &[],
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_glyph_char(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
    tag: &str,
    char_idx: usize,
    ch: char,
    y_bottom: f64,
    x_left: f64,
    width_m: f64,
    height_m: f64,
) {
    let pt = |u: f64, v: f64| {
        let along = y_bottom + v * height_m;
        let across = x_left + u * width_m;
        let g = flightdeck_link::planet::ecef_to_geodetic(
            end.start_ecef + end.inward_fwd * along + end.inward_right * across,
        );
        [g.lon_deg(), g.lat_deg()]
    };
    for (q_idx, &[a, b, c, d]) in glyph_quads(ch).iter().enumerate() {
        let p0 = pt(a.0, a.1);
        let ring = [p0, pt(b.0, b.1), pt(c.0, c.1), pt(d.0, d.1), p0];
        append_ring_polygon_feature(
            out,
            first,
            &format!(
                "dsg_{}_{}:{}:{}:{}:{}",
                end.suffix, tag, ctx.code, ctx.rwy_id, char_idx, q_idx
            ),
            "rwy_designator",
            ctx.dest_flag,
            ctx.towered_flag,
            &ring,
        );
    }
}
