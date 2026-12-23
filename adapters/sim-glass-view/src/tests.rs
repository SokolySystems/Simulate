use sim_glass::{
    Canvas, CanvasBuffers, FaceId, Faces, LayerId, Rect, SceneSlot, Text, Theme, UnitFrame, pt,
};
use sim_render::HeadlessGpu;

use super::*;

fn draw(size: [u32; 2], paint: impl FnOnce(&mut Canvas<'_>)) -> Vec<u8> {
    let faces = Faces::load().expect("the faces read");
    let scene = CanvasBuffers::new(faces)
        .scene(paint)
        .expect("the scene fits");
    let frame = UnitFrame {
        size,
        brightness: 1.0,
        maps: Vec::new(),
        scenes: vec![SceneSlot {
            rect: Rect::new(0.0, 0.0, size[0] as f32, size[1] as f32),
            scene,
        }],
    };
    pollster::block_on(async {
        let gpu = HeadlessGpu::new().await.expect("a GPU");
        let mut view = UnitView::new(&gpu.device, faces, size)
            .await
            .expect("a view");
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        view.encode(&gpu.device, &gpu.queue, &mut encoder, &frame, &[])
            .expect("the frame draws");
        let copy = Readback::record(&gpu.device, &mut encoder, view.texture());
        gpu.queue.submit([encoder.finish()]);
        copy.wait_blocking(&gpu.device)
            .expect("the picture reads back")
    })
}

fn pixel(rows: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
    let at = (y * width + x) * 4;
    [rows[at], rows[at + 1], rows[at + 2]]
}

#[test]
fn a_later_layer_covers_an_earlier_one() {
    let rows = draw([64, 64], |c| {
        c.layer(LayerId::Failure);
        c.fill(Rect::new(16.0, 16.0, 32.0, 32.0), Theme::RED);
        c.layer(LayerId::Background);
        c.fill(Rect::new(0.0, 0.0, 64.0, 64.0), Theme::GREEN);
    });
    let red = pixel(&rows, 64, 32, 32);
    assert!(red[0] > 200 && red[1] < 60, "{red:?}");
    let green = pixel(&rows, 64, 4, 4);
    assert!(green[1] > 200 && green[0] < 80, "{green:?}");
}

#[test]
fn a_run_is_lettered_where_its_point_says() {
    let rows = draw([200, 60], |c| {
        c.text(
            pt(100.0, 30.0),
            Text::new(FaceId::Bold, 30.0, Theme::WHITE),
            "H",
        );
    });
    let lit = |x: usize, y: usize| pixel(&rows, 200, x, y)[0] > 128;
    // The capital H spans the 30 pixels about its middle line and has a crossbar there.
    assert!(lit(100, 30));
    assert!(!lit(100, 20) && !lit(100, 40));
    assert!((60..140).any(|x| lit(x, 17)) && (60..140).all(|x| !lit(x, 11)));
}
