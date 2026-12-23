//! Doing what the pilots ask for.

use crate::command::{
    AlertCommand, AudioSwitch, CheckCommand, Command, LoadCommand, NavCommand, RadioCommand,
    Select, Setting, TunerId, VnavCommand,
};
use crate::earth::wrap_360;
use crate::navdata::NavDb;
use crate::sensed::NavGuidance;
use libm::round;

use super::Suite;
use super::alerts::Sound;
use super::flight::altimeter_for;
use super::fms::PlanCommand;
use super::nav::{NavSource, SourceKind};
use super::radios::Tuner;

impl Suite {
    /// Does `command`. What cannot be done is told as a message.
    pub fn command(&mut self, command: Command, db: &dyn NavDb) {
        let refused = match command {
            Command::Select(select) => {
                self.select(select);
                None
            }
            Command::Nav(nav) => {
                self.command_nav(nav);
                None
            }
            Command::Radio(radio) => self.command_radio(radio).err(),
            Command::Plan(plan) => self.command_plan(plan, db),
            Command::Vnav(vnav) => {
                match vnav {
                    VnavCommand::Set(profile) => self.vnav.set(profile),
                    VnavCommand::Capture => self.vnav.capture(self.flight.altitude_ft),
                    VnavCommand::Messages(on) => self.vnav.messages = on,
                }
                None
            }
            Command::Afcs(key) => {
                let mut afcs = core::mem::take(&mut self.afcs);
                let was = afcs.disconnect;
                let result = afcs.press(key, &self.situation(), &self.selections);
                if afcs.disconnect.is_some() && was.is_none() {
                    self.alerts.play(Sound::Disconnect);
                }
                self.afcs = afcs;
                result.err()
            }
            Command::Alert(alert) => {
                match alert {
                    AlertCommand::Acknowledge => {
                        self.alerts.acknowledge();
                        self.afcs.acknowledge();
                    }
                    AlertCommand::SeeMessages => self.alerts.see_messages(),
                    AlertCommand::ClearMessages => self.alerts.messages.clear(),
                }
                None
            }
            Command::Timer(timer) => {
                self.timers.command(timer);
                None
            }
            Command::Set(setting) => {
                self.set(setting);
                None
            }
            Command::Engine(engine) => {
                self.engine.command(engine, &self.aircraft);
                None
            }
            Command::Check(check) => {
                self.check(check);
                None
            }
            Command::Load(load) => {
                match load {
                    LoadCommand::Station(index, lb) => {
                        if let Some(entered) = self.load.stations_lb.get_mut(index) {
                            *entered = lb.max(0.0);
                        }
                    }
                    LoadCommand::Burn(gal) => self.load.burn_gal = gal.max(0.0),
                }
                None
            }
        };
        if let Some(reason) = refused {
            self.alerts.tell(reason, self.sensed.uptime_s);
        }
    }

