//! Pictures of the display's pages, for a manual or for a look at a change.

use std::path::Path;
use std::time::Duration;

use sim_glass::{Faces, Knob, KnobRing, TouchPhase, UnitInput, pt};
use sim_glass_view::{Readback, UnitView};
use sim_render::HeadlessGpu;
use sim3x::DisplayUnit;
use sim3x::demo::Flier;
use sim3x::unit::{Key, SCREEN_PX};

use crate::DisplayError;

/// One thing done on the way to a picture.
#[derive(Clone, Copy)]
enum Do {
    /// Touches a place.
    Tap(f32, f32),
    /// Turns the page knob's outer ring.
    Page(i32),
    /// Presses a key.
    Key(Key),
    /// Holds a key.
    Hold(Key),
}

/// The pictures in order: each goes on from the one before.
const TOUR: &[(&str, &[Do])] = &[
    ("startup", &[]),
    ("map", &[Do::Key(Key::Back)]),
    ("charts", &[Do::Page(1)]),
    ("waypoint", &[Do::Page(1)]),
    ("plan", &[Do::Page(1)]),
    ("weather", &[Do::Page(1)]),
    ("terrain", &[Do::Page(1)]),
    ("traffic", &[Do::Page(1)]),
    ("info", &[Do::Page(1)]),
    ("engine", &[Do::Page(1)]),
    ("nearest", &[Do::Key(Key::Nearest)]),
    (
        "flight-controls",
        &[
            Do::Key(Key::Menu),
            Do::Key(Key::Menu),
            Do::Tap(970.0, 260.0),
        ],
    ),
    ("autopilot", &[Do::Tap(850.0, 300.0)]),
    ("tuner", &[Do::Key(Key::Back), Do::Tap(178.0, 30.0)]),
    ("transponder", &[Do::Key(Key::Back), Do::Tap(300.0, 30.0)]),
    ("audio", &[Do::Key(Key::Back), Do::Tap(930.0, 30.0)]),
    ("main-menu", &[Do::Key(Key::Menu), Do::Key(Key::Menu)]),
    ("direct-to", &[Do::Key(Key::DirectTo)]),
    ("full", &[Do::Key(Key::Back), Do::Hold(Key::Back)]),
    ("pfd-options", &[Do::Key(Key::Menu)]),
];

fn inputs(step: Do) -> Vec<UnitInput<Key>> {
    match step {
        Do::Tap(x, y) => [TouchPhase::Down, TouchPhase::Up]
            .map(|phase| UnitInput::Touch {
                finger: 0,
                phase,
                at: pt(x, y),
            })
            .to_vec(),
        Do::Page(detents) => vec![UnitInput::Turn {
            knob: Knob::Right,
            ring: KnobRing::Outer,
            detents,
        }],
        Do::Key(key) => vec![UnitInput::Key(key)],
        Do::Hold(key) => vec![UnitInput::HoldKey(key)],
    }
}

/// Flies the demonstration and writes a picture of each page of the tour into `folder`.
///
/// # Errors
///
/// When there is no graphics processor, or a frame cannot be drawn or written.
pub fn write_pictures(folder: &Path) -> Result<(), DisplayError> {
    let faces = Faces::load()?;
    let mut flier = Flier::touring();
    let mut unit = DisplayUnit::new(faces.clone());
    let mut now = Duration::from_secs(1);
    let gpu = pollster::block_on(HeadlessGpu::new())?;
    let mut view = pollster::block_on(UnitView::new(&gpu.device, faces, SCREEN_PX))?;
    for (name, steps) in TOUR {
        for step in *steps {
            for input in inputs(*step) {
                for command in unit.handle(&input, &flier.suite, &flier.world, now) {
                    flier.send(command);
                }
                now += Duration::from_millis(60);
            }
            flier.fly(0.5);
            unit.draw(&flier.suite, &flier.world, now)?;
        }
        flier.fly(1.0);
        now += Duration::from_secs(1);
        let frame = unit.draw(&flier.suite, &flier.world, now)?;
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        view.encode(&gpu.device, &gpu.queue, &mut encoder, &frame, &[])?;
        let copy = Readback::record(&gpu.device, &mut encoder, view.texture());
        gpu.queue.submit([encoder.finish()]);
        let rows = copy.wait_blocking(&gpu.device)?;
        let path = folder.join(format!("{name}.png"));
        let [width, height] = SCREEN_PX;
        image::save_buffer(&path, &rows, width, height, image::ColorType::Rgba8)
            .map_err(|source| DisplayError::Picture { path, source })?;
        let bytes: usize = frame
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.scenes)
            .map(|slot| slot.scene.len())
            .sum();
        tracing::info!(name, bytes, "wrote a picture");
    }
    Ok(())
}
