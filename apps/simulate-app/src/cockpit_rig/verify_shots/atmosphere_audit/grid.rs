use std::path::Path;

use super::super::{SHOT_SIZE, VerifyHarness, poll_gpu};
use crate::error::AppSimError;
use crate::gallery::save_png;
use crate::sky_rig::SkyFrame;

pub(super) fn settle_scenery_and_draw(
    h: &mut VerifyHarness,
    sky: &SkyFrame<'_>,
    min_frames: usize,
    quiet_target: usize,
    out: &Path,
) -> Result<(), AppSimError> {
    let _ = settle_scenery_and_draw_rgba(h, sky, min_frames, quiet_target, out)?;
    Ok(())
}

pub(super) fn settle_scenery_and_draw_rgba(
    h: &mut VerifyHarness,
    sky: &SkyFrame<'_>,
    min_frames: usize,
    quiet_target: usize,
    out: &Path,
) -> Result<Vec<u8>, AppSimError> {
    const MAX_FRAMES: usize = 340;
    let mut quiet = 0_usize;
    for frame in 0..MAX_FRAMES {
        let mode = h.rig.supervisor().viewport_mode();
        let cam = h.flight.display_camera(mode)?;
        h.rig.invalidate_chart();
        let _globe = h
            .rig
            .prepare_frame(&h.gpu.queue, SHOT_SIZE, &h.flight, &cam, sky, &[])?;
        poll_gpu(&h.gpu)?;
        let (pending, redraws, worker_pending) = h.rig.maps.as_ref().map_or((0, 0, false), |m| {
            (
                m.otw_pending_drapes(),
                m.drape_redraws_last_frame(),
                m.needs_redraw(),
            )
        });
        if pending == 0 && redraws == 0 && !worker_pending {
            quiet = quiet.saturating_add(1);
        } else {
            quiet = 0;
        }
        if frame + 1 >= min_frames && quiet >= quiet_target {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let rgba = h.draw_flight_overlay_rgba()?;
    save_png(out, SHOT_SIZE, rgba.clone())?;
    Ok(rgba)
}

pub(super) fn stitch_2x2_grid(
    panels: &[(&str, Vec<u8>); 4],
    out: &Path,
) -> Result<(), AppSimError> {
    const CELL_W: usize = 640;
    const CELL_H: usize = 360;
    const GRID_W: usize = CELL_W * 2;
    const GRID_H: usize = CELL_H * 2;
    let mut grid = vec![0_u8; GRID_W * GRID_H * 4];

    for (idx, (label, src)) in panels.iter().enumerate() {
        let ox = (idx % 2) * CELL_W;
        let oy = (idx / 2) * CELL_H;
        downsample_cell(src, ox, oy, GRID_W, &mut grid);
        draw_label_bar(&mut grid, GRID_W, ox + 10, oy + 10, label);
    }
    save_png(out, [GRID_W as u32, GRID_H as u32], grid)
}

pub(super) fn stitch_2x3_comparison_grid(
    panels: &[(&str, Vec<u8>); 6],
    out: &Path,
) -> Result<(), AppSimError> {
    const CELL_W: usize = 640;
    const CELL_H: usize = 360;
    const GRID_W: usize = CELL_W * 3;
    const GRID_H: usize = CELL_H * 2;
    let mut grid = vec![0_u8; GRID_W * GRID_H * 4];

    for (idx, (label, src)) in panels.iter().enumerate() {
        let ox = (idx % 3) * CELL_W;
        let oy = (idx / 3) * CELL_H;
        downsample_cell(src, ox, oy, GRID_W, &mut grid);
        draw_label_bar(&mut grid, GRID_W, ox + 10, oy + 10, label);
    }
    save_png(out, [GRID_W as u32, GRID_H as u32], grid)
}

fn downsample_cell(src: &[u8], ox: usize, oy: usize, grid_w: usize, dst: &mut [u8]) {
    let src_w = SHOT_SIZE[0] as usize;
    for cy in 0..360 {
        for cx in 0..640 {
            let sx = cx * 2;
            let sy = cy * 2;
            let mut acc = [0_u32; 4];
            for dy in 0..2 {
                for dx in 0..2 {
                    let s_idx = ((sy + dy) * src_w + (sx + dx)) * 4;
                    for (c, sum) in acc.iter_mut().enumerate() {
                        *sum =
                            sum.saturating_add(u32::from(src.get(s_idx + c).copied().unwrap_or(0)));
                    }
                }
            }
            let d_idx = ((oy + cy) * grid_w + (ox + cx)) * 4;
            for (c, sum) in acc.iter().enumerate() {
                if let Some(px) = dst.get_mut(d_idx + c) {
                    *px = (sum / 4) as u8;
                }
            }
        }
    }
}

fn draw_label_bar(dst: &mut [u8], grid_w: usize, x0: usize, y0: usize, text: &str) {
    let bar_w = (text.len() * 12 + 16).min(300);
    for dy in 0..24 {
        for dx in 0..bar_w {
            let idx = ((y0 + dy) * grid_w + (x0 + dx)) * 4;
            if let Some(slice) = dst.get_mut(idx..idx + 4) {
                for (ch, bg) in slice.iter_mut().zip([10_u16, 14, 22, 255]) {
                    *ch = if bg == 255 {
                        255
                    } else {
                        ((u16::from(*ch) * 3 + bg * 5) / 8) as u8
                    };
                }
            }
        }
    }
    for (ci, ch) in text.chars().enumerate() {
        let gx = x0 + 8 + ci * 12;
        let gy = y0 + 5;
        let bitmap = glyph_5x7(ch);
        for (ry, row) in bitmap.iter().enumerate() {
            for rx in 0..5 {
                if (row >> (4 - rx)) & 1 == 1 {
                    for sy in 0..2 {
                        for sx in 0..2 {
                            let idx = ((gy + ry * 2 + sy) * grid_w + (gx + rx * 2 + sx)) * 4;
                            if let Some(slice) = dst.get_mut(idx..idx + 4) {
                                slice.copy_from_slice(&[246, 249, 255, 255]);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        _ => [0x00; 7],
    }
}
