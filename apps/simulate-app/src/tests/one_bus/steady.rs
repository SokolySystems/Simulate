//! Avionics made up for the tests, beside an aircraft that has systems: they keep what they
//! read at each of their steps, so that two flights can be compared by them, and ask
//! nothing of the aircraft unless a test has them ask.

use sim_avionics_bay::{
    Asks, AvionicsMaker, AxisDemand, InstalledAvionics, PanelKey, PowerOn, Readings, ServoDemand,
    ServoReport, Signal, Tail, Wanted,
};
use sim_core::{TICKS_PER_SECOND, TickSpan, VehicleState};

use super::{BUS_VOLTS, FLAP_MOTOR, LAMP_ASK, STEPS};

/// The avionics that ask do so for this many steps, after as many in which they do not.
pub(crate) const ASKING_STEPS: u64 = 10;
/// The nose-up attitude they ask of the pitch servo, degrees.
pub(crate) const ASKED_PITCH_DEG: f64 = 5.0;

/// Fifty steps a second.
pub(crate) fn fifty_hz() -> TickSpan {
    TickSpan::from_ticks(TICKS_PER_SECOND / 50)
}

/// What the set knows, to compare two of them by.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    /// How many steps it has made.
    pub(crate) steps: u64,
    /// How the aircraft moved at its last step.
    last: Option<VehicleState>,
    /// Every place the aircraft was at when it stepped, folded into one number.
    places: u64,
    /// What the aircraft told of each signal the set wants, at its last step.
    pub(crate) read: Vec<Option<f64>>,
    /// The same at every step it has made.
    pub(crate) log: Vec<Vec<Option<f64>>>,
    /// Everything the aircraft told at every step, folded into one number.
    told: u64,
    /// What the servos told at its last step.
    pub(crate) servos: ServoReport,
    /// How many signals the aircraft named when the set was switched on.
    pub(crate) named: usize,
}

/// One set of the avionics.
#[derive(Clone)]
pub(crate) struct Steady {
    period: TickSpan,
    wanted: Wanted,
    asks: Asks,
    /// What it asks the lamp under test with; `None` in a set that asks nothing.
    lamp: Option<f64>,
    pub(crate) kept: Kept,
}

/// Equips one aircraft, whatever livery it wears.
pub(crate) struct SteadyMaker {
    aircraft: String,
    period: TickSpan,
    wants: Vec<Signal>,
    lamp: Option<f64>,
}

/// What the set reads of the aircraft with one bus, as that aircraft tells it: the volts
/// of the bus, whether the flap motor runs, and how many steps the systems have made.
pub(crate) fn told_by_one_bus() -> Vec<Signal> {
    vec![
        Signal::quantity(BUS_VOLTS, "V"),
        Signal::state(FLAP_MOTOR, &["off", "running"]),
        Signal::quantity(STEPS, "1"),
    ]
}

impl SteadyMaker {
    /// The maker of avionics for the aircraft `aircraft` that step every `period` and read
    /// [`told_by_one_bus`].
    pub(crate) fn every(aircraft: &str, period: TickSpan) -> Self {
        Self {
            aircraft: aircraft.to_owned(),
            period,
            wants: told_by_one_bus(),
            lamp: None,
        }
    }

    /// The same maker, whose sets ask for the lamp under test with `lamp` and for a nose-up
    /// attitude of the pitch servo, in every second run of [`ASKING_STEPS`] steps.
    pub(crate) fn asking(mut self, lamp: f64) -> Self {
        self.lamp = Some(lamp);
        self
    }

    /// The same maker, whose sets read `wants` in place of what they read before.
    pub(crate) fn wanting(mut self, wants: Vec<Signal>) -> Self {
        self.wants = wants;
        self
    }
}

impl AvionicsMaker for SteadyMaker {
    fn fits(&self, tail: &Tail<'_>) -> bool {
        tail.aircraft == self.aircraft
    }

    fn switch_on(&self, _tail: &Tail<'_>, power: PowerOn) -> Box<dyn InstalledAvionics> {
        Box::new(Steady {
            period: self.period,
            wanted: Wanted::among(&power.signals, self.wants.clone()),
            asks: Asks::among(&power.takes, vec![Signal::state(LAMP_ASK, &["no", "yes"])]),
            lamp: self.lamp,
            kept: Kept {
                steps: 0,
                last: None,
                places: 0,
                read: Vec::new(),
                log: Vec::new(),
                told: 0,
                servos: ServoReport::default(),
                named: power.signals.len(),
            },
        })
    }
}

impl Steady {
    /// The set behind the trait.
    pub(crate) fn of(avionics: &dyn InstalledAvionics) -> &Self {
        let any: &dyn std::any::Any = avionics;
        any.downcast_ref().unwrap()
    }
}

impl InstalledAvionics for Steady {
    fn period(&self) -> TickSpan {
        self.period
    }

    fn step(&mut self, readings: &Readings<'_>) -> ServoDemand {
        let standby = readings.standby.first().copied().flatten();
        let motion = standby.unwrap().value.motion;
        let place = motion.position_ecef.to_array().map(f64::to_bits);
        let kept = &mut self.kept;
        kept.steps += 1;
        kept.places = place
            .iter()
            .fold(kept.places, |all, bits| all.rotate_left(7) ^ bits);
        kept.last = Some(motion);
        kept.servos = readings.servos;
        // Nothing told is none of the values a signal can have: all bits set is no number.
        kept.told = readings.signals.iter().fold(kept.told, |all, value| {
            all.rotate_left(7) ^ value.map_or(u64::MAX, f64::to_bits)
        });
        let wanted = &self.wanted;
        kept.read = (0..wanted.signals().len())
            .map(|nth| wanted.read(readings.signals, nth))
            .collect();
        kept.log.push(kept.read.clone());
        let asking = (kept.steps / ASKING_STEPS) % 2 == 1;
        let lamp = self.lamp.filter(|_| asking);
        self.asks.set(0, lamp);
        ServoDemand {
            pitch: lamp.map(|_| AxisDemand {
                attitude_deg: ASKED_PITCH_DEG,
                share: 1.0,
            }),
            yaw_damper: asking,
            ..ServoDemand::default()
        }
    }

    fn asks(&self) -> Option<&Asks> {
        Some(&self.asks)
    }

    fn wanted(&self) -> Option<&Wanted> {
        Some(&self.wanted)
    }

    fn copy(&self) -> Box<dyn InstalledAvionics> {
        Box::new(self.clone())
    }

    fn take_autopilot(&mut self) -> bool {
        false
    }

    fn press(&mut self, _key: PanelKey) {}
}
