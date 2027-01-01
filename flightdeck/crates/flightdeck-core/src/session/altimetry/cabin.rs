//! Supply learned behaviour to the tape. Diagnostic findings stay silent.
use crate::fusion::cabin_pressure::{Behaviour, Finding, Monitor};
use flightdeck_ownship::{
    altimetry::{
        FRESH_MS, Inputs, Setting,
        limits::{GAP_MS, PAIR_MS},
        pressure_hpa,
    },
    flight_phase::FlightPhase,
};
use serde::Serialize;

#[derive(Default)]
pub(in crate::session) struct Cabin {
    monitor: Monitor,
    device_gps: Option<bool>,
    last: Option<(u64, Finding)>,
}

/// A blank finding means insufficient evidence, including a gap in the window.
#[derive(Serialize)]
pub(in crate::session) struct Details {
    behaviour: Behaviour,
    finding: Option<Finding>,
    delta_ft: Option<f64>,
    differential_psi: Option<f64>,
}

fn sample(input: (Option<f64>, Option<u64>), now: u64) -> Option<(u64, f64)> {
    let (value, time) = input;
    let t = time?;
    (now.checked_sub(t)? <= FRESH_MS).then_some((t, value?))
}

impl Cabin {
    pub(super) fn pressurized(&self) -> bool {
        self.monitor.behaviour() == Behaviour::Pressurized
    }

    pub(super) fn following_again(&mut self) {
        self.monitor.following_again();
        self.last = None;
    }

    pub(super) fn observe(
        &mut self,
        i: &Inputs,
        setting: Option<Setting>,
        cabin: (Option<f64>, Option<u64>),
        device: bool,
    ) {
        let air = i.phase == FlightPhase::Airborne;
        if !air {
            self.last = None;
        }
        let dial = setting.filter(|s| !s.standard).map(|s| s.hpa);
        self.monitor.setting(i.now, dial);
        let Some((ms, gps)) = i.gps else { return };
        if self
            .device_gps
            .replace(device)
            .is_some_and(|was| was != device)
        {
            self.monitor.interrupt();
            self.last = None;
        }
        let Some((t, height)) = sample(cabin, i.now).filter(|(t, _)| ms.abs_diff(*t) <= PAIR_MS)
        else {
            return;
        };
        let panel = i
            .panel
            .filter(|(u, _)| {
                t.abs_diff(*u) <= PAIR_MS
                    && ms.abs_diff(*u) <= PAIR_MS
                    && i.now.checked_sub(*u).is_some_and(|age| age <= FRESH_MS)
            })
            .map(|p| p.1);
        if let Some(e) = self.monitor.observe(ms, gps, height, panel, air) {
            self.last = e.finding.map(|f| (ms, f));
        }
    }

    pub(in crate::session) fn details(
        &self,
        now: u64,
        cabin: (Option<f64>, Option<u64>),
        panel: Option<(u64, f64)>,
    ) -> Details {
        let behaviour = self.monitor.behaviour();
        let pair = sample(cabin, now).zip(panel).filter(|((t, _), (u, _))| {
            t.abs_diff(*u) <= PAIR_MS && now.checked_sub(*u).is_some_and(|v| v <= FRESH_MS)
        });
        let finding = self
            .last
            .filter(|(t, _)| now.checked_sub(*t).is_some_and(|age| age <= GAP_MS))
            .map(|(_, f)| f);
        Details {
            behaviour,
            finding,
            delta_ft: pair
                .filter(|_| behaviour == Behaviour::Outside)
                .map(|((_, c), (_, p))| c - p),
            differential_psi: pair
                .filter(|_| behaviour == Behaviour::Pressurized)
                .map(|((_, c), (_, p))| (pressure_hpa(c) - pressure_hpa(p)) * 0.014_503_774),
        }
    }
}
