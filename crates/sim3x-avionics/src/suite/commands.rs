//! Doing what the pilots ask for.
//!
//! A command is done whole or refused whole: a refused one changes nothing but the message
//! that says why. What the command changed is worked into the guidance at once, so the next
//! command finds it, however soon it comes.

use crate::command::{
    AlertCommand, AudioSwitch, CheckCommand, Command, LoadCommand, NavCommand, RadioCommand,
    Select, Setting, TunerId, VnavCommand,
};
use crate::earth::wrap_360;
use crate::navdata::{FixRole, NavDb, ProcedureKind};
use crate::refusal::Refusal;
use crate::sensed::NavGuidance;
use libm::round;

use super::Suite;
use super::afcs::AfcsKey;
use super::alerts::Sound;
use super::flight::altimeter_for;
use super::fms::{PlanCommand, PointOrigin};
use super::nav::{NavSource, SourceKind};
use super::radios::{TransponderMode, Tuner};

/// `value`, if it is a number at all: a command may come over a network.
fn number(value: f64) -> Result<f64, Refusal> {
    value
        .is_finite()
        .then_some(value)
        .ok_or(Refusal::ValueOutOfRange)
}

impl Suite {
    /// Does `command`.
    ///
    /// # Errors
    ///
    /// Returns why it was refused. The crew is told too, and nothing else has changed.
    pub fn command(&mut self, command: Command, db: &dyn NavDb) -> Result<(), Refusal> {
        let steers = matches!(
            command,
            Command::Select(Select::Course(_) | Select::TurnCourse(_) | Select::CentreCourse)
                | Command::Nav(_)
                | Command::Plan(_)
                | Command::Vnav(_)
        );
        let done = self.act(command, db);
        match done {
            Ok(()) if steers => self.navigate(),
            Ok(()) => {}
            Err(refusal) => {
                if let Some(message) = refusal.message() {
                    self.alerts.tell(message, self.sensed.uptime_s);
                }
            }
        }
        done
    }

    fn act(&mut self, command: Command, db: &dyn NavDb) -> Result<(), Refusal> {
        match command {
            Command::Select(select) => return self.select(select),
            Command::Nav(nav) => return self.command_nav(nav),
            Command::Radio(radio) => return self.command_radio(radio),
            Command::Plan(plan) => return self.command_plan(plan, db),
            Command::Afcs(key) => return self.press(key),
            Command::Check(check) => return self.check(check),
            Command::Load(load) => return self.command_load(load),
            Command::Vnav(vnav) => return self.command_vnav(vnav),
            Command::Alert(AlertCommand::Acknowledge) => {
                self.alerts.acknowledge();
                self.afcs.acknowledge();
            }
            Command::Alert(AlertCommand::SeeMessages) => self.alerts.see_messages(),
            Command::Alert(AlertCommand::ClearMessages) => self.alerts.messages.clear(),
            Command::Alert(AlertCommand::SilenceTerrain) => {
                self.hazards.terrain_silenced = self.hazards.terrain.is_some();
            }
            Command::Alert(AlertCommand::SilenceTraffic) => {
                self.hazards.traffic_silenced = self.hazards.traffic_alert().is_some();
            }
            Command::Timer(timer) => self.timers.command(timer),
            Command::Set(setting) => self.set(setting),
            Command::Engine(engine) => self.engine.command(engine, &self.aircraft),
        }
        Ok(())
    }

    /// Whether the director would do something with `key` now.
    #[must_use]
    pub fn would_take(&self, key: AfcsKey) -> bool {
        self.afcs.clone().press(key, &self.situation()).is_ok()
    }

    /// Presses a key on a copy of the director, which is kept if the key did something.
    fn press(&mut self, key: AfcsKey) -> Result<(), Refusal> {
        let mut afcs = self.afcs.clone();
        afcs.press(key, &self.situation())?;
        if afcs.disconnect.is_some() && self.afcs.disconnect.is_none() {
            self.alerts.play(Sound::Disconnect);
        }
        self.afcs = afcs;
        if key == AfcsKey::TakeoffGoAround && !self.sensed.on_ground {
            self.go_missed();
        }
        Ok(())
    }

