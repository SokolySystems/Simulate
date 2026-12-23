//! The radios, the audio panel and the transponder: their windows, and the bar.

use sim3x_avionics::Command;
use sim3x_avionics::command::{AudioSwitch, RadioCommand, Setting, TunerId};
use sim3x_avionics::sensed::Sensed;
use sim3x_avionics::sensed::units::{ComFault, NavFault, TransponderFault};
use sim3x_avionics::suite::radios::{Band, Isolation, TransponderMode, UserFrequencyCommand};
use sim3x_avionics::suite::settings::{DataBarSetup, Side};

use super::super::crew::Crew;
use super::windows::{keypad, tab};
use super::{Shot, settings};
use crate::unit::act::{Act, Channel, Entry, KeyCap, Popup, RadioWindow, Tabs};
use crate::unit::level::Level;

const COM: TunerId = TunerId::Com(0);

fn set_bar(crew: &mut Crew, change: impl FnOnce(&mut DataBarSetup)) {
    let mut bar = settings(crew).data_bar;
    change(&mut bar);
    crew.flier.send(Command::Set(Setting::DataBar(bar)));
}

fn radio(crew: &mut Crew, commands: impl IntoIterator<Item = RadioCommand>) {
    for command in commands {
        crew.flier.send(Command::Radio(command));
    }
}

fn sensing(crew: &mut Crew, fault: fn(&mut Sensed)) {
    crew.flier.fault = fault;
    crew.pass(0.3);
}

fn window(crew: &mut Crew, window: RadioWindow) {
    crew.open(Popup::Radio(window));
}

fn find(crew: &mut Crew, id: TunerId, index: usize) {
    let own = [
        UserFrequencyCommand::Add(Band::Com),
        UserFrequencyCommand::Name(0, "COMPANY".to_owned()),
        UserFrequencyCommand::Tune(0, 130_550),
        UserFrequencyCommand::Add(Band::Com),
    ];
    radio(crew, own.map(RadioCommand::User));
    radio(crew, [RadioCommand::Swap(id), RadioCommand::Swap(id)]);
    tab(crew, Popup::Radio(RadioWindow::Find(id)), Tabs::Find, index);
}

