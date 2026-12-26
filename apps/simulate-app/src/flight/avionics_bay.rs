//! Where avionics are installed in the aircraft flown: who equips it, the set that has
//! power, and its steps between those of the aircraft.
//!
//! The avionics run on the flight's own clock, so a flight repeats with them, and rewinding
//! takes them back too. In an aircraft that nobody equips the flight steps as if there were
//! no such place.

mod desk;
mod readings;
#[cfg(test)]
mod tests;
mod used;

use std::fmt;
use std::rc::Rc;

use sim_avionics_bay::{
    Ground, HeardTraffic, InstalledAvionics, PowerOn, ServoDemand, Tail, Units, Untold,
};
use sim_core::{SimInstant, TickSpan};
use sim_navaids::RunwayInUse;
use tracing::{info, warn};

use super::Flight;
use super::mode::Mode;
use crate::equipment::Makers;
use crate::error::AppSimError;
use crate::sensor_bus::{SensorRealism, UnitErrors};
pub(super) use desk::Desk;
use readings::Heard;

/// How long the avionics have been on when a flight begins in the air, seconds.
const ON_BEFORE_FLIGHT_S: f64 = 900.0;

/// Who installs avionics, what is installed, and what it hears.
#[derive(Default)]
pub(super) struct AvionicsBay {
    makers: Makers,
    fitted: Option<Fitted>,
    heard: Heard,
    /// The runway end the tower lands aircraft on.
    runway: Option<RunwayInUse>,
    /// How many sets have been switched on.
    count: u32,
}

/// Which set of avionics is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnitId {
    /// Its maker, by the order in which they were given.
    pub(crate) maker: usize,
    /// Which one it is of all that have been switched on.
    pub(crate) number: u32,
}

/// A startup request belongs to the powered set, including when restoring a checkpoint.
#[derive(Clone, Copy)]
enum Handover {
    Starting,
    Requested,
    Answer(bool),
    Ready,
}

/// A set of avionics in its aircraft. A clone goes on from the same moment as the set
/// itself.
pub(super) struct Fitted {
    id: UnitId,
    handover: Handover,
    livery: String,
    avionics: Box<dyn InstalledAvionics>,
    /// What their second and further units of each sensor err by.
    further: Vec<UnitErrors>,
    /// The keys and knobs they brought, if they have any.
    desk: Option<Desk>,
}

impl Clone for Fitted {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            handover: self.handover,
            livery: self.livery.clone(),
            avionics: self.avionics.copy(),
            further: self.further.clone(),
            desk: self.desk.clone(),
        }
    }
}

impl fmt::Debug for Fitted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fitted")
            .field("id", &self.id)
            .field("livery", &self.livery)
            .finish_non_exhaustive()
    }
}

impl AvionicsBay {
    /// The avionics, to keep with a checkpoint.
    pub(super) fn saved(&self) -> Option<Fitted> {
        self.fitted.clone()
    }

    /// Returns to the avionics a checkpoint kept. A copy goes on for the set it was made of;
    /// a set that the checkpoint does not have loses its power.
    pub(super) fn restore(&mut self, saved: Option<&Fitted>) {
        let id = |fitted: &Fitted| fitted.id;
        if self.fitted.as_ref().map(id) != saved.map(id) {
            self.switch_off();
        }
        self.fitted = saved.cloned();
    }

    /// The keys and knobs of the avionics installed; none of a set that brought none.
    pub(super) fn desk(&self) -> Option<&Desk> {
        self.fitted.as_ref()?.desk.as_ref()
    }

    /// Which set the keys and knobs of [`desk`](Self::desk) belong to.
    pub(super) fn desk_of(&self) -> Option<UnitId> {
        let fitted = self.fitted.as_ref()?;
        fitted.desk.is_some().then_some(fitted.id)
    }

    /// The keys and knobs of the avionics installed, to work them.
    pub(super) fn desk_mut(&mut self) -> Option<&mut Desk> {
        self.fitted.as_mut()?.desk.as_mut()
    }

    fn switch_off(&mut self) {
        if let Some(mut fitted) = self.fitted.take() {
            fitted.avionics.switch_off();
        }
    }
}

impl Flight {
    /// Has `makers` equip the aircraft they fit; the first that fits one has it. The flight
    /// begins again if the aircraft flown gets avionics by that, so they are in it from its
    /// start.
    pub(crate) fn equip(&mut self, makers: Makers) -> Result<(), AppSimError> {
        self.bay.switch_off();
        self.ask_nothing();
        self.bay.makers = makers;
        if self.wanted_avionics().is_some() {
            self.begin_flight()
        } else {
            Ok(())
        }
    }

    /// The avionics of the aircraft flown; none in one that nobody equips.
    #[must_use]
    pub(crate) fn avionics(&self) -> Option<&dyn InstalledAvionics> {
        Some(self.bay.fitted.as_ref()?.avionics.as_ref())
    }

