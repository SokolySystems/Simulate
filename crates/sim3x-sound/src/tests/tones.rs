//! The tones: their pitches, and when they are keyed.

use std::vec::Vec;

use sim3x_avionics::suite::alerts::Sound;

use super::{amount, loudness};
use crate::{Bank, Held, Marker, Mixer, Order, Stalling, render};

const RATE_HZ: u32 = 48_000;

/// `seconds` of `held`, ordered again as often as a display does.
fn holding(held: Held, seconds: f64) -> Vec<f32> {
    let mut mixer = Mixer::new(Bank::empty(RATE_HZ));
    let samples = (seconds * f64::from(RATE_HZ)) as usize;
    (0..samples)
        .map(|index| {
            if index % 800 == 0 {
                mixer.obey(Order::Hold(held));
            }
            mixer.next_sample()
        })
        .collect()
}

/// When a tone starts, seconds.
fn beginnings(samples: &[f32]) -> Vec<f64> {
    let loud = loudness(samples, RATE_HZ, 5);
    let limit = 0.4 * loud.iter().copied().fold(0.0, f64::max);
    let starts = loud.windows(2).enumerate();
    let mut starts: Vec<f64> = starts
        .filter(|(_, pair)| pair[0] <= limit && pair[1] > limit)
        .map(|(index, _)| (index + 1) as f64 * 0.005)
        .collect();
    if loud[0] > limit {
        starts.insert(0, 0.0);
    }
    starts
}

/// The part of the time a tone is heard.
fn keyed(samples: &[f32]) -> f64 {
    let loud = loudness(samples, RATE_HZ, 5);
    let limit = 0.4 * loud.iter().copied().fold(0.0, f64::max);
    loud.iter().filter(|loud| **loud > limit).count() as f64 / loud.len() as f64
}

fn marker(marker: Marker) -> Held {
    Held {
        marker: Some(marker),
        ..Held::default()
    }
}

#[test]
fn an_outer_marker_is_two_dashes_a_second_of_400_hertz() {
    let samples = holding(marker(Marker::Outer), 4.0);
    assert!(amount(&samples, 400.0, RATE_HZ) > 10.0 * amount(&samples, 1_300.0, RATE_HZ));
    assert_eq!(beginnings(&samples).len(), 8);
    // A dash is three times as long as the gap after it.
    let part = keyed(&samples);
    assert!((0.7..0.8).contains(&part), "{part}");
}

#[test]
fn a_middle_marker_alternates_dots_and_dashes_of_1300_hertz() {
    let samples = holding(marker(Marker::Middle), 60.0 / 95.0 * 6.0);
    assert!(amount(&samples, 1_300.0, RATE_HZ) > 10.0 * amount(&samples, 400.0, RATE_HZ));
    let starts = beginnings(&samples);
    assert_eq!(starts.len(), 12, "{starts:?}");
    // A dot and its gap are half as long as a dash and its gap.
    for [dot, dash] in starts.as_chunks().0 {
        let gap = dash - dot;
        assert!((0.19..0.23).contains(&gap), "{gap}");
    }
}

#[test]
fn an_inner_marker_is_six_dots_a_second_of_3000_hertz() {
    let samples = holding(marker(Marker::Inner), 3.0);
    assert!(amount(&samples, 3_000.0, RATE_HZ) > 10.0 * amount(&samples, 1_300.0, RATE_HZ));
    assert_eq!(beginnings(&samples).len(), 18);
}

#[test]
fn an_unacknowledged_disconnect_goes_high_and_low_without_a_pause() {
    let held = Held {
        disconnect: true,
        ..Held::default()
    };
    let samples = holding(held, 10.0);
    let loud = loudness(&samples, RATE_HZ, 20);
    let quietest = loud[1..].iter().copied().fold(1.0, f64::min);
    let loudest = loud.iter().copied().fold(0.0, f64::max);
    assert!(quietest > 0.7 * loudest, "{quietest} of {loudest}");
    let (halves, _) = samples.as_chunks::<{ RATE_HZ as usize / 4 }>();
    for (half, tone) in halves.iter().enumerate() {
        let (high, low) = (amount(tone, 1_150.0, RATE_HZ), amount(tone, 820.0, RATE_HZ));
        assert_eq!(high > low, half % 2 == 0, "half {half}: {high} {low}");
    }
}

#[test]
fn the_stall_tone_beeps_faster_with_the_angle_and_then_stays() {
    let rate = |part| {
        let held = Held {
            stalling: Some(Stalling::Near(part)),
            ..Held::default()
        };
        beginnings(&holding(held, 4.0)).len()
    };
    let rates = [0.0, 0.3, 0.6, 1.0].map(rate);
    assert!(rates.is_sorted_by(|a, b| a < b), "{rates:?}");
    let held = Held {
        stalling: Some(Stalling::Now),
        ..Held::default()
    };
    let samples = holding(held, 4.0);
    assert_eq!(beginnings(&samples).len(), 1);
    assert!(keyed(&samples) > 0.99);
}

#[test]
fn a_tone_stops_when_nobody_holds_it_any_more() {
    let mut mixer = Mixer::new(Bank::empty(RATE_HZ));
    mixer.obey(Order::Hold(marker(Marker::Outer)));
    let samples: Vec<f32> = (0..2 * RATE_HZ).map(|_| mixer.next_sample()).collect();
    let (heard, after) = samples.split_at(RATE_HZ as usize);
    assert!(heard[..RATE_HZ as usize / 4].iter().any(|s| s.abs() > 0.1));
    assert!(after.iter().all(|sample| *sample == 0.0));
}

#[test]
fn every_tone_begins_and_ends_in_silence_and_none_is_like_another() {
    let tones = [
        Sound::Altitude,
        Sound::Disconnect,
        Sound::YawDamper,
        Sound::Chime,
        Sound::Warning,
    ];
    let made = tones.map(|sound| render(sound, RATE_HZ));
    for (tone, sound) in made.iter().zip(tones) {
        assert!(tone.iter().all(|sample| sample.abs() <= 1.0));
        assert!(tone[0].abs() < 0.01, "{sound:?} begins with a click");
        assert!(
            tone[tone.len() - 1].abs() < 0.02,
            "{sound:?} ends with a click"
        );
        // A step from one sample to the next is a click too.
        let step = tone.windows(2).map(|s| (s[1] - s[0]).abs());
        assert!(step.fold(0.0, f32::max) < 0.25, "{sound:?} clicks");
    }
    for (index, tone) in made.iter().enumerate() {
        assert!(made[index + 1..].iter().all(|other| other != tone));
    }
}
