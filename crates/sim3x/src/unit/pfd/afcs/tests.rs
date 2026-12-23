//! Whatever the autopilot does, its words stay within their parts of the box.

use sim_glass::{CanvasBuffers, Faces};

use super::*;

const LATERAL: [Lateral; 10] = [
    Lateral::Roll,
    Lateral::Heading,
    Lateral::Track,
    Lateral::Gps,
    Lateral::Vor,
    Lateral::Localizer,
    Lateral::BackCourse,
    Lateral::Level,
    Lateral::Takeoff,
    Lateral::GoAround,
];
const VERTICAL: [Vertical; 12] = [
    Vertical::Pitch,
    Vertical::SelectedCapture,
    Vertical::ProfileCapture,
    Vertical::Altitude,
    Vertical::VerticalSpeed,
    Vertical::Airspeed,
    Vertical::Profile,
    Vertical::Glidepath,
    Vertical::Glideslope,
    Vertical::Level,
    Vertical::Takeoff,
    Vertical::GoAround,
];

/// The width of what `draw` letters, from where it begins at 0.
fn width(buffers: &mut CanvasBuffers, draw: impl FnOnce(&mut Ui<'_, '_, Act>) -> f32) -> f32 {
    let mut end = 0.0;
    let mut hits = Vec::new();
    buffers
        .scene(|canvas| end = draw(&mut Ui::new(canvas, &mut hits, None)))
        .unwrap();
    end
}

/// The director in `lateral` and `vertical` with its longest references, just after a loss.
fn director(lateral: Lateral, vertical: Vertical) -> Afcs {
    let mut afcs = Afcs::default();
    afcs.director = true;
    afcs.lateral = lateral;
    afcs.vertical = vertical;
    afcs.reference.altitude_ft = 48_880.0;
    afcs.reference.vs_fpm = -2_000.0;
    afcs.reference.ias_kt = 188.0;
    afcs.flashing.reference_s = 5.0;
    afcs
}

#[test]
fn the_lateral_words_fit() {
    let mut buffers = CanvasBuffers::new(Faces::load().unwrap());
    let courses = LATERAL.into_iter().filter(|mode| mode.navigates());
    for armed in courses.map(Some).chain([None]) {
        for lost in LATERAL {
            // A mode that was lost leaves the wings level.
            let mut afcs = director(Lateral::Roll, Vertical::Pitch);
            afcs.lateral_armed = armed;
            afcs.flashing.lost_lateral = Some((lost, 5.0));
            let half = width(&mut buffers, |ui| lateral(ui, &afcs, pt(0.0, 0.0), 0.0));
            assert!(half <= PARTS[1] / 2.0 - 3.0, "{armed:?} {lost:?} is {half}");
        }
    }
}

#[test]
fn the_vertical_words_fit() {
    let mut buffers = CanvasBuffers::new(Faces::load().unwrap());
    let altitudes = [Vertical::SelectedCapture, Vertical::ProfileCapture];
    let paths = [Vertical::Profile, Vertical::Glidepath, Vertical::Glideslope];
    for mode in VERTICAL {
        let lost = if mode == Vertical::Pitch {
            &VERTICAL[..]
        } else {
            &[]
        };
        for lost in lost.iter().copied().map(Some).chain([None]) {
            for (altitude, path) in altitudes.into_iter().flat_map(|a| paths.map(|p| (a, p))) {
                let mut afcs = director(Lateral::Roll, mode);
                // Any mode but a path is lost with the air data, and the altitude with it.
                let altitude = lost
                    .is_none_or(|mode| paths.contains(&mode))
                    .then_some(altitude);
                afcs.altitude_armed = altitude;
                afcs.path_armed = Some(path);
                afcs.flashing.lost_vertical = lost.map(|mode| (mode, 5.0));
                let end = width(&mut buffers, |ui| vertical(ui, &afcs, pt(0.0, 0.0), 0.0));
                let room = PARTS[2] - GAP - 3.0;
                assert!(
                    end <= room,
                    "{lost:?} {mode:?} {altitude:?} {path:?} is {end}"
                );
            }
        }
    }
}
