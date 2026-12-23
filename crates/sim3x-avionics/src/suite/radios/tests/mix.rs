//! Who hears what, as a table.

use super::super::{AudioMix, AudioSource, Isolation, MutedBy, Seat};
use super::*;
use crate::command::AudioSwitch;
use crate::command::RadioCommand::{
    self as Radio, Audio, Hear, Intercom, Isolate, Microphone, Monitor, Squelch, Volume,
};
use crate::sensed::Sensed;
use crate::suite::radios::AudioSource::{Alerts, Com, Marker, Monitored, Nav, Noise, Voice};
use alloc::vec;

/// The mix after `commands`, with `com_receiving` as given.
fn mix(commands: &[Radio], receiving: [bool; 2]) -> AudioMix {
    let mut flier = level();
    // Volumes that tell the sources apart.
    let volumes = [
        Volume(TunerId::Com(0), 0.1),
        Volume(TunerId::Com(1), 0.2),
        Volume(TunerId::Nav(0), 0.3),
        Volume(TunerId::Nav(1), 0.4),
        Intercom(0, 0.5),
        Intercom(1, 0.6),
        Intercom(2, 0.9),
    ];
    for command in volumes.iter().chain(commands) {
        assert_eq!(ask(&mut flier, command.clone()), Ok(()), "{command:?}");
    }
    flier.fault = match receiving {
        [false, false] => |_: &mut Sensed| {},
        [true, false] => |s: &mut Sensed| s.com_receiving = [true, false],
        [false, true] => |s: &mut Sensed| s.com_receiving = [false, true],
        [true, true] => |s: &mut Sensed| s.com_receiving = [true, true],
    };
    flier.fly(0.1);
    flier.suite.audio_mix()
}

/// What one headset plays now, with its level.
fn plays(mix: &AudioMix, seat: usize) -> Vec<(AudioSource, f32)> {
    let hears = mix.headsets[seat].hears.iter();
    hears
        .filter(|heard| heard.level() > 0.0)
        .map(|heard| (heard.source, heard.level()))
        .collect()
}

const PILOT: Seat = Seat::Pilot;
const COPILOT: Seat = Seat::Copilot;
const PASSENGERS: Seat = Seat::Passengers;

/// A row: what is done, what is received, who talks on what, and what each seat plays.
type Row = (
    &'static str,
    Vec<Radio>,
    [bool; 2],
    [Option<u8>; 2],
    [Vec<(AudioSource, f32)>; 3],
);

/// The voices as each seat has them: the pilot's two, the copilot's two, and three behind.
const VOICES: [(AudioSource, f32); 7] = [
    (Voice(COPILOT), 0.5),
    (Voice(PASSENGERS), 0.5),
    (Voice(PILOT), 0.6),
    (Voice(PASSENGERS), 0.6),
    (Voice(PILOT), 0.9),
    (Voice(COPILOT), 0.9),
    (Voice(PASSENGERS), 0.9),
];
const ALERTS: (AudioSource, f32) = (Alerts, 0.8);
const QUIET: [bool; 2] = [false; 2];

/// Rows in which everybody shares the radios.
fn selections() -> Vec<Row> {
    let heard = |radios: &[(AudioSource, f32)]| {
        let with = |own: &[(AudioSource, f32)], crew: bool| {
            let mut all = radios.to_vec();
            all.extend(own);
            all.extend(crew.then_some(ALERTS));
            all
        };
        [
            with(&VOICES[..2], true),
            with(&VOICES[2..4], true),
            with(&VOICES[4..], false),
        ]
    };
    let first = [(Com(0), 0.1)];
    let both = [(Com(0), 0.1), (Com(1), 0.2)];
    vec![
        ("power on", vec![], QUIET, [Some(0); 2], heard(&first)),
        (
            "talking on the second radio leaves the first",
            vec![Microphone(1)],
            QUIET,
            [Some(1); 2],
            heard(&[(Com(1), 0.2)]),
        ),
        (
            "both radios",
            vec![Hear(TunerId::Com(1), true)],
            QUIET,
            [Some(0); 2],
            heard(&both),
        ),
        (
            "talking on the other of two that are heard",
            vec![Hear(TunerId::Com(1), true), Microphone(1)],
            QUIET,
            [Some(1); 2],
            heard(&both),
        ),
        (
            "an identification and the marker",
            vec![Hear(TunerId::Nav(1), true), Audio(AudioSwitch::Marker)],
            QUIET,
            [Some(0); 2],
            heard(&[first[0], (Nav(1), 0.4), (Marker, 0.7)]),
        ),
    ]
}

