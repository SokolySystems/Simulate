//! Where avionics are installed in a simulated aircraft.
//!
//! An [`AvionicsMaker`] equips certain aircraft and switches a set of its avionics on in
//! them. The simulator steps the set at its own period on the flight's clock and gives it
//! [`Readings`]: what the aircraft's sensors and receivers have at that moment, each with the
//! instant it measured at, from as many [`Units`] as the set is made of. The set
//! answers with a [`ServoDemand`], which the aircraft's flight controller flies. Its route,
//! the keys that stand for its knobs and its faults pass through [`InstalledAvionics`] too.
//!
//! An aircraft with systems of its own tells more than its sensors: voltages, where valves
//! stand, what runs. The names of those signals are given with the power
//! ([`PowerOn::signals`]) and their values at every step ([`Readings::signals`]); a set
//! finds the ones it reads with [`Wanted`], and reads a knob that turns without an end with
//! [`StepsTurned`]. It also takes some things by name, such as a
//! test to run ([`PowerOn::takes`]); a set asks for them with [`Asks`].
//!
//! A maker also names the keys and knobs its units have ([`AvionicsMaker::controls`]). The
//! model of the aircraft says where they are, and the set reads them as signals like any other.
//!
//! The radio aboard is the maker's: a set receives what [`Readings::antenna`] picks up in the
//! world [`Readings::around`] it, as the aircraft's own receivers do.
//!
//! Everything here is a plain type or a trait, so a maker needs none of the simulator's
//! drawing or flight model.

mod asks;
mod avionics;
mod fault;
mod key;
mod maker;
mod panel_control;
mod readings;
mod route;
mod satellites;
mod servo;
mod signal;
mod steps_turned;
mod traffic;
mod units;
mod untold;
mod wanted;

pub use asks::Asks;
pub use avionics::InstalledAvionics;
pub use fault::Fault;
pub use key::PanelKey;
pub use maker::{AvionicsMaker, Ground, PowerOn, Tail};
pub use panel_control::{PanelControl, PanelControlKind, PanelUse};
pub use readings::{AirData, Attitude, Readings, StandbyReadings};
pub use route::RoutePoint;
pub use satellites::{SatelliteFix, SatelliteReceiver};
pub use servo::{AxisDemand, ServoDemand, ServoReport, ServoState, TrimSwitch, YokeButtons};
pub use signal::{Signal, SignalKind};
pub use steps_turned::StepsTurned;
pub use traffic::HeardTraffic;
pub use units::Units;
pub use untold::{Untold, Why};
pub use wanted::Wanted;
