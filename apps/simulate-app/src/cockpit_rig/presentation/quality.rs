//! Wall-clock-only resolution control for the interactive outside view.
//! No device, flight clock, simulation state or optical dimensions enter here.

use super::display::FrameTarget;
use super::measurements::{Measurements, Rates, WINDOW_S};

#[cfg(test)]
mod tests;

/// Minimum measured time between pixel changes, also used to space cadence probes.
pub(super) const RESIDENCE_S: f64 = 6.0;
const SETTLE_S: f64 = 0.5;
const REPORT_S: f64 = 0.5;
const LOADING_S: f64 = 0.080;

/// A pause of five display intervals is excluded from decisions and telemetry.
pub(super) fn measurable(dt: f64) -> bool {
    dt > 0.0 && dt <= LOADING_S
}

/// Session-local opt-ins for the interactive window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PresentationSettings {
    /// Adapt the 3D pixel budget on offline catalog flights.
    pub(crate) adaptive: bool,
    /// Show pacing statistics over the flight.
    pub(crate) overlay: bool,
}

/// One offer of the display clock can carry authority for one window draw.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Authorization {
    /// Batch or simulated display clock.
    #[default]
    Disabled,
    /// Interactive window with a separate opt-in for active scaling.
    Interactive { adaptive: bool },
}

/// Source of terrain under the primary eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ground {
    /// Independent offline height queries.
    Catalog,
    /// Drawn DEM tiles also determine ground residency.
    Streamed,
    /// No independent catalog or live bridge is known.
    Unavailable,
}

/// What this refresh may do with the measured frame intervals.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// Keep the caller's baseline.
    #[default]
    Off,
    /// Preserve a user-specified area.
    Override,
    /// Recommend a rung without changing cadence or resolution.
    Observe,
    /// Apply the selected area on a fresh scenery draw.
    Active,
}

impl Authorization {
    /// Neither a timing offer nor an idle optical preview alone grants admission.
    pub(super) fn mode(
        self,
        primary: bool,
        optical_idle: bool,
        ground: Ground,
        explicit_budget: bool,
    ) -> Mode {
        let Self::Interactive { adaptive } = self else {
            return Mode::Off;
        };
        if !primary || !optical_idle {
            return Mode::Off;
        }
        if explicit_budget {
            return Mode::Override;
        }
        match ground {
            Ground::Streamed => Mode::Observe,
            Ground::Catalog if adaptive => Mode::Active,
            _ => Mode::Off,
        }
    }
}

/// Area ceilings for an aspect-preserving OTW target.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Rung {
    /// Area of a 1440 × 810 view.
    #[default]
    High,
    /// Area of a 1280 × 720 view.
    Medium,
    /// Area of a 1024 × 576 view.
    Low,
}

impl Rung {
    /// Budget in physical pixels, independent of aspect ratio.
    pub(super) const fn pixels(self) -> u64 {
        match self {
            Self::High => 1440 * 810,
            Self::Medium => 1280 * 720,
            Self::Low => 1024 * 576,
        }
    }

    fn lower(self) -> Self {
        match self {
            Self::High => Self::Medium,
            Self::Medium | Self::Low => Self::Low,
        }
    }

    fn higher(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium | Self::High => Self::High,
        }
    }
}

/// Last published window measurements, stable between chrome updates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Performance {
    /// Measured display and scenery cadence.
    pub(crate) rates: Rates,
    /// Actual primary outside-view dimensions in pixels.
    pub(crate) size: [u32; 2],
    /// Whether the separate optical preview has no reader or queued exposure.
    pub(crate) optical_idle: bool,
    mode: Mode,
    rung: Rung,
}

impl Performance {
    /// Active area limit or the recommendation for an observed streaming flight.
    pub(crate) fn drs_label(self) -> &'static str {
        match (self.mode, self.rung) {
            (Mode::Off, _) => "DRS OFF",
            (Mode::Override, _) => "DRS FIXED OVERRIDE",
            (Mode::Observe, Rung::High) => "DRS OBSERVE  REC 810P",
            (Mode::Observe, Rung::Medium) => "DRS OBSERVE  REC 720P",
            (Mode::Observe, Rung::Low) => "DRS OBSERVE  REC 576P",
            (Mode::Active, Rung::High) => "DRS AUTO 810P",
            (Mode::Active, Rung::Medium) => "DRS AUTO 720P",
            (Mode::Active, Rung::Low) => "DRS AUTO 576P",
        }
    }
}

