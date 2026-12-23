//! A flight from its avionics to the samples a device is given.

use sim3x_avionics::Command;
use sim3x_avionics::command::Select;
use sim3x_avionics::demo::Flier;
use sim3x_avionics::suite::alerts::Sound;
use sim3x_sound::{Bank, Listener, render};

use crate::line::line;

const RATE_HZ: u32 = 8_000;
/// Samples a device asks for at a time.
const ASKED: usize = 80;

/// Where `sound` begins in `samples`, which hold it as loud as it was made.
fn places(samples: &[f32], sound: Sound) -> Vec<usize> {
    let made = render(sound, RATE_HZ);
    let loudest = (0..made.len()).max_by(|a, b| made[*a].abs().total_cmp(&made[*b].abs()));
    let mark = loudest.unwrap();
    (0..samples.len().saturating_sub(made.len()))
        .filter(|from| (samples[from + mark] - made[mark]).abs() < 1.0e-3)
        .filter(|from| {
            let there = &samples[*from..from + made.len()];
            there.iter().zip(&made).all(|(a, b)| (a - b).abs() < 1.0e-3)
        })
        .collect()
}

#[test]
fn a_climb_to_the_selected_altitude_is_heard_at_1000_and_at_200_feet() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut listener = Listener::default();
    let (mut line, mut filler, _fault) = line(Bank::full(RATE_HZ), 1);
    flier.send(Command::Select(Select::Altitude(
        flier.altitude_ft + 1_300.0,
    )));
    flier.hands = Some([0.0, 7.0]);
    flier.thrust = 3.0;
    let (mut samples, mut due) = (Vec::new(), Vec::new());
    let target = flier.altitude_ft + 1_300.0;
    while flier.altitude_ft < target - 100.0 {
        let before = target - flier.altitude_ft;
        flier.fly(0.05);
        let after = target - flier.altitude_ft;
        if [1_000.0, 200.0]
            .iter()
            .any(|at| before > *at && after <= *at)
        {
            due.push(samples.len());
        }
        listener.hear(1, &flier.suite, 1.0, |order| line.give(order));
        for _ in 0..RATE_HZ as usize / 20 / ASKED {
            let mut data = [0.0_f32; ASKED];
            filler.fill(&mut data);
            samples.extend(data);
        }
    }
    assert_eq!(due.len(), 2);
    samples.extend([0.0; RATE_HZ as usize]);
    let heard = places(&samples, Sound::Altitude);
    assert_eq!(heard.len(), 2, "{heard:?} for {due:?}");
    for (heard, due) in heard.iter().zip(&due) {
        let late_s = heard.abs_diff(*due) as f64 / f64::from(RATE_HZ);
        assert!(late_s < 0.2, "{late_s} seconds late");
    }
}
