//! Pictures of the display, for a person to compare with the pilot's guide.
//!
//! `SIM3X_FRAMES` names the folder with the frames `sim3x`'s own `write_frames` left there;
//! each gets its picture beside it.

use std::path::{Path, PathBuf};

use sim_glass::{Faces, MapContent, UnitFrame};
use sim_glass_view::{MapPicture, UnitView};
use sim_render::HeadlessGpu;
use sim3x::face::{FACE_PX, Face};
use sim3x_avionics::suite::afcs::Afcs;

use crate::screenshot::pixels_blocking;

type Picture<'a> = (&'a HeadlessGpu, &'a mut UnitView);

fn picture(
    (gpu, view): Picture<'_>,
    frame: &UnitFrame,
    maps: &[MapPicture<'_>],
    size: [u32; 2],
    to: &Path,
) {
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut encoder = device.create_command_encoder(&Default::default());
    view.encode(device, queue, &mut encoder, frame, maps)
        .unwrap();
    queue.submit([encoder.finish()]);
    let rows = pixels_blocking((device, queue), view.screen(), size).unwrap();
    let [width, height] = size;
    image::save_buffer(to, &rows, width, height, image::ColorType::Rgba8).unwrap();
}

/// A picture of nothing but white.
fn white(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("white ground"),
        size: wgpu::Extent3d::default(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(4),
        rows_per_image: None,
    };
    queue.write_texture(texture.as_image_copy(), &[255; 4], layout, texture.size());
    texture.create_view(&Default::default())
}

/// The maps of `frame` that are drawn on a white ground, with no tiles to draw on it.
fn white_maps<'a>(frame: &'a UnitFrame, view: &'a wgpu::TextureView) -> Vec<MapPicture<'a>> {
    let maps = frame.sheets.iter().flat_map(|sheet| &sheet.maps);
    let white = maps.filter(|map| match &map.content {
        MapContent::TopDown(map) => map.detail.white,
        _ => false,
    });
    white.map(|map| MapPicture { id: &map.id, view }).collect()
}

#[test]
#[ignore = "writes pictures to look at"]
fn write_pictures() {
    let folder = PathBuf::from(std::env::var_os("SIM3X_FRAMES").unwrap());
    let gpu = pollster::block_on(HeadlessGpu::new()).unwrap();
    let device = &gpu.device;
    let size = sim3x::unit::SCREEN_PX;
    let faces = Faces::load().unwrap();
    let mut view = pollster::block_on(UnitView::new(device, faces, size)).unwrap();
    let ground = white(device, &gpu.queue);
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "frame") {
            continue;
        }
        let frame: UnitFrame = postcard::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
        let maps = white_maps(&frame, &ground);
        let to = path.with_extension("png");
        picture((&gpu, &mut view), &frame, &maps, size, &to);
    }
}

#[test]
#[ignore = "writes a picture to look at"]
fn write_the_face() {
    let folder = PathBuf::from(std::env::var_os("SIM3X_FRAMES").unwrap());
    let gpu = pollster::block_on(HeadlessGpu::new()).unwrap();
    let faces = Faces::load().unwrap();
    let mut view = pollster::block_on(UnitView::new(&gpu.device, faces, FACE_PX)).unwrap();
    let mut afcs = Afcs::default();
    afcs.director = true;
    afcs.engaged = true;
    let scene = Face::new(faces).draw(&afcs).unwrap().unwrap();
    let mut frame = UnitFrame {
        size: FACE_PX,
        brightness: 1.0,
        ..UnitFrame::default()
    };
    frame.sheets[0].scenes.push(scene);
    let to = folder.join("00-face.png");
    picture((&gpu, &mut view), &frame, &[], FACE_PX, &to);
}