/// Resolution hysteresis and low-frequency statistics for one interactive eye.
#[derive(Default)]
pub(super) struct Quality {
    target: FrameTarget,
    mode: Mode,
    rung: Rung,
    requested: Rung,
    residence_s: f64,
    settling_s: f64,
    decision_s: f64,
    report_s: f64,
    overloaded: u8,
    healthy: u8,
    samples: Measurements,
    /// Last complete report for chrome and the paused flight tab.
    pub(super) report: Option<Performance>,
}

impl Quality {
    /// Judges frames against `target`, starting with an empty window.
    pub(super) fn follow(&mut self, target: FrameTarget) {
        self.target = target;
        self.restart_measurement();
    }

    /// Whether this session owns the pixel budget.
    fn active(&self) -> bool {
        self.mode == Mode::Active
    }

    /// Revoke authority and pending votes while the flight tab shows the last live sample.
    pub(super) fn suspend(&mut self) -> bool {
        let report = self.report;
        let refresh = self.configure(Mode::Off, true);
        self.report = report;
        refresh
    }

    /// A change in authority must never retain an eye at the old adaptive size.
    pub(super) fn configure(&mut self, mode: Mode, discontinuity: bool) -> bool {
        let refresh = self.active() != (mode == Mode::Active) || (self.active() && discontinuity);
        if mode != self.mode || discontinuity {
            self.mode = mode;
            self.rung = Rung::High;
            self.report = None;
            self.residence_s = 0.0;
            self.restart_measurement();
        }
        refresh
    }

    /// Discard mixed windows and pending votes after cadence changes, resize or stalls.
    pub(super) fn restart_measurement(&mut self) {
        self.requested = self.rung;
        self.samples.clear();
        self.settling_s = SETTLE_S;
        self.decision_s = 0.0;
        self.report_s = 0.0;
        self.overloaded = 0;
        self.healthy = 0;
    }

    /// Keep the existing split cadence while restoring pixels. Observation never
    /// influences the scenery clock or the terrain tiles it pins.
    pub(super) fn hold_split(&self) -> bool {
        self.active() && (self.rung != Rung::High || self.requested != Rung::High)
    }

    /// Commit a recommendation only on a scheduled world draw.
    pub(super) fn pixels(&mut self, baseline: u64, fresh: bool) -> u64 {
        if fresh && self.rung != self.requested {
            self.rung = self.requested;
            self.residence_s = 0.0;
            self.restart_measurement();
        }
        if self.active() {
            baseline.min(self.rung.pixels())
        } else {
            baseline
        }
    }

    /// Called only after the window compositor accepted the frame.
    pub(super) fn presented(&mut self, dt: f64, fresh: bool, size: [u32; 2], optical_idle: bool) {
        if !dt.is_finite() || dt <= 0.0 || dt > 0.15 {
            self.restart_measurement();
            return;
        }
        if !measurable(dt) {
            return;
        }
        // A new eye size is visible immediately. Hold its last measured rates
        // until the next report, excluding the reallocation and warmup.
        if let Some(report) = &mut self.report {
            report.rung = self.rung;
            report.size = size;
        }
        if self.settling_s > 1e-9 {
            self.settling_s = (self.settling_s - dt).max(0.0);
            return;
        }
        self.residence_s += dt;
        self.decision_s += dt;
        self.report_s += dt;
        self.samples.push(dt, fresh);
        let decide = self.decision_s >= WINDOW_S - 1e-9;
        if self.report_s < REPORT_S - 1e-9 && !decide {
            return;
        }
        self.report_s = 0.0;
        let rates = self.samples.rates(self.target);
        self.report = Some(Performance {
            rates,
            size,
            optical_idle,
            mode: self.mode,
            rung: self.rung,
        });
        if decide {
            self.decision_s = 0.0;
            self.consider(rates);
        }
    }

    fn consider(&mut self, rates: Rates) {
        if !matches!(self.mode, Mode::Active | Mode::Observe) || self.requested != self.rung {
            return;
        }
        let pressure = rates.p95_ms >= self.target.scaled(20.0) || rates.missed_pct >= 15.0;
        let clear = rates.p95_ms <= self.target.scaled(17.7)
            && rates.missed_pct <= 2.0
            && rates.scenery_hz >= 27.0;
        self.overloaded = if pressure && rates.scenery_hz > 0.0 {
            self.overloaded.saturating_add(1)
        } else {
            0
        };
        self.healthy = if clear {
            self.healthy.saturating_add(1)
        } else {
            0
        };
        if self.residence_s >= RESIDENCE_S - 1e-9 {
            if self.overloaded >= 2 {
                self.requested = self.rung.lower();
            } else if self.healthy >= 3 {
                self.requested = self.rung.higher();
            }
        }
    }
}
