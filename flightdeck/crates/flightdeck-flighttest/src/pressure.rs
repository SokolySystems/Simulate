use crate::{catalog::Book, position::Fix};
use flightdeck_core::fusion::cabin_pressure::{Behaviour, Finding, Monitor};
pub(crate) use flightdeck_ownship::altimetry::pressure_altitude_ft as altitude;
use flightdeck_ownship::{
    altimetry::{
        Altimeter, Inputs, Notice,
        limits::{MAX_SKEW_MS, MOVING_KT, PAIR_MS, PARKED_KT},
    },
    flight_phase::FlightPhase,
};
#[derive(Default)]
pub(crate) struct Pressure {
    pub panel: Option<(u64, f64)>,
    pub cabin: Option<(u64, f64)>,
    pub device_gps: bool,
    monitor: Monitor,
    display: Altimeter,
    parked_phase: bool,
    notes: u64,
    pub selection: Option<f64>,
    ground: (u64, f64),
    fast: (u64, f64),
    elapsed_ms: u64,
    ground_at: Option<u64>,
    alarms: u64,
    vents: u64,
    last: Option<Finding>,
    findings: Vec<Finding>,
}
impl Pressure {
    pub fn setting(&mut self, ms: u64, hpa: Option<f64>) {
        self.selection = hpa.filter(|p| (850.0..=1100.).contains(p));
        self.monitor.setting(ms, self.selection);
    }
    pub fn change_source(&mut self, book: &mut Book) {
        // Close exposure intervals but keep the flight's isolation latch.
        // Altimeter breaks only the change histories on a GPS handoff.
        let mut old = std::mem::take(self);
        self.panel = old.panel;
        self.cabin = old.cabin;
        self.selection = old.selection;
        self.parked_phase = old.parked_phase;
        self.display = std::mem::take(&mut old.display);
        self.monitor = std::mem::take(&mut old.monitor);
        self.monitor.interrupt();
        old.finish(book);
    }
    pub fn landed(&mut self) {
        self.monitor = Monitor::default();
        self.display = Altimeter::default();
        self.last = None;
        self.selection = None;
    }
    pub fn landing(&self, now: u64, fix: Fix, book: &mut Book) {
        let id = "alt-baro-field";
        book.stat(id);
        let Some((_, pa)) = self.panel.filter(|(ms, _)| {
            fix.ms.abs_diff(*ms) < 2000 && now.checked_sub(*ms).is_some_and(|age| age < 2000)
        }) else {
            return;
        };
        let Some(dial) = self.selection else { return };
        book.session.received(id);
        let Some(row) = book.reference("metar.json", fix.utc, |v| {
            fix.near(v, 3.) && v.get("qnh_hpa").is_some()
        }) else {
            return;
        };
        let (Some(qnh), Some(field)) = (
            row.get("qnh_hpa").and_then(|v| v.as_f64()),
            row.get("elevation_ft").and_then(|v| v.as_f64()),
        ) else {
            return;
        };
        // Archive QNH may be rounded to a whole hPa. Require agreement
        // to that resolution but measure with the pilot's actual selection.
        if !(850.0..=1100.).contains(&qnh) || (qnh - dial).abs() > 0.5 {
            return;
        }
        let error = pa - altitude(dial) - field;
        book.add(
            id,
            1,
            error.abs() <= 75.,
            format!("landing error {error:+.0} ft"),
            "75 ft",
        );
    }
    pub fn sample(&mut self, fix: Fix, air: bool, book: &mut Book) -> Option<()> {
        let ms = fix.ms;
        let (t, cabin) = self.cabin.filter(|(t, _)| ms.abs_diff(*t) <= MAX_SKEW_MS)?;
        if ms.abs_diff(t) > PAIR_MS {
            // A staggered pair can reject pressure but cannot authorize a
            // return, train the monitor or earn diagnostic exposure.
            self.compare(fix, air, None);
            return None;
        }
        let panel = self
            .panel
            .filter(|(u, _)| ms.abs_diff(*u) <= PAIR_MS && t.abs_diff(*u) <= PAIR_MS)
            .map(|v| v.1);
        let evidence = self.monitor.observe(ms, fix.ft?, cabin, panel, air);
        self.compare(fix, air, panel);
        if !air {
            if let Some(panel) = panel
                && fix.speed.is_some_and(|s| s <= 15.)
                && self.ground_at.is_none_or(|t| ms.saturating_sub(t) >= 1000)
            {
                self.ground_at = Some(ms);
                self.ground.0 = self.ground.0.wrapping_add(1);
                self.ground.1 += cabin - panel;
            }
            return None;
        }
        let evidence = evidence?;
        if let Some((mode, ratio)) = evidence.learned {
            Self::classify(mode, ratio, fix, book);
        }
        let panel = panel?;
        if fix.speed.is_some_and(|s| s >= 80.) {
            self.fast.0 = self.fast.0.wrapping_add(1);
            self.fast.1 += cabin - panel;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(evidence.elapsed_ms);
        if let Some(f) = evidence.finding {
            self.note(f);
        } else {
            self.last = None;
        }
        Some(())
    }
    pub fn on_ground(&mut self, confirmed: bool) {
        self.parked_phase = confirmed;
    }

    fn compare(&mut self, fix: Fix, air: bool, panel: Option<f64>) {
        let phase = if air {
            FlightPhase::Airborne
        } else if self.parked_phase {
            FlightPhase::OnGround
        } else {
            FlightPhase::Unknown
        };
        let panel = self.panel.filter(|_| panel.is_some());
        let now = panel
            .into_iter()
            .chain(self.cabin)
            .fold(fix.ms, |ms, (t, _)| ms.max(t));
        let i = Inputs {
            now,
            parked: fix.speed.is_some_and(|v| v < PARKED_KT),
            moving: fix.speed.is_some_and(|v| v > MOVING_KT),
            pressurized: self.monitor.behaviour() == Behaviour::Pressurized,
            device_gps: self.device_gps,
            gps: fix.ft.map(|ft| (fix.ms, ft)),
            device: self.cabin,
            panel,
            phase,
            ..Inputs::default()
        };
        let tape = self.display.frame(&i);
        if i.pressurized && !tape.blocked {
            self.monitor.following_again();
        }
        if tape.notice == Some(Notice::Difference) && self.display.acknowledge(Notice::Difference) {
            self.notes = self.notes.wrapping_add(1);
        }
    }

    fn classify(mode: Behaviour, ratio: f64, fix: Fix, book: &mut Book) {
        let id = "alt-cabin-behaviour";
        book.stat(id);
        if mode != Behaviour::Unknown {
            let value = format!("{mode:?}, cabin moved {ratio:.1}%");
            book.add(
                id,
                1,
                mode == Behaviour::Outside,
                value.clone(),
                "60–85% indeterminate",
            );
            if book
                .reference("aircraft.json", fix.utc, |v| {
                    v.get("pressurized").and_then(|x| x.as_bool()) == Some(true)
                })
                .is_some()
            {
                book.add(
                    "pressurized-cabin",
                    1,
                    mode == Behaviour::Pressurized,
                    value,
                    "60–85% indeterminate",
                );
            }
        }
    }
    fn note(&mut self, finding: Finding) {
        if self.last != Some(finding) {
            match finding {
                Finding::Clear => {}
                Finding::Vent => self.vents = self.vents.wrapping_add(1),
                _ => {
                    self.alarms = self.alarms.wrapping_add(1);
                    if !self.findings.contains(&finding) {
                        self.findings.push(finding);
                    }
                }
            }
        }
        self.last = Some(finding);
    }
    pub fn finish(self, book: &mut Book) {
        if self.ground.0 > 0 && self.fast.0 > 0 {
            let a = self.ground.1 / self.ground.0 as f64;
            let b = self.fast.1 / self.fast.0 as f64;
            book.stat("alt-cabin-suction").paired(
                (self.ground.0, self.fast.0),
                (a - b).abs() <= 100.,
                format!("ground {a:+.0} ft, airborne ≥80 kt {b:+.0} ft"),
                "100 ft shift",
            );
        }
        if self.elapsed_ms > 0 || self.notes > 0 {
            book.stat("alt-check-false-alarms");
            let total = &mut book.exposure;
            total.notes = total.notes.saturating_add(self.notes);
            total.ms = total.ms.saturating_add(self.elapsed_ms);
            total.alarms = total.alarms.saturating_add(self.alarms);
            total.vents = total.vents.saturating_add(self.vents);
            for item in self.findings {
                if !total.findings.contains(&item) {
                    total.findings.push(item);
                }
            }
        }
    }
}

// Add only time already measured between adjacent eligible samples. Neither
// an alarm window nor elapsed time is ever inferred across missing data.
#[derive(Clone, Default)]
pub(crate) struct Exposure {
    notes: u64,
    ms: u64,
    alarms: u64,
    vents: u64,
    findings: Vec<Finding>,
}
impl Exposure {
    pub fn complete(&self, s: &mut crate::catalog::Stat) {
        if self.ms == 0 && self.notes == 0 {
            return;
        }
        s.have = self.ms / 1000;
        s.record(
            0,
            self.alarms == 0 && self.notes == 0,
            format!(
                "{} candidate alerts, {} vents, {} pressure notes over {:.3} h {:?}",
                self.alarms,
                self.vents,
                self.notes,
                self.ms as f64 / 3600000.,
                self.findings
            ),
            "unconfirmed alerts require review",
        );
        s.conflicts = self.alarms.saturating_add(self.notes);
    }
}

#[cfg(test)]
mod tests;
