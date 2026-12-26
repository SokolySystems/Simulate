//! Round instrument mounting, failed input and direction conventions.

use super::*;
use sim_core::analog::{
    DirectionFinder, Distance, MarkerLamps, Panel, Receiver, Sense, TransponderHead,
    TransponderMode, Tuning,
};

fn motion(drive: Drive, panel: &Panel) -> Option<Pose> {
    Link::new(drive, Input::Nav1, 0.034).pose(panel)
}

#[test]
fn catalogue_bakes_each_painted_layer() -> Result<(), Box<dyn std::error::Error>> {
    let entry = catalogue().ok_or("plate index")?;
    let faces = [crate::Face::Reference, crate::Face::Reference];
    let alphabet = crate::bake_radio_alphabet(SIDE, &FaceTable::new(&faces), Default::default())?;
    assert_eq!(alphabet.rgba.len(), (SIDE * SIDE * 4) as usize);
    for (id, plates) in &entry.profiles {
        for plate in plates {
            if plate.surface == Surface::Relief {
                continue;
            }
            let pixels = plate
                .bake(&FaceTable::new(&faces))
                .map_err(|error| format!("{id} {:?}: {error}", plate.surface))?;
            assert_eq!(pixels.rgba.len(), (SIDE * SIDE * 4) as usize);
        }
    }
    assert!(profile("vor-ils", Input::None).is_none());
    assert!(profile("turn-coordinator", Input::Nav1).is_none());
    assert!(profile("vor-ils", Input::Nav2).is_some());
    for input in [Input::Adf, Input::Dme, Input::Transponder] {
        assert!(profile("vor-ils", input).is_none());
        assert!(profile("adf", input).is_none());
    }
    Ok(())
}

#[test]
fn direct_and_course_relative_bars_follow_their_own_frames() -> Result<(), &'static str> {
    let obs = 135_f32.to_radians();
    let radio = Receiver {
        course_rad: obs,
        right: Some(0.5),
        up: Some(0.5),
        sense: Sense::To,
        ..Receiver::default()
    };
    let panel = Panel {
        receivers: [radio, Receiver::default()],
        magnetic_rad: Some(45_f32.to_radians()),
        ..Panel::default()
    };
    let course = motion(Drive::CourseBar, &panel).ok_or("HSI bar")?;
    let cross = motion(Drive::Lateral, &panel).ok_or("CDI")?;
    assert!((course.rotation_rad.to_degrees() - 90.).abs() < 1e-4);
    assert!((course.right_m - 0.14 * 0.034).abs() < 1e-6);
    assert_eq!(cross.rotation_rad, 0.);
    assert!(cross.right_m > 0.);
    assert!(motion(Drive::Glide, &panel).is_some_and(|p| p.down_m < 0.));
    assert!(motion(Drive::GlideBugs, &panel).is_some_and(|p| p.down_m < 0.));
    assert!(motion(Drive::To, &panel).is_some());
    assert!(motion(Drive::From, &panel).is_none());
    assert!(motion(Drive::GlideFlag, &panel).is_none());
    assert!(
        Link::new(Drive::GlideFlag, Input::Nav2, 0.034)
            .pose(&panel)
            .is_some()
    );
    Ok(())
}

#[test]
fn flags_are_independent_and_invalid_bars_withdraw() {
    let mut panel = Panel::default();
    for flag in [
        Drive::NavFlag,
        Drive::GlideFlag,
        Drive::AttitudeFlag,
        Drive::TurnFlag,
        Drive::HeadingFlag,
    ] {
        assert!(motion(flag, &panel).is_some());
    }
    for pointer in [
        Drive::Lateral,
        Drive::CourseBar,
        Drive::Glide,
        Drive::GlideBugs,
        Drive::To,
        Drive::From,
        Drive::Ball,
    ] {
        assert!(motion(pointer, &panel).is_none());
    }
    panel.receivers = [
        Receiver {
            right: Some(0.),
            sense: Sense::Localizer,
            ..Receiver::default()
        },
        Receiver::default(),
    ];
    assert!(motion(Drive::NavFlag, &panel).is_none());
    assert!(motion(Drive::GlideFlag, &panel).is_some());
    assert!(motion(Drive::CourseTo, &panel).is_some());
    assert!(motion(Drive::To, &panel).is_some());
    assert!(motion(Drive::From, &panel).is_none());
    let [first, _] = &mut panel.receivers;
    first.sense = Sense::Off;
    assert!(motion(Drive::To, &panel).is_none());
    assert!(motion(Drive::CourseTo, &panel).is_none());
    assert!(motion(Drive::NavFlag, &panel).is_none());
}

#[test]
fn horizon_tube_and_two_minute_turn_are_independent() {
    let panel = Panel {
        attitude_rad: Some([20_f32.to_radians(), 10_f32.to_radians()]),
        lateral_m_s2: Some(1.),
        coordinator_rad_s: Some(3_f32.to_radians()),
        ..Panel::default()
    };
    assert!(
        motion(Drive::Turn, &panel)
            .is_some_and(|p| (p.rotation_rad.to_degrees() - 20.).abs() < 1e-4)
    );
    assert!(motion(Drive::Ball, &panel).is_some_and(|p| p.right_m < 0. && p.down_m < 0.));
    assert!(motion(Drive::Horizon, &panel).is_some_and(|p| p.rotation_rad < 0. && p.down_m > 0.));
}