    /// The signals the avionics installed read of the aircraft's systems that the
    /// aircraft does not tell as they want them, each with the reason: no signal of that
    /// name, another unit, other states. Each reads as nothing for the whole flight, as a
    /// sensor without power does, so a misspelt name shows here and nowhere else. An
    /// aircraft without systems tells none of them.
    #[must_use]
    pub(crate) fn untold_signals(&self) -> Vec<Untold> {
        let wanted = self.avionics().and_then(InstalledAvionics::wanted);
        wanted.map_or_else(Vec::new, |wanted| wanted.untold().to_vec())
    }

    /// What the avionics installed ask of the aircraft's systems by name that the aircraft
    /// does not take as they give it, each with the reason. None of it is ever asked.
    #[must_use]
    pub(crate) fn untaken_asks(&self) -> Vec<Untold> {
        let asks = self.avionics().and_then(InstalledAvionics::asks);
        asks.map_or_else(Vec::new, |asks| asks.untaken().to_vec())
    }

    /// The avionics of the aircraft flown, to work them.
    pub(crate) fn avionics_mut(&mut self) -> Option<&mut dyn InstalledAvionics> {
        Some(self.bay.fitted.as_mut()?.avionics.as_mut())
    }

    /// Holds the push-to-talk key of the avionics installed, if there are any, or lets go of it.
    pub(crate) fn hold_talk_key(&mut self, held: bool) {
        if let Some(avionics) = self.avionics_mut() {
            avionics.hold_talk_key(held);
        }
    }

    /// Requests engagement or collects the answer to a startup request once available.
    pub(crate) fn panel_autopilot(&mut self, request: bool) -> Option<bool> {
        let fitted = self.bay.fitted.as_mut()?;
        match fitted.handover {
            Handover::Starting if request => fitted.handover = Handover::Requested,
            Handover::Answer(engaged) => {
                fitted.handover = Handover::Ready;
                return Some(engaged);
            }
            Handover::Ready if request => return Some(fitted.avionics.take_autopilot()),
            _ => {}
        }
        None
    }

    /// Whether the avionics installed have servos to fly the aircraft by.
    #[must_use]
    pub(crate) fn avionics_can_fly(&self) -> bool {
        self.bay.fitted.is_some() && self.servo_report().is_some()
    }

    /// Which set of avionics is installed; a set just switched on is another one.
    #[must_use]
    pub(crate) fn avionics_id(&self) -> Option<UnitId> {
        Some(self.bay.fitted.as_ref()?.id)
    }

    /// Gives the traffic receiver the aircraft it hears now.
    pub(crate) fn hear_traffic(&mut self, traffic: Vec<HeardTraffic>) {
        let at = self.now();
        self.bay.heard = Heard { at, traffic };
    }

    /// Has the tower land aircraft on `runway` from now on, which decides the end of a
    /// runway whose landing system the avionics hear; without one the wind decides.
    pub(crate) fn land_on(&mut self, runway: Option<RunwayInUse>) {
        self.bay.runway = runway;
    }

    /// Takes the power from the avionics for good, as the program ends.
    pub(crate) fn switch_avionics_off(&mut self) {
        self.bay.switch_off();
    }

    /// Switches the avionics of a flight that begins on: just now, or since long before when
    /// it begins in the air.
    pub(super) fn power_up_avionics(&mut self) {
        self.bay.switch_off();
        self.fit_avionics();
    }

