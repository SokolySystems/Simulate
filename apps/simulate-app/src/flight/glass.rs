//! The glass flight deck of the Cessna 172 N642SP: its avionics stepped with the flight,
//! fed by the onboard sensors, and wired to the autopilot's servos.
//!
//! The avionics run on the flight's own clock, so a flight repeats with them, and rewinding
//! takes them back too. A display draws from them and sends commands, whoever holds it.

mod readings;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use sim_core::{SimInstant, TICKS_PER_SECOND, TickSpan};
use sim3x_aircraft::Installation;
use sim3x_avionics::command::Command;
use sim3x_avionics::sensed::Traffic;
use sim3x_avionics::{Refusal, Suite};
use sim3x_navdata::{Parts, Sim3xNavDb};
use sim3x_panel::CrewAction;
use tracing::debug;

use super::Flight;
use super::mode::{self, Mode};
use crate::error::AppSimError;
use crate::vehicles::FreeFlightVehicle;
use readings::Heard;

/// The avionics' step.
pub(crate) const GLASS_PERIOD: TickSpan = TickSpan::from_ticks(TICKS_PER_SECOND / 50);
/// The tails whose panel is glass.
const GLASS_TAILS: [&str; 1] = ["n642sp"];
/// How long the avionics have been on when a flight begins in the air, seconds.
const ON_BEFORE_FLIGHT_S: f64 = 900.0;

/// Where the glass flight deck is installed, and what it is given from outside.
pub(super) struct GlassBay {
    deck: Option<Box<Installation>>,
    database: Option<Arc<Sim3xNavDb>>,
    heard: Heard,
    /// The crew holds the autopilot disconnect button on the yoke.
    disconnect_held: bool,
    /// How many flight decks have been installed.
    number: u32,
}

impl GlassBay {
    pub(super) fn empty() -> Self {
        Self {
            deck: None,
            database: None,
            heard: Heard::default(),
            disconnect_held: false,
            number: 0,
        }
    }

    /// The avionics, to keep with a checkpoint.
    pub(super) fn saved(&self) -> Option<Box<Installation>> {
        self.deck.clone()
    }

    /// Returns to the avionics a checkpoint kept.
    pub(super) fn restore(&mut self, saved: Option<&Installation>) {
        self.deck = saved.cloned().map(Box::new);
    }

    fn traffic_at(&self, now: SimInstant) -> Vec<Traffic> {
        self.heard.aged(now)
    }
}

impl Flight {
    /// Whether the aircraft flown has a glass panel: a Cessna 172 under one of the
    /// [`GLASS_TAILS`].
    fn has_glass_panel(&self) -> bool {
        let Some(vehicle) = self.free_vehicle() else {
            return false;
        };
        let glass = |aircraft: &str| {
            let livery = self.liveries.active_livery(aircraft);
            livery.is_some_and(|(_, livery)| GLASS_TAILS.contains(&livery.id.as_str()))
        };
        self.page.is_none()
            && vehicle == FreeFlightVehicle::JsbsimC172
            && self.vehicle_aircraft_id(vehicle).is_some_and(glass)
    }

    /// Installs a flight deck with its power just on, or on since before the flight when
    /// that begins in the air.
    pub(super) fn power_up_glass(&mut self) {
        self.glass.deck = None;
        self.fit_glass();
    }

    /// Puts the flight deck in or takes it out as the aircraft flown has one or not.
    pub(super) fn fit_glass(&mut self) {
        let fitted = self.glass.deck.is_some();
        if fitted == self.has_glass_panel() {
            return;
        }
        if fitted {
            self.glass.deck = None;
            self.queue_servos(Default::default());
            return;
        }
        let on_for_s = if self.spawned_on_ground() {
            0.0
        } else {
            ON_BEFORE_FLIGHT_S
        };
        let suite = Suite::new(sim3x_avionics::aircraft::c172s("N642SP"));
        self.glass.deck = Some(Box::new(Installation::new(suite, on_for_s)));
        self.glass.number = self.glass.number.wrapping_add(1);
        let _embedded = self.glass_database();
    }

    /// The avionics of the glass panel; none in an aircraft without one.
    #[must_use]
    pub fn glass(&self) -> Option<&Suite> {
        Some(&self.glass.deck.as_ref()?.suite)
    }

    /// The avionics and their database, as a display needs them to draw.
    #[must_use]
    pub fn glass_in_use(&self) -> Option<(&Suite, &Sim3xNavDb)> {
        Some((self.glass()?, self.glass.database.as_deref()?))
    }

    /// Which installation of the avionics this is; a new one starts with nothing entered.
    #[must_use]
    pub const fn glass_number(&self) -> u32 {
        self.glass.number
    }

