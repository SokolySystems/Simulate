//! Avionics made up for the tests that ask nothing and write down what they are given at
//! every step.

use sim_avionics_bay::{
    AirData, Attitude, AvionicsMaker, InstalledAvionics, PanelKey, PowerOn, Readings, SatelliteFix,
    ServoDemand, StandbyReadings, Tail, Units,
};
use sim_core::{SimInstant, StampedReading, TickSpan};

/// What the set was given at one step.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub(crate) now: SimInstant,
    pub(crate) fixes: Vec<Option<SatelliteFix>>,
    pub(crate) attitudes: Vec<Option<StampedReading<Attitude>>>,
    pub(crate) air: Vec<Option<StampedReading<AirData>>>,
    pub(crate) standby: Vec<Option<StampedReading<StandbyReadings>>>,
    pub(crate) airframe_at: SimInstant,
    pub(crate) antenna_at: SimInstant,
    pub(crate) signals: Vec<Option<f64>>,
    pub(crate) signals_at: Option<SimInstant>,
}

/// One set of the avionics.
#[derive(Clone)]
pub(crate) struct Logbook {
    period: TickSpan,
    units: Units,
    pub(crate) entries: Vec<Entry>,
}

/// Equips one aircraft, whatever livery it wears.
pub(crate) struct LogbookMaker {
    pub(crate) aircraft: String,
    pub(crate) period: TickSpan,
    pub(crate) units: Units,
}

impl AvionicsMaker for LogbookMaker {
    fn fits(&self, tail: &Tail<'_>) -> bool {
        tail.aircraft == self.aircraft
    }

    fn switch_on(&self, _tail: &Tail<'_>, _power: PowerOn) -> Box<dyn InstalledAvionics> {
        Box::new(Logbook {
            period: self.period,
            units: self.units,
            entries: Vec::new(),
        })
    }
}

impl Logbook {
    /// What the set behind the trait has written down.
    pub(crate) fn entries_of(avionics: &dyn InstalledAvionics) -> &[Entry] {
        let any: &dyn std::any::Any = avionics;
        &any.downcast_ref::<Self>().unwrap().entries
    }
}

impl InstalledAvionics for Logbook {
    fn period(&self) -> TickSpan {
        self.period
    }

    fn units(&self) -> Units {
        self.units
    }

    fn step(&mut self, readings: &Readings<'_>) -> ServoDemand {
        self.entries.push(Entry {
            now: readings.now,
            fixes: readings.receivers.iter().map(|set| set.fix).collect(),
            attitudes: readings.attitudes.to_vec(),
            air: readings.air.to_vec(),
            standby: readings.standby.to_vec(),
            airframe_at: readings.airframe_at,
            antenna_at: readings.antenna.at,
            signals: readings.signals.to_vec(),
            signals_at: readings.signals_at,
        });
        ServoDemand::default()
    }

    fn copy(&self) -> Box<dyn InstalledAvionics> {
        Box::new(self.clone())
    }

    fn take_autopilot(&mut self) -> bool {
        false
    }

    fn press(&mut self, _key: PanelKey) {}
}
