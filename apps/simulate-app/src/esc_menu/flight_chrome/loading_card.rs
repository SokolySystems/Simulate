//! Scenery loading progress card rendered during startup or teleport warmup.

use indicate_instrument_scene::{Anchor, HAlign, PaintMode, SceneWriter, VAlign};

use super::super::scene::{SceneResult, centre};
use super::super::view::{Palette, glyph_safe};
use crate::cockpit_rig::efb_chrome::EfbChrome;

/// In-flight scenery loading progress card shown while startup or teleport warmup holds flight
/// paused so 3D tiles and terrain can stream in cleanly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadingChrome {
    /// Card header text (e.g. `"LOADING 3D SCENERY"` or `"SCENERY READY"`).
    pub title: String,
    /// Detail status line (e.g. `"42 TILES READY - 8 FOREGROUND PENDING"`).
    pub detail: String,
    /// Action button label (e.g. `"FLY NOW (SPACE)"` or `"START FLIGHT (SPACE / ENTER)"`).
    pub action: String,
    /// Monotonic completion percentage (`0..=100`).
    pub progress_pct: u8,
    /// Whether foreground scenery is ready to begin flight.
    pub ready: bool,
}

/// Design-space coordinate frame used by `FlightChrome` for a `surface_px` window.
#[must_use]
pub fn flight_chrome_design(chrome: Option<&EfbChrome>, surface_px: [u32; 2]) -> [f32; 2] {
    let [sw, sh] = surface_px.map(|v| v.max(1) as f32);
    chrome.map_or([720.0 * sw / sh, 720.0], |c| c.design)
}

/// Design-space `[card_rect, action_button_rect]` (`[x, y, w, h]`) for [`LoadingChrome`].
#[must_use]
pub fn loading_card_rects(design: [f32; 2]) -> ([f32; 4], [f32; 4]) {
    let [dw, dh] = design;
    let cw = 430.0_f32.min((dw - 40.0).max(260.0));
    let ch = 114.0;
    let cx = (dw - cw) * 0.5;
    let cy = (dh * 0.44 - ch * 0.5).max(70.0);
    let bw = 270.0_f32.min((cw - 32.0).max(160.0));
    let bh = 26.0;
    let bx = cx + (cw - bw) * 0.5;
    let by = cy + ch - bh - 12.0;
    ([cx, cy, cw, ch], [bx, by, bw, bh])
}

/// Returns `true` when `cursor_px` hits the loading card action (`button` while streaming, or
/// the entire card once `ready` is true).
#[must_use]
pub fn hit_loading_action(
    cursor_px: [f64; 2],
    surface_px: [u32; 2],
    design: [f32; 2],
    ready: bool,
) -> bool {
    let [sw, sh] = surface_px.map(|v| f64::from(v.max(1)));
    let [dw, dh] = design;
    let [px, py] = cursor_px;
    let dx = (px / sw) as f32 * dw;
    let dy = (py / sh) as f32 * dh;
    let (card_rect, button_rect) = loading_card_rects(design);
    let target = if ready { card_rect } else { button_rect };
    let [rx, ry, rw, rh] = target;
    dx >= rx && dx <= rx + rw && dy >= ry && dy <= ry + rh
}

pub(super) fn paint_loading_card(
    w: &mut SceneWriter<'_>,
    card: &LoadingChrome,
    design: [f32; 2],
) -> SceneResult {
    let ([cx, cy, cw, ch], [bx, by, bw, bh]) = loading_card_rects(design);
    let border = if card.ready {
        Palette::FOCUS
    } else {
        Palette::EDGE
    };
    w.fill_color(Palette::CARD)?;
    w.stroke(border, 1.8)?;
    w.rect(PaintMode::FillStroke, cx, cy, cw, ch)?;

    let left = Anchor {
        h: HAlign::Left,
        v: VAlign::Middle,
    };
    let right = Anchor {
        h: HAlign::Right,
        v: VAlign::Middle,
    };
    let pct = card.progress_pct.min(100);
    w.fill_color(Palette::TITLE)?;
    w.text(
        cx + 16.0,
        cy + 19.0,
        12.0,
        left,
        &glyph_safe(&card.title, 34),
    )?;
    w.fill_color(if card.ready {
        Palette::READOUT
    } else {
        Palette::VALUE
    })?;
    w.text(
        cx + cw - 16.0,
        cy + 19.0,
        12.0,
        right,
        &glyph_safe(&format!("{pct} PCT"), 8),
    )?;

    w.fill_color(Palette::LABEL)?;
    w.text(
        cx + cw * 0.5,
        cy + 58.0,
        9.5,
        centre(),
        &glyph_safe(&card.detail, 46),
    )?;
    paint_loading_bar_and_button(w, [cx, cy, cw, ch], [bx, by, bw, bh], card, border)
}

