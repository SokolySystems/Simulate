//! What is ordered for what the avionics do.

use std::vec::Vec;

use sim3x_avionics::Command;
use sim3x_avionics::command::{AudioSwitch, RadioCommand, Select};
use sim3x_avionics::demo::Flier;
use sim3x_avionics::suite::afcs::{AfcsKey, Disconnect};
use sim3x_avionics::suite::alerts::{Alerts, Sound};

use crate::{Held, Levels, Listener, Marker, Order, Stalling};

const FRAME_S: f64 = 0.05;

/// The orders for `flier` as it is now, all of them taken.
fn orders(listener: &mut Listener, flier: &Flier) -> Vec<Order> {
    let mut orders = Vec::new();
    listener.hear(1, &flier.suite, 1.0, |order| {
        orders.push(order);
        true
    });
    orders
}

fn played(orders: &[Order]) -> Vec<Sound> {
    let played = orders.iter().filter_map(|order| match order {
        Order::Play(sound) => Some(*sound),
        _ => None,
    });
    played.collect()
}

fn held(orders: &[Order]) -> Option<Held> {
    orders.iter().rev().find_map(|order| match order {
        Order::Hold(held) => Some(*held),
        _ => None,
    })
}

/// A listener that has followed `flier` until now.
fn following(flier: &Flier) -> Listener {
    let mut listener = Listener::default();
    orders(&mut listener, flier);
    listener
}

#[test]
fn a_flight_to_an_altitude_is_heard_once_whatever_the_frames() {
    for frames in [1, 7, 60] {
        let mut flier = Flier::at(270.0, 20.0, 90.0);
        let mut listener = following(&flier);
        flier.send(Command::Select(Select::Altitude(
            flier.altitude_ft + 1_500.0,
        )));
        flier.hands = Some([0.0, 8.0]);
        flier.thrust = 3.0;
        let mut sounds = Vec::new();
        for _ in 0..(200.0 / FRAME_S) as u32 / frames {
            flier.fly(FRAME_S * f64::from(frames));
            sounds.extend(played(&orders(&mut listener, &flier)));
        }
        let queued: Vec<Sound> = flier.suite.alerts.sounds.iter().map(|(_, s)| *s).collect();
        assert_eq!(sounds, queued, "{frames} steps a frame");
        assert!(sounds.contains(&Sound::Altitude));
    }
}

#[test]
fn what_was_queued_before_it_listened_is_not_heard() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.suite.alerts.play(Sound::Traffic);
    let mut listener = Listener::default();
    assert_eq!(played(&orders(&mut listener, &flier)), []);
    flier.suite.alerts.play(Sound::Minimums);
    assert_eq!(played(&orders(&mut listener, &flier)), [Sound::Minimums]);
}

#[test]
fn what_cannot_be_taken_now_is_ordered_the_next_time() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut listener = following(&flier);
    let queued = [Sound::Traffic, Sound::Minimums, Sound::FiveHundred];
    for sound in queued {
        flier.suite.alerts.play(sound);
    }
    let mut taken = Vec::new();
    for _ in 0..3 {
        let mut room = 1;
        listener.hear(1, &flier.suite, 1.0, |order| match order {
            Order::Play(sound) if room > 0 => {
                room -= 1;
                taken.push(sound);
                true
            }
            _ => false,
        });
    }
    assert_eq!(taken, queued);
    assert_eq!(played(&orders(&mut listener, &flier)), []);
}

#[test]
fn serial_numbers_may_begin_again_from_zero() {
    let flier = Flier::at(270.0, 20.0, 90.0);
    let mut suite = flier.suite.clone();
    // The number of the last sound is private to the alerts, and the last of their fields:
    // written down and read again with another number, it is as after a very long flight.
    let mut written = postcard::to_stdvec(&Alerts::default()).unwrap();
    assert_eq!(written.pop(), Some(0));
    written.extend(postcard::to_stdvec(&(u32::MAX - 1)).unwrap());
    suite.alerts = postcard::from_bytes(&written).unwrap();
    assert_eq!(suite.alerts.last_serial(), u32::MAX - 1);
    let mut listener = Listener::default();
    listener.hear(1, &suite, 1.0, |_| true);
    let mut sounds = Vec::new();
    for sound in [Sound::Traffic, Sound::Minimums, Sound::FiveHundred] {
        suite.alerts.play(sound);
        listener.hear(1, &suite, 1.0, |order| {
            sounds.extend(played(&[order]));
            true
        });
    }
    assert_eq!(
        sounds,
        [Sound::Traffic, Sound::Minimums, Sound::FiveHundred]
    );
    assert_eq!(suite.alerts.last_serial(), 1);
}

#[test]
fn avionics_taken_back_in_time_are_heard_from_there_on() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let checkpoint = flier.suite.clone();
    let mut listener = following(&flier);
    for _ in 0..5 {
        flier.fly(FRAME_S);
        flier.suite.alerts.play(Sound::Traffic);
    }
    assert_eq!(played(&orders(&mut listener, &flier)).len(), 5);
    flier.suite = checkpoint;
    flier.uptime_s = flier.suite.sensed.uptime_s;
    assert_eq!(played(&orders(&mut listener, &flier)), []);
    flier.fly(FRAME_S);
    flier.suite.alerts.play(Sound::Minimums);
    assert_eq!(played(&orders(&mut listener, &flier)), [Sound::Minimums]);
}