    /// Going around on an approach with guidance starts its missed approach.
    fn go_missed(&mut self) {
        let mut fms = self.fms.clone();
        let origin = PointOrigin::Procedure(ProcedureKind::Approach);
        // Not on the missed approach itself, nor on the way to an approach only loaded.
        let on_approach = fms
            .leg
            .as_ref()
            .is_some_and(|leg| leg.to.origin == origin && leg.to.role != FixRole::Missed);
        let steers = self.nav.cdi.right.is_some();
        if on_approach && steers && fms.fly_missed(self.here().at).is_ok() {
            self.fms = fms;
            self.navigate();
        }
    }

    fn here(&self) -> super::fms::Here {
        super::fms::Here {
            at: self.sensed.gps.map(|fix| fix.at),
            variation_deg: self.flight.variation_deg,
        }
    }

    /// Changes a copy of the plan, which is kept if all of it could be done.
    fn command_plan(&mut self, plan: PlanCommand, db: &dyn NavDb) -> Result<(), Refusal> {
        let here = self.here();
        let mut fms = self.fms.clone();
        fms.command(plan, here, db)?;
        self.fms = fms;
        // A descent to a waypoint no longer in the plan has nothing to end at.
        let flown = |ident: &str| {
            let leg_end = self.fms.leg.as_ref().map(|leg| &leg.to);
            let mut ahead = self.fms.ahead().iter().chain(leg_end);
            ahead.any(|p| p.point.ident == ident)
        };
        let profile = self.vnav.profile.as_ref();
        if profile.is_some_and(|profile| !flown(&profile.waypoint)) {
            self.vnav.set(None);
            self.alerts.tell("VNAV Cancelled", self.sensed.uptime_s);
        }
        Ok(())
    }

    fn command_vnav(&mut self, vnav: VnavCommand) -> Result<(), Refusal> {
        match vnav {
            VnavCommand::Set(Some(profile)) => {
                number(profile.rate_fpm + profile.altitude_ft + profile.before_nm)?;
                self.vnav.set(Some(profile));
            }
            VnavCommand::Set(None) => self.vnav.set(None),
            VnavCommand::Capture => {
                if !self.vnav.capture(self.flight.altitude_ft) {
                    return Err(Refusal::NoVerticalProfile);
                }
            }
            VnavCommand::Messages(on) => self.vnav.messages = on,
        }
        Ok(())
    }

    fn command_load(&mut self, load: LoadCommand) -> Result<(), Refusal> {
        match load {
            LoadCommand::Station(index, lb) => {
                let lb = number(lb)?.max(0.0);
                let station = self.load.stations_lb.get_mut(index);
                *station.ok_or(Refusal::NoSuchItem)? = lb;
            }
            LoadCommand::Burn(gal) => self.load.burn_gal = number(gal)?.max(0.0),
        }
        Ok(())
    }

    fn select(&mut self, select: Select) -> Result<(), Refusal> {
        let measured = Refusal::NothingMeasured;
        let selections = &mut self.selections;
        match select {
            Select::Heading(deg) => selections.set_heading(number(deg)?),
            Select::TurnHeading(clicks) => selections.turn_heading(clicks),
            Select::HeadingToCurrent => {
                let heading = self.sensed.attitude.and_then(|a| a.heading_deg);
                selections.set_heading(round(heading.ok_or(measured)?));
            }
            Select::Altitude(ft) => selections.set_altitude(number(ft)?),
            Select::TurnAltitude(clicks) => selections.turn_altitude(clicks),
            Select::AltitudeToCurrent => {
                let altitude = self.flight.altitude_ft.ok_or(measured)?;
                selections.set_altitude(round(altitude / 10.0) * 10.0);
            }
            Select::Baro(inhg) => selections.set_baro(number(inhg)?),
            Select::TurnBaro(clicks) => selections.turn_baro(clicks),
            Select::BaroForField => {
                let field = self.nearest_airport.as_ref().and_then(|a| a.elevation_ft);
                let (field, air) = field.zip(self.sensed.air).ok_or(measured)?;
                let inhg = altimeter_for(air.pressure_alt_ft, field);
                selections.set_baro(round(inhg * 100.0) / 100.0);
            }
            Select::Course(deg) => match self.nav.source {
                NavSource::Vloc(receiver) => {
                    selections.set_course(usize::from(receiver), number(deg)?);
                }
                NavSource::Gps => self.fms.obs_deg = Some(wrap_360(number(deg)?)),
            },
            Select::TurnCourse(clicks) => return self.turn_course(clicks),
            Select::CentreCourse => return self.centre_course(),
            Select::Minimums(ft) => {
                selections.minimums_ft = ft.map(number).transpose()?;
            }
            Select::ResetG => self.flight.reset_g(),
        }
        Ok(())
    }

