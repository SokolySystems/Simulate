//! Evaluator-only totals derived from executed operations, never from forecasts.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use serde::{Deserialize, Serialize};
use sim_spacetime::sim_instant_serde;

use super::AirspaceEnv;
use crate::{Error, Manifest, Phase, SimInstant, Slot, StopReason, seconds};

/// Leg counts for either passenger service or empty repositioning.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegCounts {
    /// Total planned legs in this category.
    pub planned: usize,
    /// Actual takeoffs by the current instant.
    pub departures: usize,
    /// Actual touchdowns by the current instant.
    pub completions: usize,
    /// Due, still waiting at origin, including explicitly deferred flights.
    pub waiting: usize,
    /// Already departed, still en route.
    pub airborne: usize,
}

/// End-of-window metrics. The observation window starts at reset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    /// Inclusive cutoff for arrivals. Pad occupations are clipped to [0, at).
    #[serde(with = "sim_instant_serde")]
    pub at: SimInstant,
    /// Why the world stopped, or absent for a partial report.
    pub reason: Option<StopReason>,
    /// All registered airframes, including the optional background cruise.
    pub registered_aircraft: usize,
    /// Peak simultaneous airborne scheduled flights, measured at every event.
    pub peak_airborne: usize,
    /// Number of dispatch and execution events through the cutoff.
    pub events: u64,
    /// Occupied service legs.
    pub passenger_legs: LegCounts,
    /// Empty ferry legs.
    pub repositioning_legs: LegCounts,
    /// Count of people delivered.
    pub passenger_completions: u64,
    /// People due but not yet delivered, including those in flight.
    pub passenger_backlog: u64,
    /// Mean scheduled-to-actual takeoff delay of delivered passengers in seconds.
    pub mean_wait_s: Option<f64>,
    /// Passenger-weighted nearest-rank 95th percentile of the same delays.
    pub p95_wait_s: Option<f64>,
    /// Operated pad time over all installed pad time, including closure time.
    pub pad_utilization: Option<f64>,
    /// Fraction of elapsed time occupied per pad.
    pub pad_utilization_by_id: BTreeMap<String, Option<f64>>,
    /// Pairs of overlapping reservations on a single pad, including future bookings.
    pub resource_overlaps: usize,
}

/// Actual times only. A missing operation has not happened by the report cutoff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegResult {
    /// Registered airframe.
    pub aircraft_id: String,
    /// People carried, zero for repositioning.
    pub passengers: u16,
    /// Schedule relative to reset.
    pub scheduled_s: u32,
    /// Actual origin operation.
    pub departure: Option<Slot>,
    /// Actual destination operation.
    pub arrival: Option<Slot>,
}

/// A branch comparison record. No scalar reward is imposed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// Research metadata.
    pub manifest: Manifest,
    /// Window totals.
    pub metrics: Metrics,
    /// Actual operations keyed by stable flight id.
    pub flights: BTreeMap<String, LegResult>,
    /// Ordered event and execution digest.
    pub event_digest: String,
    /// Canonical world digest, independent of lineage labels.
    pub state_digest: String,
}

#[derive(Default)]
struct Waits {
    people: u64,
    backlog: u64,
    ticks: u128,
    counts: BTreeMap<u128, u64>,
}

impl Waits {
    fn record(&mut self, people: u16, scheduled: SimInstant, departure: SimInstant) {
        let ticks = departure.duration_since(scheduled).ticks_u128();
        self.people += u64::from(people);
        self.ticks += ticks * u128::from(people);
        *self.counts.entry(ticks).or_default() += u64::from(people);
    }

    fn percentile(&self) -> Option<f64> {
        let mut rank = (self.people * 95).div_ceil(100);
        for (&ticks, &count) in &self.counts {
            if rank <= count {
                return Some(SimInstant::from_ticks_u128(ticks).as_seconds());
            }
            rank -= count;
        }
        None
    }
}

#[derive(Default)]
struct Usage<'a> {
    slots: Vec<&'a Slot>,
    occupied_ticks: u128,
}

impl<'a> Usage<'a> {
    fn add(&mut self, slot: &'a Slot, started: bool, end: SimInstant) {
        self.slots.push(slot);
        if started {
            self.occupied_ticks += slot.end.min(end).duration_since(slot.start).ticks_u128();
        }
    }

