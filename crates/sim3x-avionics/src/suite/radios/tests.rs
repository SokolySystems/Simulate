//! The radios as a crew works them, in the flying avionics.

mod mix;
mod transponder;

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Band, UserFrequencyCommand, written};
use crate::command::{Command, RadioCommand, TunerId};
use crate::demo::Flier;
use crate::refusal::Refusal;
use crate::sensed::NavGuidance;
use crate::sensed::units::{ComFault, NavFault};

fn level() -> Flier {
    Flier::at(270.0, 20.0, 90.0)
}

fn ask(flier: &mut Flier, command: RadioCommand) -> Result<(), Refusal> {
    flier.ask(Command::Radio(command))
}

#[test]
fn a_communication_radio_tunes_wide_and_narrow_channels_to_the_end_of_the_band() {
    let mut flier = level();
    let com = TunerId::Com(0);
    for khz in [118_000, 118_005, 118_010, 127_100, 135_975, 136_990] {
        assert_eq!(ask(&mut flier, RadioCommand::Standby(com, khz)), Ok(()));
        assert_eq!(flier.suite.radios.com[0].standby_khz, khz);
    }
    for khz in [117_975, 118_020, 118_045, 127_095, 136_995, 137_000] {
        let refused = ask(&mut flier, RadioCommand::Standby(com, khz));
        assert_eq!(refused, Err(Refusal::FrequencyOutOfRange), "{khz}");
        assert_eq!(flier.suite.radios.com[0].standby_khz, 136_990);
    }
}

#[test]
fn a_knob_goes_by_the_wide_channels_and_wraps() {
    let turned = |khz, clicks| Band::Com.turned_channel(khz, clicks);
    assert_eq!(turned(118_000, 1), 118_025);
    assert_eq!(turned(118_000, -1), 118_975);
    assert_eq!(turned(118_975, 1), 118_000);
    // From a narrow channel the first click goes to its neighbour on either side.
    assert_eq!(turned(118_005, 1), 118_025);
    assert_eq!(turned(118_005, -1), 118_000);
    assert_eq!(turned(118_010, -2), 118_975);
    assert_eq!(Band::Com.turned_mhz(136_975, 1), 118_975);
    assert_eq!(Band::Com.turned_mhz(118_500, -1), 136_500);
    assert_eq!(Band::Nav.turned_channel(110_950, 1), 110_000);
    assert_eq!(Band::Nav.turned_mhz(108_000, -1), 117_000);
    for khz in (118_000..137_000).filter(|khz| Band::Com.tunes(*khz)) {
        for clicks in -45..45 {
            assert!(Band::Com.tunes(turned(khz, clicks)), "{khz} by {clicks}");
        }
    }
}

#[test]
fn a_volume_is_a_number_within_its_range() {
    let mut flier = level();
    let com = TunerId::Com(1);
    for (asked, taken) in [(0.4, 0.4), (3.0, 1.0), (-1.0, 0.0)] {
        assert_eq!(ask(&mut flier, RadioCommand::Volume(com, asked)), Ok(()));
        assert_eq!(flier.suite.radios.com[1].volume, taken);
        assert_eq!(ask(&mut flier, RadioCommand::Intercom(2, asked)), Ok(()));
        assert_eq!(flier.suite.radios.audio.intercom_volume[2], taken);
    }
    let before = flier.suite.radios.clone();
    for refused in [
        RadioCommand::Volume(com, f32::NAN),
        RadioCommand::Intercom(0, f32::INFINITY),
    ] {
        let answer = ask(&mut flier, refused);
        assert_eq!(answer, Err(Refusal::ValueOutOfRange));
    }
    assert_eq!(flier.suite.radios, before);
}

#[test]
fn a_navigation_receiver_has_neither_squelch_nor_monitor() {
    let mut flier = level();
    let before = flier.suite.radios.clone();
    for refused in [
        RadioCommand::Squelch(TunerId::Nav(0), true),
        RadioCommand::Monitor(TunerId::Nav(1), true),
    ] {
        assert_eq!(ask(&mut flier, refused), Err(Refusal::NoSuchRadio));
    }
    assert_eq!(flier.suite.radios, before);
}