    /// The aircraft flown, if a pilot flies it here.
    fn tail(&self) -> Option<Tail<'_>> {
        let vehicle = self.free_vehicle().filter(|vehicle| vehicle.hand_flown())?;
        if self.page.is_some() {
            return None;
        }
        self.tail_for(self.vehicle_aircraft_id(vehicle)?)
    }

    /// Shared by systems during spawning and avionics on the active flight.
    pub(super) fn tail_for<'a>(&'a self, aircraft: &'a str) -> Option<Tail<'a>> {
        let (_, livery) = self.liveries.active_livery(aircraft)?;
        Some(Tail {
            aircraft,
            livery: &livery.id,
            registration: &livery.tail_code,
        })
    }

    /// The maker that equips the aircraft flown, by its number, and the aircraft.
    fn wanted_avionics(&self) -> Option<(usize, Tail<'_>)> {
        let tail = self.tail()?;
        let maker = self.bay.makers.iter().position(|m| m.fits(&tail))?;
        Some((maker, tail))
    }

    /// Puts avionics in or takes them out as the aircraft flown, whose livery can change in
    /// flight, has them or not.
    fn fit_avionics(&mut self) {
        let wanted = self.wanted_avionics();
        let fitted = self.bay.fitted.as_ref();
        if wanted.map(|(maker, tail)| (maker, tail.livery))
            == fitted.map(|fitted| (fitted.id.maker, fitted.livery.as_str()))
        {
            return;
        }
        let number = self.bay.count.wrapping_add(1);
        let fitting = wanted.and_then(|(maker, tail)| {
            let id = UnitId { maker, number };
            let maker = Rc::clone(self.bay.makers.get(maker)?);
            Some((id, tail.livery.to_owned(), maker))
        });
        let had_some = fitted.is_some();
        // The set taken out leaves its maker what the next one remembers.
        self.bay.switch_off();
        if had_some && !self.ask_nothing() {
            self.queue_servos(ServoDemand::default(), TickSpan::from_ticks(1));
        }
        let Some((id, livery, maker)) = fitting else {
            return;
        };
        let Some(tail) = self.tail() else {
            return;
        };
        let desk = self.desk_for(&maker.controls(&tail));
        let power = self.power(desk.as_ref());
        let avionics = maker.switch_on(&tail, power);
        info!(
            livery,
            number, "switched on the avionics installed in the aircraft"
        );
        let realism = self.sensors.realism();
        self.bay.count = number;
        self.bay.fitted = Some(Fitted {
            id,
            livery,
            handover: Handover::Starting,
            further: further_units(&avionics.units(), realism),
            avionics,
            desk,
        });
        for untold in self.untold_signals() {
            warn!(%untold, "the avionics will read nothing of a signal they want");
        }
        for untaken in self.untaken_asks() {
            warn!(%untaken, "the avionics will never ask for something they want to");
        }
    }

    fn power(&self, desk: Option<&Desk>) -> PowerOn {
        let surface = self.surface.clone();
        PowerOn {
            on_for_s: if self.spawned_on_ground() {
                0.0
            } else {
                ON_BEFORE_FLIGHT_S
            },
            ground: Ground::new(move |place| surface.orthometric_ground_m(place)),
            signals: match desk {
                Some(desk) => self
                    .told_names()
                    .iter()
                    .chain(desk.signals())
                    .cloned()
                    .collect(),
                None => self.told_names(),
            },
            takes: self.taken_names(),
        }
    }

    /// Advances free flight by `ticks` in whole steps of `step_s` seconds and returns how
    /// many ran, the avionics stepping between them each time they are due.
    pub(super) fn step_equipped(
        &mut self,
        ticks: TickSpan,
        step_s: f64,
    ) -> Result<u64, AppSimError> {
        self.fit_avionics();
        self.follow_desk();
        let Some(mut fitted) = self.bay.fitted.take() else {
            return self.step_world(ticks, step_s);
        };
        let stepped = self.step_beside(&mut fitted, ticks, step_s);
        self.bay.fitted = Some(fitted);
        stepped
    }

    fn step_beside(
        &mut self,
        fitted: &mut Fitted,
        ticks: TickSpan,
        step_s: f64,
    ) -> Result<u64, AppSimError> {
        let period = fitted.avionics.period();
        let until = self.master_now().advanced(ticks);
        let mut steps: u64 = 0;
        loop {
            let now = self.master_now();
            let due = next_due(now, period);
            if due > until {
                return Ok(steps + self.step_world(until.duration_since(now), step_s)?);
            }
            steps += self.step_world(due.duration_since(now), step_s)?;
            self.step_avionics(fitted, period);
        }
    }

    /// Passes on what the avionics ask, from the aircraft's next step on. In an aircraft
    /// with systems all of it goes to them and to nobody else: `asks`, by the place of each
    /// thing they take, and `servos`. In one without, the servos do as asked for the `span`
    /// until the avionics ask again.
    pub(super) fn pass_on(&mut self, servos: ServoDemand, asks: &[Option<f64>], span: TickSpan) {
        let block = self.plant_block_mut();
        let taken = block.is_some_and(|block| block.ask_systems(asks, Some(servos)));
        if !taken {
            self.queue_servos(servos, span);
        }
    }

    /// Nobody asks anything of the aircraft's systems from their next step on, as while no
    /// avionics are installed. `false` in an aircraft without systems.
    fn ask_nothing(&mut self) -> bool {
        let block = self.plant_block_mut();
        block.is_some_and(|block| block.ask_systems(&[], None))
    }

    /// Has the aircraft's servos do as `asked` from its next step on, for the `span` until
    /// the avionics ask again.
    fn queue_servos(&self, asked: ServoDemand, span: TickSpan) {
        if let Mode::Free { world, .. } = &self.mode
            && let Some(session) = world.session()
        {
            session.block().queue_servos(asked, span);
        }
    }
}

/// The errors of every unit after the first of a set that has `units`: the first ones have
/// those of the aircraft's own sensors.
fn further_units(units: &Units, realism: SensorRealism) -> Vec<UnitErrors> {
    let most = units.receivers.max(units.attitudes).max(units.air);
    (1..most)
        .map(|number| UnitErrors::of_unit(number, realism))
        .collect()
}

/// The next step after `now` of avionics that step every `period`. They keep to the
/// flight's clock, whatever span a frame asks for.
fn next_due(now: SimInstant, period: TickSpan) -> SimInstant {
    let since = now.duration_since(SimInstant::START).ticks_u128();
    let every = period.ticks_u128().max(1);
    now.advanced(TickSpan::from_ticks_u128(every - since % every))
}
