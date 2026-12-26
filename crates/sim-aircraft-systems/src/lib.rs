//! Where an aircraft's own systems are installed in the simulator.
//!
//! A [`SystemsMaker`] builds the systems of the aircraft it knows. When a flight begins
//! in one of them it hands over an [`Installation`]: the [`Cockpit`] with every control
//! and indicator, the [`Positions`] the controls stand in, the [`Checklist`]s, the names
//! of the flight-model properties the systems read and set ([`ModelWiring`]), the
//! [`Signal`]s they tell by name, and the [`InstalledSystems`] themselves.
//!
//! The simulator steps the systems at their own period on the flight's clock, before the
//! flight model. It gives them a [`SystemsInput`]: where the crew has left the controls,
//! what the flight model's named properties read, and the air around. They answer with
//! [`Effects`]: what the flight model is held to until their next step, which parts are
//! kept free of ice, and what moves in the cockpit without a hand.
//!
//! The crew reaches the systems through the cockpit alone: a hand, a key, a test and an
//! autopilot all submit a [`sim_core::CrewAction::WorkControl`], and [`Cockpit::work`]
//! carries it out by the rules of guards, ends and spring-back, which are the same in
//! every aircraft.
//!
//! Everything here is a plain type or a trait, as in `sim-avionics-bay`: a maker needs
//! none of the simulator's drawing or flight model.

mod checklist;
mod cockpit;
mod maker;
mod systems;

pub use checklist::{Checklist, ChecklistKind, Condition, Item};
pub use cockpit::{
    Cockpit, CockpitEffect, CockpitError, Control, ControlId, ControlKind, Detent, Guard,
    GuardKind, Indicator, IndicatorKind, Keeps, Lamp, LampColour, Mark, Panel, Place, Positions,
    Refused, Role, Standing, Travel,
};
pub use maker::{FlightStart, Installation, InstallationError, SystemsMaker};
pub use sim_avionics_bay::{Fault, ServoDemand, ServoReport, ServoState, Signal, SignalKind};
pub use systems::{
    AirAround, Asked, Effects, InstalledSystems, ModelWiring, SystemsInput, not_finite,
};

/// Early 172S conventional engine instruments, counters and warning circuits.
pub mod conventional;