#[test]
fn each_window_shows_its_own_radio() {
    let mut panel = Panel {
        receivers: [
            Receiver {
                selected: true,
                tuning: Tuning::Vhf(108_700),
                ident: *b"ILSQ",
                course_rad: 219_f32.to_radians(),
                ..Receiver::default()
            },
            Receiver {
                tuning: Tuning::Vhf(111_450),
                ..Receiver::default()
            },
        ],
        adf: DirectionFinder {
            khz: 344,
            ident: *b"JA\0\0",
            ..DirectionFinder::default()
        },
        dme: Some(Distance {
            slant_m: 12.0 * 1_852.0,
            closing_m_s: -61.733_334,
        }),
        ..Panel::default()
    };
    assert_eq!(Input::Nav1.readout(&panel), *b">108.70 ILSQ 219");
    assert_eq!(Input::Nav2.readout(&panel), *b" 111.45 ---- 000");
    assert_eq!(Input::Adf.readout(&panel), *b"  344   JA   ADF");
    assert_eq!(Input::Dme.readout(&panel), *b"12.0NM 120KT  6M");
    assert_eq!(Input::Transponder.readout(&panel), [b' '; 16]);
    panel.dme = None;
    assert_eq!(Input::Dme.readout(&panel), *b"--.-NM ---KT --M");
    panel.transponder = TransponderHead {
        mode: TransponderMode::Altitude,
        selected: true,
        code: [1, 2, 0, 0],
        flight_level: Some(35),
        replying: true,
        identifying: false,
    };
    assert_eq!(Input::Transponder.readout(&panel), *b">ALT 035 R  1200");
    assert_eq!(Input::None.readout(&panel), [b' '; 16]);
}

#[test]
fn the_adf_pointer_parks_and_the_lamps_go_dark() -> Result<(), &'static str> {
    let mut panel = Panel::default();
    let pointer = |panel: &Panel| motion(Drive::Bearing, panel).map(|p| p.rotation_rad);
    let lamps = [Drive::OuterMarker, Drive::MiddleMarker, Drive::InnerMarker];
    assert_eq!(pointer(&panel).ok_or("parked")?.to_degrees(), 90.);
    assert!(lamps.iter().all(|lamp| motion(*lamp, &panel).is_none()));
    panel.adf.bearing_rad = Some(5.);
    panel.markers = MarkerLamps {
        middle: true,
        ..MarkerLamps::default()
    };
    assert_eq!(pointer(&panel).ok_or("bearing")?, 5.);
    let lit = lamps.map(|lamp| motion(lamp, &panel).is_some());
    assert_eq!(lit, [false, true, false]);
    Ok(())
}

#[test]
fn a_bearing_pointer_follows_the_short_way_round() -> Result<(), &'static str> {
    let at = |deg: f32| Some(deg.to_radians());
    let turned = |now, prev, dt| bearing_pointer(at(now), prev, dt).map(f32::to_degrees);
    let through_north = turned(10., at(350.), 0.5).ok_or("pointer")?;
    assert!((through_north - 2.64).abs() < 0.01, "{through_north}");
    assert!((turned(10., None, 0.5).ok_or("found")? - 10.).abs() < 1e-4);
    assert!((turned(10., at(200.), 0.).ok_or("jump")? - 10.).abs() < 1e-4);
    assert_eq!(bearing_pointer(None, at(10.), 0.5), None);
    Ok(())
}

#[test]
fn coasting_turn_and_invalid_heading_show_only_their_own_shutters() -> Result<(), &'static str> {
    let mut panel = Panel {
        coordinator_rad_s: Some(0.03),
        magnetic_rad: Some(0.4),
        ..Panel::default()
    };
    let [nav, _] = &mut panel.receivers;
    nav.right = Some(0.);
    nav.up = Some(0.2);
    assert!(motion(Drive::TurnFlag, &panel).is_none());
    assert!(motion(Drive::HeadingFlag, &panel).is_none());
    panel.turn_flag = true;
    assert!(motion(Drive::TurnFlag, &panel).is_some());
    assert!(motion(Drive::Turn, &panel).is_some_and(|p| p.rotation_rad > 0.));
    assert!(motion(Drive::HeadingFlag, &panel).is_none());
    panel.magnetic_rad = None;
    assert!(motion(Drive::HeadingFlag, &panel).is_some());
    assert!(motion(Drive::NavFlag, &panel).is_none());
    assert!(motion(Drive::GlideBugs, &panel).is_some());
    let [nav, _] = &mut panel.receivers;
    nav.up = None;
    assert!(motion(Drive::GlideBugs, &panel).is_none());
    assert!(motion(Drive::NavFlag, &panel).is_none());
    for (case, input, drive) in [
        ("turn-coordinator", Input::None, Drive::TurnFlag),
        ("slaved-hsi", Input::Nav1, Drive::HeadingFlag),
    ] {
        let plates = profile(case, input).ok_or(case)?;
        let shutter = plates.iter().find(|p| p.drive == drive).ok_or(case)?;
        let original = shutter.scene();
        assert_ne!(original, shutter.conventional_relief().ok_or(case)?);
        assert_eq!(original, shutter.scene());
    }
    Ok(())
}

mod power;