/// Rows in which not everybody hears the same.
fn separations() -> Vec<Row> {
    vec![
        (
            "a split",
            vec![Audio(AudioSwitch::Split)],
            QUIET,
            [Some(0), Some(1)],
            [
                vec![(Com(0), 0.1), VOICES[0], VOICES[1], ALERTS],
                vec![(Com(1), 0.2), VOICES[2], VOICES[3], ALERTS],
                VOICES[4..].to_vec(),
            ],
        ),
        (
            "the pilot alone",
            vec![
                Isolate(Isolation::Pilot),
                Hear(TunerId::Nav(0), true),
                Audio(AudioSwitch::Marker),
            ],
            QUIET,
            [Some(0), None],
            [
                vec![(Com(0), 0.1), (Nav(0), 0.3), (Marker, 0.7), ALERTS],
                vec![VOICES[3], ALERTS],
                vec![VOICES[5], VOICES[6]],
            ],
        ),
        (
            "the crew alone",
            vec![Isolate(Isolation::Crew), Hear(TunerId::Nav(0), true)],
            QUIET,
            [Some(0); 2],
            [
                vec![(Com(0), 0.1), (Nav(0), 0.3), VOICES[0], ALERTS],
                vec![(Com(0), 0.1), (Nav(0), 0.3), VOICES[2], ALERTS],
                vec![VOICES[6]],
            ],
        ),
    ]
}

#[test]
fn every_seat_hears_what_is_selected_for_it() {
    for (what, commands, receiving, talk, expected) in selections().into_iter().chain(separations())
    {
        let mix = mix(&commands, receiving);
        for (seat, expected) in expected.iter().enumerate() {
            assert_eq!(&plays(&mix, seat), expected, "{what}, seat {seat}");
        }
        let [pilot, copilot, passengers] = &mix.headsets;
        assert_eq!([pilot.talks_on, copilot.talks_on], talk, "{what}");
        assert_eq!(passengers.talks_on, None, "{what}");
    }
}

/// What holds `source` back for each seat.
fn held(mix: &AudioMix, source: AudioSource) -> [Option<MutedBy>; 3] {
    let muted = |seat: usize| {
        let hears = &mix.headsets[seat].hears;
        hears.iter().find(|heard| heard.source == source)?.muted
    };
    [muted(0), muted(1), muted(2)]
}

#[test]
fn a_source_is_held_back_by_what_goes_before_it() {
    let both = Hear(TunerId::Com(1), true);
    let in_use = Some(MutedBy::RadioInUse);
    let active = Some(MutedBy::ActiveFrequency);
    let mute = vec![both.clone(), Audio(AudioSwitch::MonitorMute)];
    let listen = vec![Monitor(TunerId::Com(0), true)];
    let quiet_behind = vec![Audio(AudioSwitch::RadioMutesIntercom)];
    let mut split_behind = quiet_behind.clone();
    split_behind.push(Audio(AudioSwitch::Split));
    let rows = [
        (&mute, [false, true], Com(1), [None; 3]),
        (&mute, [true, false], Com(1), [in_use; 3]),
        (&mute, [true, true], Com(0), [None; 3]),
        (&vec![both], [true, true], Com(1), [None; 3]),
        (&listen, [false, false], Monitored(0), [None; 3]),
        (&listen, [true, false], Monitored(0), [active; 3]),
        (&quiet_behind, [false, false], Voice(PASSENGERS), [None; 3]),
        (
            &quiet_behind,
            [true, false],
            Voice(PASSENGERS),
            [in_use, in_use, None],
        ),
        (&quiet_behind, [true, false], Voice(COPILOT), [None; 3]),
        // In a split each pilot has a radio of their own in use.
        (
            &split_behind,
            [false, true],
            Voice(PASSENGERS),
            [None, in_use, None],
        ),
    ];
    for (commands, receiving, source, expected) in rows {
        let mix = mix(commands, receiving);
        assert_eq!(
            held(&mix, source),
            expected,
            "{source:?} after {commands:?}, receiving {receiving:?}"
        );
    }
}

