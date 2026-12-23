//! Weight and balance.

use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::aircraft::{Aircraft, MassLayout, Station, StationKind};
use crate::refusal::Refusal;

/// The heaviest weight that can be entered, pounds.
const MOST_LB: f64 = 9_999.0;
/// The most fuel that can be entered, gallons.
const MOST_GAL: f64 = 999.0;

/// The load the pilot has entered, which outlasts the power.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Load {
    /// Weight at each station, pounds, in the order of the aircraft's stations. That of a
    /// fuel station is in [`fuel_gal`](Self::fuel_gal).
    pub stations_lb: Vec<f64>,
    /// The fuel the pilot plans with, gallons; until one is entered, what the fuel computer
    /// has.
    pub fuel_gal: Option<f64>,
    /// The graph shows moments instead of arms.
    pub by_moment: bool,
}

/// Something the pilot does to the load.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LoadCommand {
    /// Weight at a station, pounds.
    Station(usize, f64),
    /// The fuel to plan with, gallons.
    Fuel(f64),
    /// Takes everything out of the aircraft.
    Empty,
    /// The graph shows moments, or arms.
    ByMoment(bool),
}

/// Weight and centre of gravity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    /// Weight, pounds.
    pub weight_lb: f64,
    /// Arm of the centre of gravity, inches.
    pub arm_in: f64,
}

impl Balance {
    /// Moment about the datum, pound-inches.
    #[must_use]
    pub fn moment(self) -> f64 {
        self.weight_lb * self.arm_in
    }
}

impl Load {
    /// The load of a pilot alone.
    #[must_use]
    pub fn new(layout: &MassLayout) -> Self {
        let mut seats_taken = false;
        Self {
            stations_lb: layout
                .stations
                .iter()
                .map(|station| {
                    let first = station.kind == StationKind::Seats && !seats_taken;
                    seats_taken |= first;
                    if first { 170.0 } else { 0.0 }
                })
                .collect(),
            ..Self::default()
        }
    }

    /// The weight at station `index` with `computed_gal` in the fuel computer, pounds.
    #[must_use]
    pub fn weight_at(&self, index: usize, aircraft: &Aircraft, computed_gal: f64) -> f64 {
        let station = aircraft.mass.stations.get(index);
        if station.is_some_and(|station| station.kind == StationKind::Fuel) {
            return self.fuel_gal.unwrap_or(computed_gal).max(0.0) * aircraft.fuel_lb_per_gal;
        }
        self.stations_lb.get(index).copied().unwrap_or_default()
    }

    /// Works the balance out with `computed_gal` in the fuel computer.
    #[must_use]
    pub fn balance(&self, aircraft: &Aircraft, computed_gal: f64) -> Balance {
        let layout = &aircraft.mass;
        let empty = (layout.empty_lb, layout.empty_lb * layout.empty_arm_in);
        let stations = layout.stations.iter().enumerate();
        let (weight_lb, moment) = stations.fold(empty, |(weight, moment), (index, station)| {
            let here = self.weight_at(index, aircraft, computed_gal);
            (weight + here, moment + here * station.arm_in)
        });
        Balance {
            weight_lb,
            arm_in: moment / weight_lb,
        }
    }

    pub(super) fn command(&mut self, command: LoadCommand) -> Result<(), Refusal> {
        match command {
            LoadCommand::Station(index, lb) => {
                let station = self.stations_lb.get_mut(index);
                *station.ok_or(Refusal::NoSuchItem)? = up_to(lb, MOST_LB)?;
            }
            LoadCommand::Fuel(gal) => self.fuel_gal = Some(up_to(gal, MOST_GAL)?),
            LoadCommand::Empty => {
                self.stations_lb.fill(0.0);
                self.fuel_gal = Some(0.0);
            }
            LoadCommand::ByMoment(on) => self.by_moment = on,
        }
        Ok(())
    }
}

/// `value`, if it can be entered. More than a station may hold can be: the page then shows
/// the station in yellow.
fn up_to(value: f64, most: f64) -> Result<f64, Refusal> {
    (0.0..=most)
        .contains(&value)
        .then_some(value)
        .ok_or(Refusal::ValueOutOfRange)
}

impl Station {
    /// Whether it may hold `lb` pounds.
    #[must_use]
    pub fn holds(&self, lb: f64) -> bool {
        // Weights that are entered in other units come back with a rounding error.
        lb <= self.max_lb + 0.05
    }
}

impl MassLayout {
    /// Whether `balance` lies inside the envelope.
    #[must_use]
    pub fn allows(&self, balance: Balance) -> bool {
        let corners = self.envelope.iter().copied();
        let next = self.envelope.iter().copied().cycle().skip(1);
        corners.zip(next).fold(false, |inside, (a, b)| {
            let ([ax, ay], [bx, by]) = (a, b);
            // A load on the greatest weight itself is allowed.
            let weight = balance.weight_lb - 0.01;
            let spans = (ay > weight) != (by > weight);
            let crosses = spans && balance.arm_in < ax + (weight - ay) / (by - ay) * (bx - ax);
            inside != crosses
        })
    }
}