fn paint_loading_bar_and_button(
    w: &mut SceneWriter<'_>,
    [cx, cy, cw, _ch]: [f32; 4],
    [bx, by, bw, bh]: [f32; 4],
    card: &LoadingChrome,
    border: indicate_instrument_scene::Rgba8,
) -> SceneResult {
    let pct = card.progress_pct.min(100);
    let tx = cx + 16.0;
    let ty = cy + 34.0;
    let tw = (cw - 32.0).max(20.0);
    let th = 10.0;
    w.fill_color(Palette::TRACK)?;
    w.rect(PaintMode::Fill, tx, ty, tw, th)?;
    let fill_w = tw * (f32::from(pct) / 100.0);
    if fill_w > 0.5 {
        w.fill_color(if card.ready {
            Palette::PRIMARY
        } else {
            Palette::VALUE
        })?;
        w.rect(PaintMode::Fill, tx, ty, fill_w, th)?;
    }
    w.fill_color(if card.ready {
        Palette::PRIMARY
    } else {
        Palette::BUTTON
    })?;
    w.stroke(border, 1.4)?;
    w.rect(PaintMode::FillStroke, bx, by, bw, bh)?;
    w.fill_color(Palette::TITLE)?;
    w.text(
        bx + bw * 0.5,
        by + bh * 0.5,
        10.0,
        centre(),
        &glyph_safe(&card.action, 32),
    )
}

#[cfg(test)]
mod tests {
    use super::{LoadingChrome, hit_loading_action, loading_card_rects};
    use crate::esc_menu::flight_chrome::tessellate_flight_chrome;

    #[test]
    fn hit_test_matches_button_while_loading_and_full_card_when_ready() {
        let surface = [1280_u32, 720];
        let design = [1280.0_f32, 720.0];
        let ([cx, cy, _cw, _ch], [bx, by, bw, bh]) = loading_card_rects(design);
        let on_card_header = [f64::from(cx + 24.0), f64::from(cy + 16.0)];
        let on_button = [f64::from(bx + bw * 0.5), f64::from(by + bh * 0.5)];
        let outside = [20.0_f64, 20.0];

        assert!(!hit_loading_action(on_card_header, surface, design, false));
        assert!(hit_loading_action(on_button, surface, design, false));
        assert!(hit_loading_action(on_card_header, surface, design, true));
        assert!(hit_loading_action(on_button, surface, design, true));
        assert!(!hit_loading_action(outside, surface, design, true));
    }

    #[test]
    fn loading_card_tessellates_while_streaming_and_when_ready() {
        let streaming = LoadingChrome {
            title: "LOADING 3D SCENERY".to_owned(),
            detail: "24 TILES READY - 6 FOREGROUND PENDING".to_owned(),
            action: "FLY NOW (SPACE)".to_owned(),
            progress_pct: 64,
            ready: false,
        };
        let ready = LoadingChrome {
            title: "SCENERY READY".to_owned(),
            detail: "48 3D TILES READY".to_owned(),
            action: "START FLIGHT (SPACE / ENTER)".to_owned(),
            progress_pct: 100,
            ready: true,
        };
        let v1 = tessellate_flight_chrome(None, None, None, None, Some(&streaming), [1280, 720]);
        let v2 = tessellate_flight_chrome(None, None, None, None, Some(&ready), [1280, 720]);
        assert!(v1.is_ok_and(|verts| !verts.is_empty()));
        assert!(v2.is_ok_and(|verts| !verts.is_empty()));
    }
}
