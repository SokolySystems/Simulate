//! The panel's place in windows of every shape.

use super::*;

fn place(window_px: [u32; 2], size: GlassSize) -> Placement {
    let mut placement = Placement::default();
    if size == GlassSize::Whole {
        placement.next_size();
    }
    placement.on(window_px, SafeAreaInsets::NONE)
}

#[test]
fn it_is_inside_the_window_and_keeps_its_shape() {
    for window_px in [[1_280, 720], [3_456, 2_234], [900, 1_400], [640, 480]] {
        for size in [GlassSize::Below, GlassSize::Whole] {
            let rect = place(window_px, size).face_rect();
            assert!(rect.x >= 0.0 && rect.x + rect.width <= 1.0, "{rect:?}");
            assert!(rect.y >= 0.0 && rect.y + rect.height <= 1.0, "{rect:?}");
            let [width, height] = window_px.map(|px| px as f32);
            let shape = rect.width * width / (rect.height * height);
            let whole = FACE_PX[0] as f32 / FACE_PX[1] as f32;
            assert!((shape - whole).abs() < 0.01, "{shape} of {whole}");
        }
    }
}

#[test]
fn a_pixel_of_the_window_finds_the_screen_below_it() {
    let window_px = [2_560, 1_600];
    let placement = place(window_px, GlassSize::Below);
    let rect = placement.screen_rect();
    let corner = [f64::from(rect.x) * 2_560.0, f64::from(rect.y) * 1_600.0];
    let at = placement.on_face(corner);
    let (x, y) = (sim3x::face::SCREEN.x, sim3x::face::SCREEN.y);
    assert!((at.x - x).abs() < 1.0 && (at.y - y).abs() < 1.0, "{at:?}");
}