    fn turn_course(&mut self, clicks: i32) -> Result<(), Refusal> {
        let turned = |deg: f64| round(deg) + f64::from(clicks);
        match self.nav.source {
            NavSource::Vloc(receiver) => {
                let receiver = usize::from(receiver);
                let now = self.selections.course_deg.get(receiver).copied();
                let now = now.ok_or(Refusal::NoSuchRadio)?;
                self.selections.set_course(receiver, turned(now));
            }
            // The course of a leg is the plan's until the pilot holds one through its end.
            NavSource::Gps => {
                let held = self.fms.obs_deg.ok_or(Refusal::NoReference)?;
                self.fms.obs_deg = Some(wrap_360(turned(held)));
            }
        }
        Ok(())
    }

    /// The course to the station from where the aircraft is.
    fn centre_course(&mut self) -> Result<(), Refusal> {
        let NavSource::Vloc(receiver) = self.nav.source else {
            return Err(Refusal::NoReference);
        };
        let receiver = usize::from(receiver);
        let signal = self.sensed.nav.get(receiver).and_then(Option::as_ref);
        let Some(NavGuidance::Vor { radial_deg }) = signal.map(|signal| signal.guidance) else {
            return Err(Refusal::NothingMeasured);
        };
        let course = round(wrap_360(radial_deg + 180.0));
        self.selections.set_course(receiver, course);
        Ok(())
    }

    fn command_nav(&mut self, nav: NavCommand) -> Result<(), Refusal> {
        let fitted = self.aircraft.nav_receivers;
        let before = self.nav.source;
        match nav {
            NavCommand::NextSource => {
                self.nav.next_source();
                while matches!(self.nav.source, NavSource::Vloc(n) if n >= fitted) {
                    self.nav.next_source();
                }
            }
            NavCommand::Source(NavSource::Vloc(n)) if n >= fitted => {
                return Err(Refusal::NoSuchRadio);
            }
            NavCommand::Source(source) => {
                self.nav.source = source;
                self.nav.switched_itself = false;
            }
            NavCommand::Bearing(pointer, source) => {
                let chosen = self.nav.bearing_sources.get_mut(usize::from(pointer));
                *chosen.ok_or(Refusal::NoSuchItem)? = source;
            }
        }
        if self.nav.source != before {
            self.source_changed();
        }
        Ok(())
    }

    /// The director must not go on along a course that is no longer the one shown.
    fn source_changed(&mut self) {
        let mut afcs = self.afcs.clone();
        afcs.source_changed(&self.situation());
        self.afcs = afcs;
    }

    fn tuner(&mut self, id: TunerId) -> Result<&mut Tuner, Refusal> {
        match id {
            TunerId::Com(n) => self.radios.com.get_mut(usize::from(n)),
            TunerId::Nav(n) => self.radios.nav.get_mut(usize::from(n)),
        }
        .ok_or(Refusal::NoSuchRadio)
    }

    fn retuned(&mut self, id: TunerId) {
        if let (TunerId::Nav(n), NavSource::Vloc(selected)) = (id, self.nav.source)
            && n == selected
            && self.nav.cdi.kind != SourceKind::Gps
        {
            self.source_changed();
        }
    }