#[test]
fn a_radio_without_squelch_is_heard_all_the_time() {
    let open = [Squelch(TunerId::Com(0), true)];
    assert_eq!(mix(&open, [false; 2]).headsets[0].level(Noise(0)), 0.1);
    assert_eq!(mix(&open, [true, false]).headsets[0].level(Noise(0)), 0.0);
    assert_eq!(mix(&[], [false; 2]).headsets[0].level(Noise(0)), 0.0);
}

#[test]
fn the_speaker_always_gives_the_alerts() {
    let off = mix(&[], [false; 2]);
    assert_eq!(off.speaker_level(Alerts), 0.8);
    assert_eq!(off.speaker_level(Com(0)), 0.0);
    let on = [Audio(AudioSwitch::Speaker), Audio(AudioSwitch::Marker)];
    let on = mix(&on, [false; 2]);
    assert_eq!(on.speaker_level(Alerts), 0.8);
    assert_eq!(on.speaker_level(Com(0)), 0.1);
    assert_eq!(on.speaker_level(Marker), 0.7);
}

#[test]
fn directions_tell_the_sources_apart() {
    let from = |mix: &AudioMix, seat: usize, source| {
        let hears = &mix.headsets[seat].hears;
        hears.iter().find(|heard| heard.source == source)?.from_deg
    };
    let radios = Audio(AudioSwitch::Radio3d);
    let one = mix(std::slice::from_ref(&radios), [false; 2]);
    assert_eq!(from(&one, 0, Com(0)), Some(0.0));
    let two = mix(&[radios, Hear(TunerId::Com(1), true)], [false; 2]);
    assert_eq!(from(&two, 0, Com(0)), Some(-30.0));
    assert_eq!(from(&two, 0, Com(1)), Some(30.0));
    assert_eq!(from(&two, 0, Voice(COPILOT)), None);
    let seats = mix(&[Audio(AudioSwitch::Intercom3d)], [false; 2]);
    assert_eq!(from(&seats, 0, Voice(COPILOT)), Some(90.0));
    assert_eq!(from(&seats, 1, Voice(PILOT)), Some(-90.0));
    assert_eq!(from(&seats, 0, Com(0)), None);
}

/// No switch of the panel is there for its own lamp only.
#[test]
fn every_control_changes_what_somebody_hears() {
    // Something is received, and listened to in every way there is.
    let base = [
        Hear(TunerId::Com(1), true),
        Hear(TunerId::Nav(0), true),
        Audio(AudioSwitch::Speaker),
    ];
    let controls = [
        Volume(TunerId::Com(0), 0.9),
        Volume(TunerId::Nav(0), 0.9),
        Intercom(0, 0.1),
        Intercom(1, 0.1),
        Intercom(2, 0.1),
        Monitor(TunerId::Com(0), true),
        Squelch(TunerId::Com(1), true),
        Hear(TunerId::Com(1), false),
        Hear(TunerId::Nav(0), false),
        Hear(TunerId::Nav(1), true),
        Microphone(1),
        Isolate(Isolation::Pilot),
        Isolate(Isolation::Crew),
        Audio(AudioSwitch::Split),
        Audio(AudioSwitch::Speaker),
        Audio(AudioSwitch::Marker),
        Audio(AudioSwitch::MonitorMute),
        Audio(AudioSwitch::RadioMutesIntercom),
        Audio(AudioSwitch::Radio3d),
        Audio(AudioSwitch::Intercom3d),
    ];
    let before = mix(&base, [true, false]);
    for control in controls {
        let mut commands = base.to_vec();
        commands.push(control.clone());
        assert_ne!(mix(&commands, [true, false]), before, "{control:?}");
    }
}

#[test]
fn the_radio_that_is_talked_on_is_always_heard() {
    let mut flier = level();
    let before = flier.suite.radios.clone();
    let deaf = Hear(TunerId::Com(0), false);
    assert_eq!(ask(&mut flier, deaf), Err(Refusal::KeyInhibited));
    assert_eq!(flier.suite.radios, before);
    assert_eq!(ask(&mut flier, Microphone(2)), Err(Refusal::NoSuchRadio));
}

#[test]
fn messages_are_as_loud_as_they_were_set() {
    use crate::command::Setting;
    let mut flier = level();
    let mut sound = flier.suite.settings.sound;
    sound.messages = 0.25;
    assert_eq!(flier.ask(Command::Set(Setting::Sound(sound))), Ok(()));
    let mix = flier.suite.audio_mix();
    assert_eq!(mix.headsets[0].level(Alerts), 0.25);
    assert_eq!(mix.speaker_level(Alerts), 0.25);
}
