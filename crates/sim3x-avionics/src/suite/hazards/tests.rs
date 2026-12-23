mod terrain;
mod traffic;

use alloc::vec::Vec;

use super::super::alerts::Sound;
use crate::demo::Flier;

/// How often `sound` was given since power came on.
fn heard(flier: &Flier, sound: Sound) -> usize {
    let sounds = flier.suite.alerts.sounds.iter();
    sounds.filter(|(_, played)| *played == sound).count()
}

/// The sounds given, in their order.
fn all_heard(flier: &Flier) -> Vec<Sound> {
    let sounds = flier.suite.alerts.sounds.iter();
    sounds.map(|(_, sound)| *sound).collect()
}
