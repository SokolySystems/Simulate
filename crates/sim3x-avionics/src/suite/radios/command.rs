//! Works the radios.

use super::{Radios, Tuner};
use crate::command::{RadioCommand, TunerId};
use crate::refusal::Refusal;

impl Radios {
    /// The radio `id`.
    #[must_use]
    pub fn tuner(&self, id: TunerId) -> Option<&Tuner> {
        match id {
            TunerId::Com(n) => self.com.get(usize::from(n)),
            TunerId::Nav(n) => self.nav.get(usize::from(n)),
        }
    }

    fn tuner_mut(&mut self, id: TunerId) -> Result<&mut Tuner, Refusal> {
        match id {
            TunerId::Com(n) => self.com.get_mut(usize::from(n)),
            TunerId::Nav(n) => self.nav.get_mut(usize::from(n)),
        }
        .ok_or(Refusal::NoSuchRadio)
    }

    /// The communication radio `id`: a navigation receiver has neither squelch nor monitor.
    fn com_mut(&mut self, id: TunerId) -> Result<&mut Tuner, Refusal> {
        match id {
            TunerId::Com(_) => self.tuner_mut(id),
            TunerId::Nav(_) => Err(Refusal::NoSuchRadio),
        }
    }

    /// Does `command` whole, or refuses it and changes nothing.
    pub(in crate::suite) fn command(&mut self, command: RadioCommand) -> Result<(), Refusal> {
        match command {
            RadioCommand::Swap(id) => self.tuner_mut(id)?.swap(),
            RadioCommand::Standby(id, khz) => self.tuner_mut(id)?.set_standby(khz)?,
            RadioCommand::Active(id, khz) => {
                let tuner = self.tuner_mut(id)?;
                tuner.set_standby(khz)?;
                tuner.swap();
            }
            RadioCommand::Monitor(id, on) => self.com_mut(id)?.monitoring = on,
            RadioCommand::Squelch(id, open) => self.com_mut(id)?.squelch_open = open,
            RadioCommand::Volume(id, volume) => {
                self.tuner_mut(id)?.volume = settable(volume)?;
            }
            RadioCommand::Intercom(who, volume) => {
                let level = self.audio.intercom_volume.get_mut(usize::from(who));
                *level.ok_or(Refusal::NoSuchItem)? = settable(volume)?;
            }
            RadioCommand::Hear(id, on) => self.audio.hear(id, on)?,
            RadioCommand::Microphone(n) => self.audio.talk_on(n)?,
            RadioCommand::Audio(switch) => self.audio.turn(switch),
            RadioCommand::Isolate(who) => self.audio.isolation = who,
            RadioCommand::User(command) => command.apply(&mut self.user)?,
            RadioCommand::Code(code) => self.transponder.set_code(code)?,
            RadioCommand::VisualCode => self.transponder.toggle_vfr(),
            RadioCommand::Transponder(mode) => self.transponder.mode = mode,
            RadioCommand::Ident => self.transponder.ident()?,
            RadioCommand::FlightId(id) => self.transponder.set_flight_id(id)?,
            RadioCommand::Broadcast(on) => self.transponder.broadcasts = on,
        }
        Ok(())
    }
}

/// `volume` as a control can stand; one that is no number is not to reach a headset.
fn settable(volume: f32) -> Result<f32, Refusal> {
    if volume.is_finite() {
        Ok(volume.clamp(0.0, 1.0))
    } else {
        Err(Refusal::ValueOutOfRange)
    }
}
