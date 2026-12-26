//! Mechanical position is independent of signal validity.

use super::*;
use auxiliary::ReceiverMotion;
use sim_core::{
    InstrumentNeedles, SimInstant, TICKS_PER_SECOND, TickSpan, analog::auxiliary::Windows,
};

fn now(ms: u64) -> SimInstant {
    SimInstant::START.advanced(TickSpan::from_ticks(ms * (TICKS_PER_SECOND / 1000)))
}

fn sample(power: bool, bearing: Option<f32>) -> InstrumentNeedles {
    let mut n = InstrumentNeedles::default();
    n.auxiliary = Some(Windows {
        avionics_powered: power,
        ..Default::default()
    });
    n.analog.adf.bearing_rad = bearing.map(f32::to_radians);
    n.analog.receivers = [Receiver {
        course_rad: 0.8,
        right: Some(0.8),
        up: Some(-0.4),
        sense: Sense::To,
        ..Default::default()
    }; 2];
    n.analog.magnetic_rad = power.then_some(1.4);
    n.analog.coordinator_rad_s = Some(0.02);
    n.analog.turn_flag = !power;
    n.analog.bug_rad = Some(0.3);
    n
}

#[test]
fn card_course_and_bug_hold_their_geometry_under_the_heading_flag() {
    let on = sample(true, None).analog;
    let off = Panel {
        held_heading_rad: on.magnetic_rad,
        magnetic_rad: None,
        ..on
    };
    for d in [
        Drive::Heading,
        Drive::Course,
        Drive::Bug,
        Drive::CourseBar,
        Drive::CourseTo,
        Drive::Obs,
    ] {
        assert!(motion(d, &on).is_some());
        assert_eq!(motion(d, &on), motion(d, &off));
    }
    assert!(motion(Drive::HeadingFlag, &off).is_some());
    assert!(motion(Drive::HeadingFlag, &on).is_none());
}

#[test]
fn unpowered_bearing_holds_and_powered_park_and_return_take_time() -> Result<(), &'static str> {
    let mut m = ReceiverMotion::default();
    let mut at = |ms, power, station, expected: f32| -> Result<(), &'static str> {
        let mut n = sample(power, station);
        m.pose(&mut n, now(ms));
        if !power || station.is_none() {
            assert!(n.analog.adf.bearing_rad.is_none());
        }
        let angle = motion(Drive::Bearing, &n.analog)
            .ok_or("missing pointer")?
            .rotation_rad;
        assert!((angle.to_degrees() - expected).abs() < 0.001);
        Ok(())
    };
    at(0, true, Some(350.), 350.)?;
    at(30, false, None, 350.)?;
    at(9000, false, Some(170.), 350.)?;
    at(9100, true, Some(20.), 350.)?;
    at(9200, true, Some(20.), 8.)?;
    at(9200, true, Some(20.), 8.)?;
    at(9300, true, Some(20.), 20.)?;
    at(9400, true, None, 38.)?;
    at(9900, true, None, 90.)?;
    at(10000, true, Some(300.), 72.)?;
    at(0, true, Some(120.), 120.)
}

#[test]
fn bars_and_flags_have_finite_exposure_without_live_invalid_guidance() -> Result<(), &'static str> {
    let mut m = ReceiverMotion::default();
    m.pose(&mut sample(true, None), now(0));
    let mut off = sample(false, None);
    m.pose(&mut off, now(50));
    assert!(
        off.analog
            .receivers
            .iter()
            .all(|radio| radio.right.is_none() && radio.up.is_none())
    );
    let mut gone = sample(false, None);
    m.pose(&mut gone, now(100));
    let mut back = sample(true, None);
    back.analog.receivers = [Receiver {
        right: Some(-0.8),
        up: Some(0.4),
        sense: Sense::From,
        ..Default::default()
    }; 2];
    m.pose(&mut back, now(150));
    for d in [
        Drive::NavFlag,
        Drive::GlideFlag,
        Drive::HeadingFlag,
        Drive::TurnFlag,
        Drive::CourseBar,
        Drive::GlideBugs,
        Drive::Lateral,
        Drive::Glide,
        Drive::To,
        Drive::CourseTo,
    ] {
        let link = Link::new(d, Input::Nav1, 0.034);
        assert_eq!(link.exposure(&off.analog), 0.5);
        assert!(link.pose(&off.analog).is_some());
        let flag = matches!(
            d,
            Drive::NavFlag | Drive::GlideFlag | Drive::HeadingFlag | Drive::TurnFlag
        );
        assert_eq!(link.pose(&gone.analog).is_some(), flag);
        if !matches!(d, Drive::To | Drive::CourseTo) {
            assert_eq!(link.exposure(&back.analog), 0.5);
        }
    }
    let [one, two] = back.analog.travel.ok_or("no deflections")?.nav;
    assert_eq!(one, two);
    assert_eq!(one.from, 0.5);
    assert!((one.right - 0.7).abs() < 1e-6 && (one.up + 0.3).abs() < 1e-6);
    Ok(())
}

