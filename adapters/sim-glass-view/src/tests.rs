use sim_glass::{
    Canvas, CanvasBuffers, ConformalView, FaceId, Faces, LayerId, MapContent, MapView, Rect,
    SceneSlot, Sheet, Text, Theme, UnitFrame, pt,
};
use sim_render::HeadlessGpu;

use super::*;

fn slot(size: [u32; 2], paint: impl FnOnce(&mut Canvas<'_>)) -> SceneSlot {
    let faces = Faces::load().expect("the faces read");
    let scene = CanvasBuffers::new(faces)
        .scene(paint)
        .expect("the scene fits");
    let [w, h] = size.map(|side| side as f32);
    SceneSlot {
        rect: Rect::new(0.0, 0.0, w, h),
        scene,
    }
}

fn draw(size: [u32; 2], paint: impl FnOnce(&mut Canvas<'_>)) -> Vec<u8> {
    let sheet = Sheet {
        maps: Vec::new(),
        scenes: vec![slot(size, paint)],
    };
    show(size, [sheet, Sheet::default()])
}

/// The picture of `sheets`, in which every map is plain blue.
fn show(size: [u32; 2], sheets: [Sheet; 2]) -> Vec<u8> {
    let frame = UnitFrame {
        size,
        brightness: 1.0,
        sheets,
    };
    pollster::block_on(async {
        let gpu = HeadlessGpu::new().await.expect("a GPU");
        let faces = Faces::load().expect("the faces read");
        let mut view = UnitView::new(&gpu.device, faces, size)
            .await
            .expect("a view");
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let blue = blue(&gpu.device, &mut encoder);
        let pictures: Vec<MapPicture<'_>> = frame
            .maps()
            .map(|map| MapPicture {
                id: &map.id,
                view: &blue,
            })
            .collect();
        view.encode(&gpu.device, &gpu.queue, &mut encoder, &frame, &pictures)
            .expect("the frame draws");
        let copy = Readback::record(&gpu.device, &mut encoder, view.texture());
        gpu.queue.submit([encoder.finish()]);
        copy.wait_blocking(&gpu.device)
            .expect("the picture reads back")
    })
}

fn blue(device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("a map"),
        size: wgpu::Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLUE),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    view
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

#[test]
fn a_map_of_the_second_sheet_covers_the_scenes_of_the_first() {
    let size = [64, 64];
    let over = MapView {
        id: "inset".to_owned(),
        rect: Rect::new(32.0, 0.0, 32.0, 64.0),
        content: MapContent::Conformal(ConformalView {
            lat_deg: 0.0,
            lon_deg: 0.0,
            height_msl_m: 0.0,
            heading_true_deg: 0.0,
            pitch_deg: 0.0,
            bank_deg: 0.0,
            pixels_per_degree: 1.0,
            boresight: [16.0, 32.0],
        }),
    };
    let first = Sheet {
        maps: Vec::new(),
        scenes: vec![slot(size, |c| {
            c.fill(Rect::new(0.0, 0.0, 64.0, 64.0), Theme::RED);
        })],
    };
    let second = Sheet {
        maps: vec![over],
        scenes: vec![slot(size, |c| {
            c.fill(Rect::new(40.0, 24.0, 16.0, 16.0), Theme::WHITE);
        })],
    };
    let rows = show(size, [first, second]);
    let [scene, map, above] = [(8, 32), (36, 8), (48, 32)].map(|(x, y)| pixel(&rows, 64, x, y));
    assert!(scene[0] > 200 && scene[2] < 60, "{scene:?}");
    assert!(map[2] > 200 && map[0] < 60, "{map:?}");
    assert!(above[0] > 200 && above[1] > 200, "{above:?}");
}