#[test]
fn the_crew_keeps_frequencies_under_names_of_its_own() {
    let mut flier = level();
    let mut user = |command| ask(&mut flier, RadioCommand::User(command));
    assert_eq!(user(UserFrequencyCommand::Add(Band::Com)), Ok(()));
    let name = "Company operations".to_owned();
    assert_eq!(user(UserFrequencyCommand::Name(0, name)), Ok(()));
    assert_eq!(user(UserFrequencyCommand::Tune(0, 130_550)), Ok(()));
    assert_eq!(
        user(UserFrequencyCommand::Tune(0, 110_300)),
        Err(Refusal::FrequencyOutOfRange)
    );
    assert_eq!(
        user(UserFrequencyCommand::Tune(1, 130_550)),
        Err(Refusal::NoSuchItem)
    );
    let kept = flier.suite.radios.user.clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].name, "Company oper");
    assert_eq!(kept[0].khz, Some(130_550));

    let mut user = |command| ask(&mut flier, RadioCommand::User(command));
    assert_eq!(user(UserFrequencyCommand::Delete(0)), Ok(()));
    assert_eq!(
        user(UserFrequencyCommand::Delete(0)),
        Err(Refusal::NoSuchItem)
    );
    for _ in 0..super::USER_FREQUENCIES {
        assert_eq!(user(UserFrequencyCommand::Add(Band::Nav)), Ok(()));
    }
    assert_eq!(
        user(UserFrequencyCommand::Add(Band::Nav)),
        Err(Refusal::FrequenciesFull)
    );
}

#[test]
fn full_radio_memories_still_cross_the_wire() {
    let mut flier = Flier::touring();
    let name: String = "W".repeat(40);
    for index in 0..super::USER_FREQUENCIES {
        for command in [
            UserFrequencyCommand::Add(Band::Com),
            UserFrequencyCommand::Name(index, name.clone()),
            UserFrequencyCommand::Tune(index, 136_975),
        ] {
            assert_eq!(ask(&mut flier, RadioCommand::User(command)), Ok(()));
        }
    }
    let copy = postcard::to_allocvec(&flier.suite).unwrap();
    assert!(copy.len() < 16 * 1024, "{} bytes", copy.len());
}

#[test]
fn a_stuck_key_or_a_dead_transmitter_sends_nothing() {
    let sends = |fault: fn(&mut crate::sensed::Sensed)| {
        let mut flier = level();
        flier.fault = fault;
        flier.fly(0.2);
        flier.suite.sensed.com_transmitting
    };
    assert_eq!(sends(|s| s.com_transmitting = [true; 2]), [true; 2]);
    for (fault, message) in [
        (ComFault::BothKeysStuck, "BOTH PTT STUCK"),
        (ComFault::Transmitter, "TX HARDWARE FAULT"),
    ] {
        assert_eq!(fault.message(), message);
    }
    let stuck = sends(|s| {
        s.com_transmitting = [true; 2];
        s.units.com[0] = Some(ComFault::BothKeysStuck);
    });
    assert_eq!(stuck, [false, true]);
    let dead = sends(|s| {
        s.com_transmitting = [true; 2];
        s.units.com[1] = Some(ComFault::Transmitter);
    });
    assert_eq!(dead, [true, false]);
    // The other pilot's key still works.
    let one = sends(|s| {
        s.com_transmitting = [true; 2];
        s.units.com[0] = Some(ComFault::PilotKeyStuck);
    });
    assert_eq!(one, [true; 2]);
}

#[test]
fn a_failed_receiver_guides_nobody() {
    use crate::demo::LOCALIZER_KHZ;
    let mut flier = level();
    let tune = RadioCommand::Active(TunerId::Nav(0), LOCALIZER_KHZ);
    assert_eq!(ask(&mut flier, tune), Ok(()));
    let glide = |flier: &Flier| {
        let signal = flier.suite.sensed.nav[0].as_ref()?;
        match signal.guidance {
            NavGuidance::Localizer { up_deg, .. } => Some(up_deg.is_some()),
            NavGuidance::Vor { .. } => None,
        }
    };
    flier.fly(0.5);
    assert_eq!(glide(&flier), Some(true));
    flier.fault = |s| s.units.nav[0] = Some(NavFault::GlideslopeNeedsService);
    flier.fly(0.5);
    assert_eq!(glide(&flier), Some(true));
    flier.fault = |s| s.units.nav[0] = Some(NavFault::GlideslopeFailed);
    flier.fly(0.5);
    assert_eq!(glide(&flier), Some(false));
    flier.fault = |s| s.units.nav[0] = Some(NavFault::Failed);
    flier.fly(0.5);
    assert_eq!(glide(&flier), None);
}

#[test]
fn high_sensitivity_picks_a_faint_marker_up() {
    use crate::command::AudioSwitch;
    let mut flier = level();
    flier.fault = |s| s.units.faint_marker = Some(0);
    flier.fly(0.2);
    assert_eq!(flier.suite.sensed.marker, None);
    let high = RadioCommand::Audio(AudioSwitch::MarkerHigh);
    assert_eq!(ask(&mut flier, high), Ok(()));
    flier.fly(0.2);
    assert_eq!(flier.suite.sensed.marker, Some(0));
}

#[test]
fn a_frequency_is_written_as_its_band_writes_it() {
    let all: Vec<String> = [118_005, 110_300]
        .into_iter()
        .filter_map(|khz| Some(written(khz, Band::of(khz)?)))
        .collect();
    assert_eq!(all, ["118.005", "110.30"]);
    assert_eq!(Band::of(118_020), None);
}