    fn command_radio(&mut self, radio: RadioCommand) -> Result<(), Refusal> {
        match radio {
            RadioCommand::Swap(id) => {
                self.tuner(id)?.swap();
                self.retuned(id);
            }
            RadioCommand::Standby(id, khz) => self.tuner(id)?.set_standby(khz)?,
            RadioCommand::Active(id, khz) => {
                let tuner = self.tuner(id)?;
                tuner.set_standby(khz)?;
                tuner.swap();
                self.retuned(id);
            }
            RadioCommand::Monitor(id, on) => self.tuner(id)?.monitoring = on,
            RadioCommand::Volume(id, volume) => {
                self.tuner(id)?.volume = volume.clamp(0.0, 1.0);
            }
            RadioCommand::Squelch(id, open) => self.tuner(id)?.squelch_open = open,
            RadioCommand::Code(code) => self.radios.transponder.set_code(code)?,
            RadioCommand::VisualCode => self.radios.transponder.toggle_vfr(),
            RadioCommand::Transponder(mode) => self.radios.transponder.mode = mode,
            RadioCommand::Ident => {
                if self.radios.transponder.mode == TransponderMode::Standby {
                    return Err(Refusal::KeyInhibited);
                }
                self.radios.transponder.ident();
            }
            RadioCommand::FlightId(id) => self.radios.transponder.flight_id = id,
            RadioCommand::Broadcast(on) => self.radios.transponder.broadcasts = on,
            RadioCommand::Hear(..)
            | RadioCommand::Microphone(_)
            | RadioCommand::Audio(_)
            | RadioCommand::Intercom(..) => return self.command_audio(radio),
        }
        Ok(())
    }

    fn command_audio(&mut self, radio: RadioCommand) -> Result<(), Refusal> {
        let audio = &mut self.radios.audio;
        match radio {
            RadioCommand::Hear(TunerId::Com(n), on) => {
                let heard = audio.com_heard.get_mut(usize::from(n));
                *heard.ok_or(Refusal::NoSuchRadio)? = on;
            }
            RadioCommand::Hear(TunerId::Nav(n), on) => {
                let heard = audio.nav_heard.get_mut(usize::from(n));
                *heard.ok_or(Refusal::NoSuchRadio)? = on;
            }
            RadioCommand::Microphone(n) => {
                let heard = audio.com_heard.get_mut(usize::from(n));
                *heard.ok_or(Refusal::NoSuchRadio)? = true;
                audio.mic = n;
            }
            RadioCommand::Audio(switch) => {
                let on = match switch {
                    AudioSwitch::Speaker => &mut audio.speaker,
                    AudioSwitch::Marker => &mut audio.marker_heard,
                    AudioSwitch::MarkerHigh => &mut audio.marker_high,
                    AudioSwitch::Passengers => &mut audio.passengers_joined,
                    AudioSwitch::Copilot => &mut audio.copilot_joined,
                    AudioSwitch::Music => &mut audio.music_muted,
                    AudioSwitch::AutoSquelch => &mut audio.auto_squelch,
                };
                *on = !*on;
            }
            RadioCommand::Intercom(who, volume) => {
                let level = audio.intercom_volume.get_mut(usize::from(who));
                *level.ok_or(Refusal::NoSuchItem)? = volume.clamp(0.0, 1.0);
            }
            _ => return Err(Refusal::NoSuchItem),
        }
        Ok(())
    }

    fn set(&mut self, setting: Setting) {
        let settings = &mut self.settings;
        match setting {
            Setting::Units(units) => settings.units = units,
            Setting::Pfd(pfd) => settings.pfd = pfd,
            Setting::Display(display) => settings.display = display,
            Setting::Sound(sound) => settings.sound = sound,
            Setting::Time(time) => settings.time = time,
            Setting::Alarms(alarms) => settings.alarms = alarms,
            Setting::DataBar(bar) => settings.data_bar = bar,
            Setting::Map(map) => settings.map = map,
            Setting::Hazards(hazards) => settings.hazards = hazards,
            Setting::Info(fields) => settings.info_fields = fields,
        }
    }

    fn check(&mut self, check: CheckCommand) -> Result<(), Refusal> {
        match check {
            CheckCommand::Item(list, item, done) => {
                let tick = self.checked.get_mut(list).and_then(|l| l.get_mut(item));
                *tick.ok_or(Refusal::NoSuchItem)? = done;
            }
            CheckCommand::ResetList(list) => {
                let list = self.checked.get_mut(list);
                list.ok_or(Refusal::NoSuchItem)?.fill(false);
            }
            CheckCommand::ResetAll => {
                for list in &mut self.checked {
                    list.fill(false);
                }
            }
        }
        Ok(())
    }
}