#[test]
fn the_past_of_other_avionics_is_not_heard() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut listener = following(&flier);
    flier.fly(1.0);
    flier.suite.alerts.play(Sound::Traffic);
    let mut sounds = Vec::new();
    listener.hear(2, &flier.suite, 1.0, |order| {
        sounds.extend(played(&[order]));
        true
    });
    assert_eq!(sounds, []);
}

#[test]
fn what_was_missed_for_long_is_not_told_late() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut listener = following(&flier);
    flier.suite.alerts.play(Sound::Minimums);
    flier.fly(30.0);
    assert_eq!(played(&orders(&mut listener, &flier)), []);
    flier.suite.alerts.play(Sound::Traffic);
    assert_eq!(played(&orders(&mut listener, &flier)), [Sound::Traffic]);
}

#[test]
fn an_autopilot_that_drops_out_is_held_until_it_is_acknowledged() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.send(Command::Afcs(AfcsKey::Autopilot));
    flier.fly(20.0);
    assert!(flier.suite.afcs.engaged);
    let mut listener = following(&flier);
    flier.fault = |sensed| sensed.attitude = None;
    flier.fly(FRAME_S);
    assert_eq!(flier.suite.afcs.disconnect, Some(Disconnect::Automatic));
    let first = orders(&mut listener, &flier);
    assert!(!played(&first).contains(&Sound::Disconnect));
    assert!(held(&first).unwrap().disconnect);
    for _ in 0..60 {
        flier.fly(1.0);
        orders(&mut listener, &flier);
    }
    flier.fly(FRAME_S);
    assert!(held(&orders(&mut listener, &flier)).unwrap().disconnect);
    flier.send(Command::Afcs(AfcsKey::Disconnect));
    flier.fly(FRAME_S);
    assert!(!held(&orders(&mut listener, &flier)).unwrap().disconnect);
}

#[test]
fn an_autopilot_let_go_by_hand_is_told_once_and_silenced_by_the_next_press() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.send(Command::Afcs(AfcsKey::Autopilot));
    flier.fly(20.0);
    let mut listener = following(&flier);
    flier.send(Command::Afcs(AfcsKey::Disconnect));
    flier.fly(FRAME_S);
    let first = orders(&mut listener, &flier);
    assert_eq!(played(&first), [Sound::Disconnect]);
    assert!(!held(&first).unwrap().disconnect);
    flier.send(Command::Afcs(AfcsKey::Disconnect));
    flier.fly(FRAME_S);
    let next = orders(&mut listener, &flier);
    assert!(next.contains(&Order::Silence(Sound::Disconnect)));
}

#[test]
fn a_marker_beacon_is_heard_when_it_is_listened_to() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| sensed.marker = Some(1);
    flier.fly(FRAME_S);
    let mut listener = Listener::default();
    let marker =
        |listener: &mut Listener, flier: &Flier| held(&orders(listener, flier)).unwrap().marker;
    assert_eq!(marker(&mut listener, &flier), None);
    flier.send(Command::Radio(RadioCommand::Audio(AudioSwitch::Marker)));
    flier.fly(FRAME_S);
    assert_eq!(marker(&mut listener, &flier), Some(Marker::Middle));
}

#[test]
fn the_angle_of_attack_is_told_from_the_caution_to_the_stall_warning_and_in_the_air_only() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut listener = Listener::default();
    let mut stalling = |flier: &mut Flier, fault| {
        flier.fault = fault;
        flier.fly(FRAME_S);
        held(&orders(&mut listener, flier)).unwrap().stalling
    };
    assert_eq!(stalling(&mut flier, |_| {}), None);
    let below = stalling(&mut flier, |sensed| angle(sensed, 0.71));
    assert_eq!(below, None);
    let caution = stalling(&mut flier, |sensed| angle(sensed, 0.725));
    assert!(matches!(caution, Some(Stalling::Near(part)) if part < 0.1));
    let nearer = stalling(&mut flier, |sensed| angle(sensed, 0.845));
    assert!(matches!(nearer, Some(Stalling::Near(part)) if part > 0.8));
    // The warning comes well before the wing stalls.
    let warning = stalling(&mut flier, |sensed| angle(sensed, 0.85));
    assert_eq!(warning, Some(Stalling::Now));
    let parked = stalling(&mut flier, |sensed| {
        angle(sensed, 1.05);
        sensed.on_ground = true;
    });
    assert_eq!(parked, None);
}

fn angle(sensed: &mut sim3x_avionics::sensed::Sensed, part: f64) {
    if let Some(air) = &mut sensed.air {
        air.aoa = Some(part);
    }
}

#[test]
fn avionics_that_stand_still_hold_no_tone() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fly(FRAME_S);
    let mut listener = following(&flier);
    assert_eq!(held(&orders(&mut listener, &flier)), None);
    flier.fly(FRAME_S);
    assert!(held(&orders(&mut listener, &flier)).is_some());
}

#[test]
fn volumes_are_ordered_when_they_change() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut listener = Listener::default();
    let levels = |orders: &[Order]| {
        orders.iter().find_map(|order| match order {
            Order::Level(levels) => Some(*levels),
            _ => None,
        })
    };
    let first = levels(&orders(&mut listener, &flier));
    let messages = flier.suite.settings.sound.messages;
    assert_eq!(
        first,
        Some(Levels {
            alerts: 1.0,
            messages
        })
    );
    assert_eq!(levels(&orders(&mut listener, &flier)), None);
    flier.suite.settings.sound.messages = 0.25;
    let changed = levels(&orders(&mut listener, &flier)).unwrap();
    assert!((changed.messages - 0.25).abs() < f32::EPSILON);
}