    fn overlaps(&mut self) -> usize {
        let mut active = BinaryHeap::new();
        let mut pairs = 0;
        self.slots.sort_by_key(|s| s.start);
        for slot in &self.slots {
            while active.peek().is_some_and(|&Reverse(end)| end <= slot.start) {
                active.pop();
            }
            pairs += active.len();
            active.push(Reverse(slot.end));
        }
        pairs
    }
}

impl AirspaceEnv {
    /// Compute metrics from the compact per-flight ledger, even without a rollout sink.
    #[must_use]
    pub fn metrics(&self) -> Metrics {
        let mut passenger_legs = LegCounts::default();
        let mut repositioning_legs = LegCounts::default();
        let mut waits = Waits::default();
        let mut pads: BTreeMap<_, _> = self
            .scenario()
            .vertiports
            .iter()
            .flat_map(|p| &p.pads)
            .map(|id| (id, Usage::default()))
            .collect();
        for (leg, flight) in self.flights() {
            let leg_counts = if leg.passengers == 0 {
                &mut repositioning_legs
            } else {
                &mut passenger_legs
            };
            let scheduled = seconds(leg.scheduled_s.into());
            let departed = flight.phase != Phase::Ground;
            let landed = flight.phase == Phase::Arrived;
            leg_counts.planned = leg_counts.planned.wrapping_add(1);
            leg_counts.departures += usize::from(departed);
            leg_counts.completions += usize::from(landed);
            leg_counts.waiting += usize::from(!departed && scheduled <= self.now());
            leg_counts.airborne += usize::from(flight.phase == Phase::Airborne);
            if scheduled <= self.now() && !landed {
                waits.backlog += u64::from(leg.passengers);
            }
            if let Some(b) = &flight.booking {
                if landed && leg.passengers > 0 {
                    waits.record(leg.passengers, scheduled, b.departure.start);
                }
                pads.entry(&b.departure.pad_id).or_default().add(
                    &b.departure,
                    departed,
                    self.now(),
                );
                pads.entry(&b.arrival.pad_id)
                    .or_default()
                    .add(&b.arrival, landed, self.now());
            }
        }
        let ticks = self.now().ticks_u128();
        let capacity = ticks * pads.len() as u128;
        let used: u128 = pads.values().map(|p| p.occupied_ticks).sum();
        let resource_overlaps = pads.values_mut().map(Usage::overlaps).sum();
        let pad_utilization_by_id = pads
            .into_iter()
            .map(|(id, usage)| {
                (
                    id.clone(),
                    (ticks > 0).then_some(usage.occupied_ticks as f64 / ticks as f64),
                )
            })
            .collect();
        Metrics {
            at: self.now(),
            reason: self.reason(),
            peak_airborne: self.state.peak,
            registered_aircraft: self.state.truth.aircraft.len(),
            events: self.state.sequence,
            passenger_legs,
            repositioning_legs,
            passenger_completions: waits.people,
            passenger_backlog: waits.backlog,
            p95_wait_s: waits.percentile(),
            mean_wait_s: (waits.people > 0).then(|| {
                SimInstant::from_ticks_u128(waits.ticks).as_seconds() / waits.people as f64
            }),
            pad_utilization: (capacity > 0).then_some(used as f64 / capacity as f64),
            pad_utilization_by_id,
            resource_overlaps,
        }
    }

    /// Compare outcomes by joining these reports on flight id.
    pub fn report(&self) -> Result<Report, Error> {
        let flights = self
            .flights()
            .map(|(leg, state)| {
                let started = state
                    .booking
                    .as_ref()
                    .filter(|_| state.phase != Phase::Ground);
                let landed = started.filter(|_| state.phase == Phase::Arrived);
                (
                    leg.id.clone(),
                    LegResult {
                        aircraft_id: leg.aircraft_id.clone(),
                        passengers: leg.passengers,
                        scheduled_s: leg.scheduled_s,
                        departure: started.map(|b| b.departure.clone()),
                        arrival: landed.map(|b| b.arrival.clone()),
                    },
                )
            })
            .collect();
        Ok(Report {
            manifest: self.manifest(),
            metrics: self.metrics(),
            flights,
            event_digest: self.event_digest(),
            state_digest: self.state_digest()?.to_hex(),
        })
    }
}
