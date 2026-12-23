//! Weight and balance.

use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::aircraft::{Aircraft, MassLayout, StationKind};

/// The load the pilot has entered.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Load {
    /// Weight at each station, pounds, in the order of the aircraft's stations. The fuel
    /// stations take theirs from the fuel computer.
    pub stations_lb: Vec<f64>,
    /// Fuel expected to be burnt, gallons.
    pub burn_gal: f64,
}

/// Weight and centre of gravity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    /// Weight, pounds.
    pub weight_lb: f64,
    /// Arm of the centre of gravity, inches.
    pub arm_in: f64,
}

/// The aircraft's weight without fuel, now and at landing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Loading {
    /// Without fuel.
    pub zero_fuel: Balance,
    /// With the fuel aboard now.
    pub now: Balance,
    /// With the fuel expected at landing.
    pub landing: Balance,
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
            burn_gal: 0.0,
        }
    }

    /// Works the balance out with `fuel_gal` aboard.
    #[must_use]
    pub fn balance(&self, aircraft: &Aircraft, fuel_gal: f64) -> Loading {
        let layout = &aircraft.mass;
        let with_fuel = |gallons: f64| {
            let fuel_lb = gallons.max(0.0) * aircraft.fuel_lb_per_gal;
            let mut weight = layout.empty_lb;
            let mut moment = layout.empty_lb * layout.empty_arm_in;
            for (station, entered) in layout.stations.iter().zip(&self.stations_lb) {
                let here = if station.kind == StationKind::Fuel {
                    fuel_lb
                } else {
                    *entered
                };
                weight += here;
                moment += here * station.arm_in;
            }
            Balance {
                weight_lb: weight,
                arm_in: moment / weight,
            }
        };
        Loading {
            zero_fuel: with_fuel(0.0),
            now: with_fuel(fuel_gal),
            landing: with_fuel(fuel_gal - self.burn_gal),
        }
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
