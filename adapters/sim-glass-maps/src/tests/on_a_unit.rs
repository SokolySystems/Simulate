use sim_glass::{
    CanvasBuffers, Faces, LayerId, MapDetail, MapProjection, Rect, SceneSlot, Sheet, Theme,
    UnitFrame,
};
use sim_glass_view::{Readback, UnitView};

use super::{above, from_above::colour, gpu, maps, settle, world::World};
use crate::palette;

/// A unit lays its symbols over the map: one placed on a lake comes to lie on the lake.
#[test]
fn a_symbol_lies_on_what_it_marks() {
    let size = [400, 300];
    let rect = Rect::new(60.0, 40.0, 300.0, 220.0);
    let lake = [39.695, -75.585];
    let projection = MapProjection {
        lat_deg: 39.68,
        lon_deg: -75.61,
        zoom: 10.6,
        up_true_deg: 57.0,
        rect,
    };
    let at = projection.project(lake[0], lake[1]);
    let faces = Faces::load().expect("the faces read");
    let scene = CanvasBuffers::new(faces)
        .scene(|canvas| {
            canvas.layer(LayerId::Background);
            canvas.fill(Rect::new(at.x - 3.0, at.y - 3.0, 6.0, 6.0), Theme::WHITE);
        })
        .expect("the scene fits");
    let world = World {
        name: "unit",
        zoom: projection.zoom,
        ponds: vec![lake],
        ..World::default()
    };
    let gpu = gpu();
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let detail = MapDetail {
        topography: false,
        ..MapDetail::default()
    };
    let frame = UnitFrame {
        size,
        brightness: 1.0,
        sheets: [
            Sheet {
                maps: vec![above(rect, projection, detail)],
                scenes: vec![SceneSlot {
                    rect: Rect::new(0.0, 0.0, size[0] as f32, size[1] as f32),
                    scene,
                }],
            },
            Sheet::default(),
        ],
    };
    settle(&gpu, &mut maps, &frame);
    let mut unit =
        pollster::block_on(UnitView::new(&gpu.device, faces, size)).expect("a display unit");
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    unit.encode(
        &gpu.device,
        &gpu.queue,
        &mut encoder,
        &frame,
        &maps.pictures(),
    )
    .expect("the unit draws");
    let copy = Readback::record(&gpu.device, &mut encoder, unit.texture());
    gpu.queue.submit([encoder.finish()]);
    let rgba = copy.wait_blocking(&gpu.device).expect("it reads back");
    let blue = |x: f32, y: f32| {
        let at = (y as usize * size[0] as usize + x as usize) * 4;
        let water = colour(palette::WATER);
        (0..3).all(|c| (f64::from(rgba[at + c]) - water[c]).abs() < 6.0)
    };
    let white = |x: f32, y: f32| rgba[(y as usize * size[0] as usize + x as usize) * 4] > 200;
    assert!(white(at.x, at.y), "the symbol is drawn");
    for (dx, dy) in [(5.0, 0.0), (-5.0, 0.0), (0.0, 5.0), (0.0, -5.0)] {
        assert!(blue(at.x + dx, at.y + dy), "water {dx}, {dy} from it");
    }
    for (dx, dy) in [(12.0, 0.0), (-12.0, 0.0), (0.0, 12.0), (0.0, -12.0)] {
        assert!(!blue(at.x + dx, at.y + dy), "land {dx}, {dy} from it");
    }
}
