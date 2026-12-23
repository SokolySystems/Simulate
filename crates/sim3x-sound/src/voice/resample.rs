//! From the rate the voice is made at to the one it is wanted at.

use alloc::vec::Vec;
use core::f64::consts::PI;

use libm::{cos, floor, sin};

/// Samples on each side that a new one is made of.
const REACH: i64 = 16;

/// `samples` of `from_hz` a second, at `to_hz` a second.
pub(super) fn to_rate(samples: &[f64], from_hz: u32, to_hz: u32) -> Vec<f32> {
    if from_hz == to_hz {
        return samples.iter().map(|sample| *sample as f32).collect();
    }
    let ratio = f64::from(from_hz) / f64::from(to_hz.max(1));
    // What the slower rate cannot carry is left out.
    let cut = (1.0 / ratio).min(1.0);
    let many = (samples.len() as f64 / ratio) as u64;
    (0..many)
        .map(|index| {
            let at = index as f64 * ratio;
            let whole = floor(at) as i64;
            let near = (whole - REACH + 1)..=(whole + REACH);
            let sum: f64 = near
                .filter_map(|place| {
                    let sample = samples.get(usize::try_from(place).ok()?)?;
                    Some(sample * weight(at - place as f64, cut))
                })
                .sum();
            sum as f32
        })
        .collect()
}

/// How much a sample `far` away counts.
fn weight(far: f64, cut: f64) -> f64 {
    let window = 0.5 + 0.5 * cos(PI * far / (REACH as f64 + 1.0));
    let turned = PI * far * cut;
    if turned.abs() < 1.0e-9 {
        cut * window
    } else {
        cut * window * sin(turned) / turned
    }
}