#[test]
fn trainer_and_patrol_profiles_keep_every_original_pose_without_the_bank()
-> Result<(), &'static str> {
    let mut m = ReceiverMotion::default();
    m.pose(&mut sample(false, None), now(0));
    for panel in [Panel::default(), sample(true, Some(35.)).analog] {
        let mut n = InstrumentNeedles::default();
        n.analog = panel;
        let before = n;
        m.pose(&mut n, now(50));
        assert_eq!(n, before);
        assert_eq!(m, ReceiverMotion::default());
        for (name, input) in [
            ("pictorial-attitude", Input::None),
            ("turn-coordinator", Input::None),
            ("slaved-hsi", Input::Nav1),
            ("vor-ils", Input::Nav1),
            ("vor-loc", Input::Nav2),
            ("adf", Input::None),
            ("situation-display", Input::Nav1),
            ("situation-display", Input::Nav2),
            ("attitude-display", Input::None),
            ("standby-attitude", Input::None),
        ] {
            for plate in profile(name, input).ok_or("missing shared profile")? {
                let link = plate.bind(input, 0.034);
                assert_eq!(link.exposure(&n.analog), 1.);
                let pose = link.pose(&n.analog);
                let heading = panel.magnetic_rad.unwrap_or_default();
                let [one, two] = panel.receivers;
                let radio = if input == Input::Nav2 { two } else { one };
                match plate.drive {
                    Drive::Heading => assert_eq!(pose.ok_or("card")?.rotation_rad, -heading),
                    Drive::Course => assert_eq!(
                        pose.ok_or("course")?.rotation_rad,
                        radio.course_rad - heading
                    ),
                    Drive::Bug => assert_eq!(
                        pose.map(|p| p.rotation_rad),
                        panel.bug_rad.zip(panel.magnetic_rad).map(|(b, h)| b - h)
                    ),
                    Drive::Bearing => assert_eq!(
                        pose.ok_or("bearing")?.rotation_rad,
                        panel.adf.bearing_rad.unwrap_or(std::f32::consts::FRAC_PI_2)
                    ),
                    Drive::TurnFlag => {
                        assert_eq!(pose.is_some(), panel.coordinator_rad_s.is_none())
                    }
                    Drive::HeadingFlag => assert_eq!(pose.is_some(), panel.magnetic_rad.is_none()),
                    Drive::NavFlag => assert_eq!(pose.is_some(), radio.right.is_none()),
                    _ => assert_eq!(pose, link.pose(&panel)),
                }
            }
        }
    }
    Ok(())
}

#[test]
fn manual_bearing_card_stays_north_up_while_hsi_follows_heading() -> Result<(), &'static str> {
    let mut m = ReceiverMotion::default();
    for (ms, power) in [(0, true), (50, false), (100, true)] {
        let mut n = sample(power, Some(73.));
        if !power {
            n.analog.held_heading_rad = Some(1.4);
        }
        m.pose(&mut n, now(ms));
        for (id, input, expected) in [("adf", Input::None, 0.), ("slaved-hsi", Input::Nav1, -1.4)] {
            let card = profile(id, input)
                .and_then(|plates| plates.iter().find(|p| p.drive == Drive::Heading))
                .ok_or(id)?;
            let pose = card
                .bind(input, 0.034)
                .pose(&n.analog)
                .ok_or("hidden card")?;
            assert_eq!(pose.rotation_rad, expected);
        }
    }
    Ok(())
}
