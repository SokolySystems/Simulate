//! Pictures of the display's pages, for a person to look at a change.
//!
//! `SIM3X_PICTURES` names the folder they go to.

use std::path::PathBuf;
use std::time::Duration;

use sim_glass::{Faces, Knob, KnobRing, TouchPhase, UnitInput, pt};
use sim_glass_view::UnitView;
use sim_render::HeadlessGpu;
use sim3x::DisplayUnit;
use sim3x::unit::{Key, SCREEN_PX};
use sim3x_avionics::demo::Flier;

use super::readback;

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

#[test]
#[ignore = "writes pictures to look at"]
fn write_pictures() {
    let folder = PathBuf::from(std::env::var_os("SIM3X_PICTURES").unwrap());
    let faces = Faces::load().unwrap();
    let mut flier = Flier::touring();
    let mut unit = DisplayUnit::new(faces);
    let mut now = Duration::from_secs(1);
    let gpu = pollster::block_on(HeadlessGpu::new()).unwrap();
    let mut view = pollster::block_on(UnitView::new(&gpu.device, faces, SCREEN_PX)).unwrap();
    for (name, steps) in TOUR {
        for step in *steps {
            for input in inputs(*step) {
                for command in unit.handle(&input, &flier.suite, &flier.world, now) {
                    flier.send(command);
                }
                now += Duration::from_millis(60);
            }
            flier.fly(0.5);
            unit.draw(&flier.suite, &flier.world, now).unwrap();
        }
        flier.fly(1.0);
        now += Duration::from_secs(1);
        let frame = unit.draw(&flier.suite, &flier.world, now).unwrap();
        let (device, queue) = (&gpu.device, &gpu.queue);
        let mut encoder = device.create_command_encoder(&Default::default());
        view.encode(device, queue, &mut encoder, &frame, &[])
            .unwrap();
        queue.submit([encoder.finish()]);
        let rows = readback::rgba(&gpu, view.screen(), SCREEN_PX);
        let [width, height] = SCREEN_PX;
        let path = folder.join(format!("{name}.png"));
        image::save_buffer(&path, &rows, width, height, image::ColorType::Rgba8).unwrap();
    }
}
