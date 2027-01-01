//! Any aircraft on the bench, and the cockpit of one that has systems.

use sim_aircraft_systems::Standing;
use sim_avionics_bay::{Fault, Untold};
use sim_core::{ControlWork, CrewAction};

use super::{AIRCRAFT, Bench, BenchError};
use crate::vehicles::FreeFlightVehicle;

/// The aircraft the simulator comes with that a pilot flies by hand.
const BUILT_IN: [FreeFlightVehicle; 5] = [
    FreeFlightVehicle::JsbsimC172,
    FreeFlightVehicle::JsbsimC172p,
    FreeFlightVehicle::JsbsimP38g,
    FreeFlightVehicle::JsbsimWp3d,
    FreeFlightVehicle::JsbsimLongitude,
];

impl Bench {
    /// Begins a flight on the aircraft whose package has the id `aircraft`: one the
    /// simulator comes with, or one from a folder of packages. It has the systems that a
    /// maker of the equipment builds for it, and the avionics of a maker that it fits.
    ///
    /// # Errors
    ///
    /// Returns that there is no such aircraft, or why the flight could not begin: systems
    /// that cannot be flown refuse it, with the reason.
    pub fn take_aircraft(&mut self, aircraft: &str) -> Result<(), BenchError> {
        self.flight
            .liveries_mut()
            .ensure_external_loaded(aircraft)?;
        let liveries = self.flight.liveries();
        let brought = liveries
            .external_slot_by_id(aircraft)
            .map(FreeFlightVehicle::External);
        let vehicle = BUILT_IN
            .into_iter()
            .find(|vehicle| vehicle.aircraft_id() == Some(aircraft))
            .or(brought)
            .ok_or_else(|| BenchError::NoAircraft {
                id: aircraft.to_owned(),
            })?;
        Ok(self.flight.select_vehicle(vehicle)?)
    }

    /// The id of the package of the aircraft on the bench.
    #[must_use]
    pub fn aircraft(&self) -> &str {
        let flown = self.flight.free_vehicle();
        flown
            .and_then(|vehicle| self.flight.vehicle_aircraft_id(vehicle))
            .unwrap_or(AIRCRAFT)
    }

    /// Returns the same actuator, indicator and light positions that a frame
    /// drawn at this bench instant would use. Reading it does not step the plant.
    #[must_use]
    pub fn display_articulation(&self) -> sim_core::AirframeArticulation {
        self.flight.display_articulation()
    }

    /// Has the crew work the control called `control` in the cockpit of the aircraft, from
    /// the aircraft's next step on: a hand moves it, opens or shuts its guard, or lets it
    /// go. The cockpit answers as the control allows, so a move that a shut guard keeps it
    /// from does nothing. Returns `false` when the aircraft has no control of that name.
    ///
    /// They are the controls of its systems and those its avionics bring. A 172S that no
    /// maker gives systems has the switches of its buses, `elec.battery`, `elec.alternator`
    /// and `elec.avionics`, each `off` at its first detent and `on` at its second.
    pub fn work(&mut self, control: &str, work: ControlWork) -> bool {
        let Some(id) = self.flight.control_called(control) else {
            return false;
        };
        self.flight.work(CrewAction::WorkControl {
            panel_id: id.panel,
            control_id: id.control,
            work,
        })
    }

    /// Where the control called `control` stands, with everything the crew did up to the
    /// aircraft's last step carried out. `None` when the aircraft has no control of that
    /// name.
    #[must_use]
    pub fn standing(&self, control: &str) -> Option<Standing> {
        let id = self.flight.control_called(control)?;
        self.flight.standing(id)
    }

    /// What the systems of the aircraft tell under `name`, as their last step left it; for
    /// a state, its place among the states the signal names. `None` when the aircraft has
    /// no systems, for a name they do not tell, and where there is nothing to tell.
    #[must_use]
    pub fn signal(&self, name: &str) -> Option<f64> {
        self.flight.signal(name)
    }

    /// The signals the avionics installed read of the aircraft's systems that the
    /// aircraft does not tell as they want them, each with the reason: no signal of that
    /// name, another unit, other states. Each reads as nothing for the whole flight, so
    /// this is where a misspelt name shows. Empty without avionics; in an aircraft without
    /// systems it is every signal they read.
    #[must_use]
    pub fn untold_signals(&self) -> Vec<Untold> {
        self.flight.untold_signals()
    }

    /// What the avionics installed ask of the aircraft's systems by name that the aircraft
    /// does not take as they give it, each with the reason, as with
    /// [`untold_signals`](Self::untold_signals). None of it is ever asked.
    #[must_use]
    pub fn untaken_asks(&self) -> Vec<Untold> {
        self.flight.untaken_asks()
    }

    /// What an instructor can break in the systems of the aircraft, with what is broken
    /// now.
    #[must_use]
    pub fn systems_faults(&self) -> Vec<Fault> {
        self.flight.systems_faults()
    }

    /// Breaks or mends the fault called `id` in the systems of the aircraft, from the
    /// aircraft's next step on. Returns `false` when they have no fault of that name.
    pub fn switch_systems_fault(&mut self, id: &str, active: bool) -> bool {
        self.flight.switch_systems_fault(id, active)
    }
}
