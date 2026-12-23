//! The line to the device's callback, with a test in the place of the device.

use sim3x_avionics::suite::alerts::Sound;
use sim3x_sound::{Bank, Order};

use crate::line::{Health, line};

const RATE_HZ: u32 = 8_000;

#[test]
fn an_order_is_heard_on_the_front_channels_in_the_devices_own_format() {
    let (mut line, mut filler, _fault) = line(Bank::full(RATE_HZ), 6);
    assert!(line.give(Order::Play(Sound::Traffic)));
    let mut data = vec![1_i16; 6 * RATE_HZ as usize / 2];
    filler.fill(&mut data);
    let loudest = |channel| {
        let samples = data.iter().skip(channel).step_by(6);
        samples.map(|sample| sample.unsigned_abs()).max()
    };
    assert!(loudest(0) > Some(8_000), "{:?}", loudest(0));
    assert_eq!(loudest(0), loudest(1));
    assert!((2..6).all(|channel| loudest(channel) == Some(0)));
}

#[test]
fn silence_of_an_unsigned_format_is_its_middle() {
    let (_line, mut filler, _fault) = line(Bank::empty(RATE_HZ), 2);
    let mut data = vec![7_u16; 200];
    filler.fill(&mut data);
    assert!(data.iter().all(|sample| *sample == 32_768));
}

#[test]
fn a_full_line_refuses_and_loses_nothing() {
    let (mut line, mut filler, _fault) = line(Bank::empty(RATE_HZ), 1);
    let given = (0..1_000).take_while(|_| line.give(Order::Play(Sound::Chime)));
    let given = given.count();
    assert!((16..1_000).contains(&given), "{given}");
    filler.fill(&mut [0.0_f32; 8]);
    assert!(line.give(Order::Play(Sound::Chime)));
}

#[test]
fn a_device_that_asks_for_nothing_is_asleep_until_it_asks_again() {
    let (mut line, mut filler, fault) = line(Bank::empty(RATE_HZ), 1);
    let looks: Vec<Health> = (0..180).map(|_| line.look()).collect();
    assert_eq!(looks[0], Health::Awake);
    assert_eq!(looks[179], Health::Asleep { knock: true });
    let knocks = looks
        .iter()
        .filter(|h| **h == Health::Asleep { knock: true });
    assert_eq!(knocks.count(), 3);
    filler.fill(&mut [0.0_f32; 8]);
    assert_eq!(line.look(), Health::Awake);
    fault.tell();
    assert_eq!(line.look(), Health::Lost);
}

#[test]
fn what_was_ordered_before_a_hush_is_not_heard_after_it() {
    let (mut line, mut filler, _fault) = line(Bank::full(RATE_HZ), 1);
    let loudest = |data: &[f32]| data.iter().fold(0.0_f32, |most, s| most.max(s.abs()));
    let mut second = vec![0.0_f32; RATE_HZ as usize];
    // The device slept while these came.
    assert!(line.give(Order::Play(Sound::Traffic)));
    line.hush();
    filler.fill(&mut second);
    assert_eq!(loudest(&second), 0.0);
    assert!(line.give(Order::Play(Sound::Traffic)));
    filler.fill(&mut second[..2_000]);
    assert!(loudest(&second[..2_000]) > 0.1);
    // Put away in the middle of a word, it does not end the word when it is back.
    line.hush();
    filler.fill(&mut second);
    assert_eq!(loudest(&second[200..]), 0.0);
}