    fn command_plan(&mut self, plan: PlanCommand, db: &dyn NavDb) -> Option<&'static str> {
        let here = super::fms::Here {
            at: self.sensed.gps.map(|fix| fix.at),
            variation_deg: self.flight.variation_deg,
        };
        let had_profile = self.vnav.profile.clone();
        let refused = self.fms.command(plan, here, db).err();
        // A descent to a waypoint no longer in the plan has nothing to end at.
        if let Some(profile) = had_profile {
            let flown = |ident: &str| {
                self.fms.ahead().iter().any(|p| p.point.ident == ident)
                    || self
                        .fms
                        .leg
                        .as_ref()
                        .is_some_and(|leg| leg.to.point.ident == ident)
            };
            if !flown(&profile.waypoint) {
                self.vnav.set(None);
                self.alerts.tell("VNAV Cancelled", self.sensed.uptime_s);
            }
        }
        refused
    }

    fn select(&mut self, select: Select) {
        let receiver = match self.nav.source {
            NavSource::Gps => None,
            NavSource::Vloc(receiver) => Some(usize::from(receiver)),
        };
        let selections = &mut self.selections;
        match select {
            Select::Heading(deg) => selections.set_heading(deg),
            Select::TurnHeading(clicks) => selections.turn_heading(clicks),
            Select::HeadingToCurrent => {
                if let Some(heading) = self.sensed.attitude.and_then(|a| a.heading_deg) {
                    selections.set_heading(round(heading));
                }
            }
            Select::Altitude(ft) => selections.set_altitude(ft),
            Select::TurnAltitude(clicks) => selections.turn_altitude(clicks),
            Select::AltitudeToCurrent => {
                if let Some(altitude) = self.flight.altitude_ft {
                    selections.set_altitude(round(altitude / 10.0) * 10.0);
                }
            }
            Select::Baro(inhg) => selections.set_baro(inhg),
            Select::TurnBaro(clicks) => selections.turn_baro(clicks),
            Select::BaroForField => {
                let field = self.nearest_airport.as_ref().and_then(|a| a.elevation_ft);
                if let (Some(field), Some(air)) = (field, self.sensed.air) {
                    let inhg = altimeter_for(air.pressure_alt_ft, field);
                    selections.set_baro(round(inhg * 100.0) / 100.0);
                }
            }
            Select::Course(deg) => match receiver {
                Some(receiver) => selections.set_course(receiver, deg),
                None => self.fms.obs_deg = Some(wrap_360(deg)),
            },
            Select::TurnCourse(clicks) => {
                let turned = |deg: f64| round(deg) + f64::from(clicks);
                match receiver {
                    Some(receiver) => {
                        let now = selections.course_deg.get(receiver).copied();
                        selections.set_course(receiver, turned(now.unwrap_or(360.0)));
                    }
                    None => {
                        self.fms.obs_deg = self.fms.obs_deg.map(|deg| wrap_360(turned(deg)));
                    }
                }
            }
            Select::CentreCourse => self.centre_course(receiver),
            Select::Minimums(ft) => selections.minimums_ft = ft,
            Select::ResetG => self.flight.reset_g(),
        }
    }

    /// The course to the station from where the aircraft is.
    fn centre_course(&mut self, receiver: Option<usize>) {
        let Some(receiver) = receiver else { return };
        let signal = self.sensed.nav.get(receiver).and_then(Option::as_ref);
        if let Some(NavGuidance::Vor { radial_deg }) = signal.map(|signal| signal.guidance) {
            self.selections
                .set_course(receiver, round(wrap_360(radial_deg + 180.0)));
        }
    }

    fn command_nav(&mut self, nav: NavCommand) {
        match nav {
            NavCommand::NextSource => {
                self.nav.next_source();
                while matches!(self.nav.source, NavSource::Vloc(n) if n >= self.aircraft.nav_receivers)
                {
                    self.nav.next_source();
                }
            }
            NavCommand::Source(source) => {
                self.nav.source = source;
                self.nav.switched_itself = false;
            }
            NavCommand::Bearing(pointer, source) => {
                if let Some(chosen) = self.nav.bearing_sources.get_mut(usize::from(pointer)) {
                    *chosen = source;
                }
            }
        }
    }

    fn tuner(&mut self, id: TunerId) -> Result<&mut Tuner, &'static str> {
        match id {
            TunerId::Com(n) => self.radios.com.get_mut(usize::from(n)),
            TunerId::Nav(n) => self.radios.nav.get_mut(usize::from(n)),
        }
        .ok_or("No such radio")
    }

    fn command_radio(&mut self, radio: RadioCommand) -> Result<(), &'static str> {
        let retuned = |suite: &mut Self, id: TunerId| {
            // A director following a station that is no longer tuned must not chase the
            // new one.
            if let (TunerId::Nav(n), NavSource::Vloc(selected)) = (id, suite.nav.source)
                && n == selected
                && suite.nav.cdi.kind != SourceKind::Gps
            {
                suite.afcs.retuned();
            }
        };
        match radio {
            RadioCommand::Swap(id) => {
                self.tuner(id)?.swap();
                retuned(self, id);
            }
            RadioCommand::Standby(id, khz) => {
                if !self.tuner(id)?.set_standby(khz) {
                    return Err("Frequency out of range");
                }
            }
            RadioCommand::Active(id, khz) => {
                let tuner = self.tuner(id)?;
                if !tuner.set_standby(khz) {
                    return Err("Frequency out of range");
                }
                tuner.swap();
                retuned(self, id);
            }
            RadioCommand::Monitor(id, on) => self.tuner(id)?.monitoring = on,
            RadioCommand::Volume(id, volume) => {
                self.tuner(id)?.volume = volume.clamp(0.0, 1.0);
            }
            RadioCommand::Squelch(id, open) => self.tuner(id)?.squelch_open = open,
            other => self.command_audio(other),
        }
        Ok(())
    }

    fn command_audio(&mut self, radio: RadioCommand) {
        let audio = &mut self.radios.audio;
        let transponder = &mut self.radios.transponder;
        match radio {
            RadioCommand::Hear(TunerId::Com(n), on) => {
                if let Some(heard) = audio.com_heard.get_mut(usize::from(n)) {
                    *heard = on;
                }
            }
            RadioCommand::Hear(TunerId::Nav(n), on) => {
                if let Some(heard) = audio.nav_heard.get_mut(usize::from(n)) {
                    *heard = on;
                }
            }
            RadioCommand::Microphone(n) if n < 2 => {
                audio.mic = n;
                if let Some(heard) = audio.com_heard.get_mut(usize::from(n)) {
                    *heard = true;
                }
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
                if let Some(level) = audio.intercom_volume.get_mut(usize::from(who)) {
                    *level = volume.clamp(0.0, 1.0);
                }
            }
            RadioCommand::Code(code) => {
                transponder.set_code(code);
            }
            RadioCommand::VisualCode => transponder.toggle_vfr(),
            RadioCommand::Transponder(mode) => transponder.mode = mode,
            RadioCommand::Ident => transponder.ident(),
            RadioCommand::FlightId(id) => transponder.flight_id = id,
            RadioCommand::Broadcast(on) => transponder.broadcasts = on,
            _ => {}
        }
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

    fn check(&mut self, check: CheckCommand) {
        match check {
            CheckCommand::Item(list, item, done) => {
                if let Some(tick) = self.checked.get_mut(list).and_then(|l| l.get_mut(item)) {
                    *tick = done;
                }
            }
            CheckCommand::ResetList(list) => {
                if let Some(list) = self.checked.get_mut(list) {
                    list.fill(false);
                }
            }
            CheckCommand::ResetAll => {
                for list in &mut self.checked {
                    list.fill(false);
                }
            }
        }
    }
}
