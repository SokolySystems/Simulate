//! Shared live and replay windows, keyed by observation time, never frame count.
use super::{
    Behaviour, Changes, Finding, LEAK_OBSERVATION_SECONDS, LEARNING_CLIMB_FT, check, learn, level,
};
use flightdeck_ownship::altimetry::limits::GAP_MS;
use std::collections::VecDeque;

/// A complete, synchronized pressure comparison.
#[derive(Clone, Copy)]
struct Point {
    ms: u64,
    gps: f64,
    panel: f64,
    cabin: f64,
}

/// Evidence produced once per eligible sample.
#[derive(Default)]
pub struct Evidence {
    /// Continuous airborne interval added by this sample.
    pub elapsed_ms: u64,
    /// New climb classification and cabin travel as percent of GPS travel.
    pub learned: Option<(Behaviour, f64)>,
    /// Only populated when a complete interval was evaluated.
    pub finding: Option<Finding>,
}

/// A single flight on a single GPS source. Reset on landing.
#[derive(Default)]
pub struct Monitor {
    window: VecDeque<Point>,
    mode: Behaviour,
    climb: Option<(f64, f64)>,
    previous: Option<u64>,
    latest: Option<Point>,
    dial: Option<f64>,
    baseline: Option<f64>,
}

impl Monitor {
    /// Cabin behaviour over a qualified climb.
    pub fn behaviour(&self) -> Behaviour {
        self.mode
    }

    /// A complete following climb after cabin isolation supersedes old evidence.
    pub fn following_again(&mut self) {
        self.interrupt();
        self.mode = Behaviour::Outside;
    }

    /// A true change of setting starts a new comparison. Repeated snapshots do not.
    pub fn setting(&mut self, ms: u64, hpa: Option<f64>) {
        if hpa == self.dial {
            return;
        }
        self.dial = hpa;
        self.baseline = self
            .latest
            .filter(|p| ms.checked_sub(p.ms).is_some_and(|age| age <= 1500))
            .and_then(|p| self.difference(p));
    }

    fn difference(&self, p: Point) -> Option<f64> {
        Some(p.panel - flightdeck_ownship::altimetry::pressure_altitude_ft(self.dial?) - p.gps)
    }

    /// Break comparisons at a GPS switch or loss. Retain only the learned cabin
    /// mode and actual selection. Start a new baseline from the next complete pair.
    pub fn interrupt(&mut self) {
        self.climb = None;
        self.previous = None;
        self.window.clear();
        self.latest = None;
        self.baseline = None;
    }

    /// Paired GPS and cabin heights can teach behaviour even without panel air data.
    /// Only complete pressure triples contribute alarm exposure.
    pub fn observe(
        &mut self,
        ms: u64,
        gps: f64,
        cabin: f64,
        panel: Option<f64>,
        air: bool,
    ) -> Option<Evidence> {
        if !gps.is_finite() || !cabin.is_finite() {
            return None;
        }
        if let Some(t) = self.previous {
            let dt = ms.checked_sub(t)?;
            if dt > GAP_MS {
                self.interrupt();
            }
        }
        let advance = self
            .previous
            .is_none_or(|prev| ms.saturating_sub(prev) >= 1000);
        if advance || !air {
            self.previous = Some(ms);
        }
        let mut result = Evidence::default();
        if !air {
            self.climb = None;
            self.window.clear();
        } else if advance {
            result.learned = self.learn_climb(gps, cabin);
        }
        // A delayed pressure record can complete a GPS/cabin pair already
        // used for learning. Clock complete triples separately.
        if air
            && self
                .window
                .back()
                .is_some_and(|p| ms.saturating_sub(p.ms) < 1000)
        {
            return result.learned.is_some().then_some(result);
        }
        let Some(panel) = panel.filter(|p| p.is_finite()) else {
            return Some(result);
        };
        let point = Point {
            ms,
            gps,
            cabin,
            panel,
        };
        if self
            .latest
            .is_some_and(|p| ms.saturating_sub(p.ms) > GAP_MS)
        {
            self.window.clear();
            self.baseline = None;
        }
        self.latest = Some(point);
        if self.baseline.is_none() {
            self.baseline = self.difference(point);
        }
        if !air {
            return None;
        }
        result.elapsed_ms = self.window.back().map_or(0, |p| ms.saturating_sub(p.ms));
        self.window.push_back(point);
        while self
            .window
            .front()
            .is_some_and(|s| ms - s.ms > (LEAK_OBSERVATION_SECONDS * 1000.) as u64 + GAP_MS)
        {
            self.window.pop_front();
        }
        if result.elapsed_ms > 0 {
            result.finding = Some(self.evaluate(point));
        }
        Some(result)
    }

    fn learn_climb(&mut self, gps: f64, cabin: f64) -> Option<(Behaviour, f64)> {
        if self.mode != Behaviour::Unknown {
            return None;
        }
        if self.climb.is_none_or(|p| gps < p.0) {
            self.climb = Some((gps, cabin));
        }
        let (g, c) = self.climb?;
        if gps - g < LEARNING_CLIMB_FT {
            return None;
        }
        self.mode = learn(gps - g, cabin - c);
        Some((self.mode, 100. * (cabin - c) / (gps - g)))
    }

    fn evaluate(&self, now: Point) -> Finding {
        let mut finding = Finding::Clear;
        let mut stable = true;
        let drift = self.difference(now).zip(self.baseline).map(|(v, d)| v - d);
        for s in self.window.iter().rev().skip(1) {
            let d = Changes {
                gps: now.gps - s.gps,
                panel: now.panel - s.panel,
                cabin: now.cabin - s.cabin,
                seconds: (now.ms - s.ms) as f64 / 1000.,
                drift,
            };
            stable &= level(d.panel, d.gps);
            match check(self.mode, d) {
                Finding::Clear => {}
                Finding::CabinLeak if !stable => {}
                Finding::OldSetting if d.seconds < 30. || !stable => {}
                Finding::Vent => finding = Finding::Vent,
                alert => return alert,
            }
        }
        finding
    }
}
