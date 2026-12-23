//! Pictures of the display, for a person to compare with the pilot's guide.
//!
//! `SIM3X_FRAMES` names the folder with the frames `sim3x`'s own `write_frames` left there;
//! each gets its picture beside it.

use std::path::PathBuf;

use sim_glass::{Faces, UnitFrame};
use sim_glass_view::UnitView;
use sim_render::HeadlessGpu;

use super::readback;

#[test]
#[ignore = "writes pictures to look at"]
fn write_pictures() {
    let folder = PathBuf::from(std::env::var_os("SIM3X_FRAMES").unwrap());
    let gpu = pollster::block_on(HeadlessGpu::new()).unwrap();
    let (device, queue) = (&gpu.device, &gpu.queue);
    let size = sim3x::unit::SCREEN_PX;
    let faces = Faces::load().unwrap();
    let mut view = pollster::block_on(UnitView::new(device, faces, size)).unwrap();
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "frame") {
            continue;
        }
        let frame: UnitFrame = postcard::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
        let mut encoder = device.create_command_encoder(&Default::default());
        view.encode(device, queue, &mut encoder, &frame, &[])
            .unwrap();
        queue.submit([encoder.finish()]);
        let rows = readback::rgba(&gpu, view.screen(), size);
        let [width, height] = size;
        let picture = path.with_extension("png");
        image::save_buffer(&picture, &rows, width, height, image::ColorType::Rgba8).unwrap();
    }
}