pub(super) const SHOTS: &[Shot] = &[
    ("43-audio-0", |crew| tab(crew, Popup::Audio, Tabs::Audio, 0)),
    ("43-audio-1", |crew| tab(crew, Popup::Audio, Tabs::Audio, 1)),
    ("43-audio-more-radios", |crew| {
        crew.open(Popup::Audio);
        window(crew, RadioWindow::MoreRadios);
    }),
    ("43-audio-more-intercom", |crew| {
        crew.open(Popup::Audio);
        window(crew, RadioWindow::MoreIntercom);
    }),
    ("43-audio-volume", |crew| {
        crew.open(Popup::Audio);
        window(crew, RadioWindow::Volume(Level::Intercom(0)));
    }),
    ("43-audio-volume-shortcut", |crew| {
        set_bar(crew, |bar| bar.audio_shortcut = true);
        crew.open(Popup::Audio);
    }),
    ("43-find-frequency-0", |crew| find(crew, COM, 0)),
    ("43-find-frequency-1", |crew| find(crew, COM, 1)),
    ("43-find-frequency-2", |crew| find(crew, COM, 2)),
    ("43-find-frequency-3", |crew| find(crew, COM, 3)),
    ("43-find-nav-frequency", |crew| {
        find(crew, TunerId::Nav(0), 1);
    }),
    ("43-find-airport", |crew| {
        window(crew, RadioWindow::Airport(COM, "KTST".to_owned()));
    }),
    ("43-user-frequencies", |crew| {
        find(crew, COM, 3);
        window(crew, RadioWindow::Own(COM));
    }),
    ("43-select-radio", |crew| {
        let channel = Channel {
            name: "KTST  TWR".to_owned(),
            khz: 118_300,
        };
        window(crew, RadioWindow::Choose(channel));
    }),
    ("43-tune-com", |crew| keypad(crew, Entry::Frequency(COM))),
    ("43-tune-com-typed", |crew| {
        radio(
            crew,
            [
                RadioCommand::Squelch(COM, true),
                RadioCommand::Monitor(COM, true),
            ],
        );
        keypad(crew, Entry::Frequency(COM));
        for figure in "1243".chars() {
            crew.tap(&Act::Key(KeyCap::Type(figure)));
        }
    }),
    ("43-tune-com-volume", |crew| {
        keypad(crew, Entry::Frequency(COM));
        window(crew, RadioWindow::Volume(Level::Com(0)));
    }),
    ("43-tune-com-shortcut", |crew| {
        set_bar(crew, |bar| bar.com_shortcut = true);
        keypad(crew, Entry::Frequency(COM));
    }),
    ("43-tune-nav", |crew| {
        keypad(crew, Entry::Frequency(TunerId::Nav(0)));
    }),
    ("43-transponder", |crew| keypad(crew, Entry::Code)),
    ("43-transponder-typed", |crew| {
        keypad(crew, Entry::Code);
        for figure in "3257".chars() {
            crew.tap(&Act::Key(KeyCap::Type(figure)));
        }
    }),
    ("09-transponder-standby", |crew| {
        radio(crew, [RadioCommand::Transponder(TransponderMode::Standby)]);
    }),
    ("09-transponder-ident", |crew| {
        radio(crew, [RadioCommand::Code(0o4321), RadioCommand::Ident]);
        sensing(crew, |sensed| sensed.units.replying = true);
    }),
    ("09-transponder-no-adsb", |crew| {
        radio(crew, [RadioCommand::Broadcast(false)]);
        radio(crew, [RadioCommand::FlightId(String::new())]);
    }),
    ("09-on-the-ground", |crew| {
        crew.flier.fault = |sensed| {
            sensed.on_ground = true;
            if let Some(air) = &mut sensed.air {
                air.ias_kt = 0.0;
                air.vs_fpm = 0.0;
            }
            if let Some(gps) = &mut sensed.gps {
                gps.ground_speed_kt = 0.0;
            }
        };
        crew.pass(3.0);
    }),
    ("09-radio-transmitting-and-receiving", |crew| {
        sensing(crew, |sensed| {
            sensed.com_transmitting = [true, false];
            sensed.com_receiving = [false, true];
        });
    }),
    ("09-radio-marks", |crew| {
        radio(
            crew,
            [
                RadioCommand::Squelch(COM, true),
                RadioCommand::Monitor(COM, true),
                RadioCommand::Microphone(1),
                RadioCommand::Hear(COM, true),
                RadioCommand::Hear(TunerId::Nav(0), true),
            ],
        );
        set_bar(crew, |bar| bar.most_fields = 1);
        sensing(crew, |sensed| sensed.com_receiving = [true; 2]);
    }),
    ("09-radio-faults", |crew| {
        set_bar(crew, |bar| bar.most_fields = 1);
        sensing(crew, |sensed| {
            sensed.units.com = [Some(ComFault::CopilotKeyStuck), Some(ComFault::Transmitter)];
            sensed.units.nav = [
                Some(NavFault::NeedsService),
                Some(NavFault::TransferKeyStuck),
            ];
            sensed.units.transponder = Some(TransponderFault::Misconfigured);
        });
    }),
    ("09-radio-volume", |crew| {
        radio(crew, [RadioCommand::Volume(COM, 0.47)]);
        crew.pass(0.3);
    }),
    ("09-audio-split", |crew| {
        radio(crew, [RadioCommand::Audio(AudioSwitch::Split)]);
    }),
    ("09-audio-pilot-isolated", |crew| {
        radio(crew, [RadioCommand::Isolate(Isolation::Pilot)]);
    }),
    ("09-audio-minimized", |crew| {
        set_bar(crew, |bar| bar.audio_minimized = true);
        radio(crew, [RadioCommand::Isolate(Isolation::Crew)]);
    }),
    ("09-bar-turned-round", |crew| {
        set_bar(crew, |bar| {
            bar.mode_side = Some(Side::Left);
            bar.transponder_side = Side::Right;
            bar.audio_side = Side::Right;
            bar.timer = Some(Side::Right);
        });
        radio(crew, [RadioCommand::Isolate(Isolation::Crew)]);
    }),
    ("09-bar-eight-fields", |crew| {
        set_bar(crew, |bar| bar.most_fields = 8);
    }),
];