    /// Does what a display of the glass panel asks. An aircraft without one does nothing.
    ///
    /// # Errors
    ///
    /// Returns why the avionics refused; they have told the crew.
    pub fn command_glass(&mut self, command: Command) -> Result<(), Refusal> {
        let database = self.glass_database();
        let deck = self.glass.deck.as_mut();
        deck.map_or(Ok(()), |deck| {
            deck.suite.command(command, database.as_ref())
        })
    }

    /// Gives the traffic receiver the aircraft it hears now.
    pub fn hear_traffic(&mut self, traffic: Vec<Traffic>) {
        let at = self.now();
        self.glass.heard = Heard { at, traffic };
    }

    /// Does what a hand on the panel asked for, whichever panel it was.
    pub fn work_glass(&mut self, action: CrewAction) {
        match action {
            CrewAction::Command(command) => {
                if let Err(refusal) = self.command_glass(command) {
                    debug!(?refusal, "the glass panel refused a command");
                }
            }
            CrewAction::HoldDisconnect(held) => self.glass.disconnect_held = held,
        }
    }

    /// Whether the crew holds the autopilot disconnect button.
    #[cfg(test)]
    pub const fn glass_disconnect_held(&self) -> bool {
        self.glass.disconnect_held
    }

    /// The navigation database of the glass panel: the airports embedded in the program,
    /// until a fuller one has been [loaded](Self::load_glass_database).
    pub fn glass_database(&mut self) -> Arc<Sim3xNavDb> {
        if let Some(database) = &self.glass.database {
            return Arc::clone(database);
        }
        let parts = self.with_ground(Parts::default());
        let database = Arc::new(Sim3xNavDb::from_parts_that_read(parts));
        self.glass.database = Some(Arc::clone(&database));
        database
    }

    /// Uses `database` from the next step of the avionics on.
    pub fn load_glass_database(&mut self, database: Arc<Sim3xNavDb>) {
        self.glass.database = Some(database);
    }

    /// `parts` over the ground this flight flies above, which is the terrain model's and
    /// never a display's imagery.
    #[must_use]
    pub fn with_ground(&self, parts: Parts) -> Parts {
        let surface = self.surface.clone();
        parts.with_terrain(move |at| readings::ground_ft(&surface, at))
    }

    /// Advances free flight by `ticks` in whole steps of `step_s` seconds and returns how
    /// many ran, the avionics stepping between them each time they are due.
    pub(super) fn step_free(&mut self, ticks: TickSpan, step_s: f64) -> Result<u64, AppSimError> {
        self.fit_glass();
        let Some(mut deck) = self.glass.deck.take() else {
            return self.step_world(ticks, step_s);
        };
        let stepped = self.step_beside(&mut deck, ticks, step_s);
        self.glass.deck = Some(deck);
        stepped
    }

    fn step_beside(
        &mut self,
        deck: &mut Installation,
        ticks: TickSpan,
        step_s: f64,
    ) -> Result<u64, AppSimError> {
        let until = self.master_now().advanced(ticks);
        let mut steps: u64 = 0;
        loop {
            let now = self.master_now();
            let due = next_due(now);
            if due > until {
                return Ok(steps + self.step_world(until.duration_since(now), step_s)?);
            }
            steps += self.step_world(due.duration_since(now), step_s)?;
            self.step_glass(deck);
        }
    }

    /// Advances the world alone, and the sensors with it.
    fn step_world(&mut self, ticks: TickSpan, step_s: f64) -> Result<u64, AppSimError> {
        let Mode::Free { world, panel, .. } = &mut self.mode else {
            return Ok(0);
        };
        let steps = world.advance(ticks)?;
        let exposures = world.take_exposures();
        // A page's navigation camera renders its frames apart from the maps, and nothing
        // else in a page reads an optical exposure; handed on, they would only draw the
        // maps' hidden sensor slot.
        if self.page.is_none() {
            self.exposures.extend(exposures);
            for _ in 0..steps {
                self.sensors.step(step_s);
            }
        }
        if let Some(session) = world.session() {
            let block = session.block();
            mode::observe(panel, block.plant(), session.physics_time());
            let icing = block.latest_icing();
            self.weather.set_latest_icing(icing);
            self.sensors
                .set_icing_blockage(icing.pitot_blockage, icing.static_blockage);
        }
        Ok(steps)
    }
}

/// The avionics' next step after `now`. They keep to the flight's clock, whatever span a
/// frame asks for.
fn next_due(now: SimInstant) -> SimInstant {
    let since = now.duration_since(SimInstant::START).ticks_u128();
    let period = GLASS_PERIOD.ticks_u128();
    let into = u64::try_from(since % period).unwrap_or(0);
    now.advanced(TickSpan::from_ticks(TICKS_PER_SECOND / 50 - into))
}
