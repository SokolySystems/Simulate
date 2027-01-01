//! Only simultaneous changes can implicate a static system. Never compare a
//! corrected height with a raw pressure altitude or carry GPS bias across sources.
use super::{Inputs, limits::*};
use crate::flight_phase::FlightPhase;

type Sample = (u64, f64);

#[derive(Clone, Copy)]
struct Heights {
    gps: f64,
    device: f64,
}

impl Heights {
    // Track only missing motion in this direction. Renew the reference at a
    // reversal or whenever pressure has kept up. Excess motion (e.g. suction)
    // can neither trigger isolation nor buy credit against a later seal.
    fn lagging(&mut self, next: Self, direction: f64, drift: f64) -> bool {
        let travel = direction * (next.gps - self.gps);
        let response = direction * (next.device - self.device);
        // Weather can explain slow pressure drift against the direction
        // of travel. It cannot explain GPS motion with a flat device.
        let drift = drift.min((-response).max(0.));
        let deficit = OUTSIDE * travel - response;
        if travel <= 0. || deficit <= drift {
            *self = next;
            return false;
        }
        self.device -= direction * drift;
        travel >= CABIN_TRAVEL_FT && deficit - drift > CABIN_SHORTFALL_FT
    }
}

struct Motion {
    last: u64,
    climb: Heights,
    descent: Heights,
}

impl Motion {
    fn isolated(&mut self, ms: u64, p: Heights) -> bool {
        // Only observations advance this allowance. Never forgive motion
        // across a data gap or count the same elapsed interval twice.
        let dt = ms.saturating_sub(self.last);
        self.last = self.last.max(ms);
        let drift = if dt <= FRESH_MS {
            WEATHER_FPM * dt as f64 / 60_000.
        } else {
            0.
        };
        let up = self.climb.lagging(p, 1., drift);
        let down = self.descent.lagging(p, -1., drift);
        up || down
    }
}

struct Recovery {
    last: u64,
    previous: Heights,
    start: Heights,
}

#[derive(Default)]
pub(super) struct Guard {
    motion: Option<Motion>,
    blocked: bool,
    recovery: Option<Recovery>,
    gps_device: Option<bool>,
    flying: bool,
}

impl Guard {
    pub(super) fn update(
        &mut self,
        i: &Inputs,
        device: Option<Sample>,
        gps: Option<Sample>,
    ) -> bool {
        if i.phase == FlightPhase::OnGround {
            // A provisional launch fix is not a cabin classification. Landing
            // ends the flight latch separately in Altimeter::observe_phase.
            *self = Self::default();
        }
        self.flying |= i.phase == FlightPhase::Airborne;
        if !self.flying && !i.moving {
            // An indoor phone often reports no speed, and its first heights
            // settle by hundreds of feet. That is not a cabin.
            *self = Self::default();
        }
        self.blocked |= i.pressurized;
        let Some(((t, d), (u, g))) = device
            .zip(gps)
            .filter(|((t, _), (u, _))| t.abs_diff(*u) <= MAX_SKEW_MS)
        else {
            return self.blocked;
        };
        if self
            .gps_device
            .replace(i.device_gps)
            .is_some_and(|old| old != i.device_gps)
        {
            self.motion = None;
            self.recovery = None;
        }
        let p = Heights { gps: g, device: d };
        let ms = t.max(u);
        let motion = self.motion.get_or_insert(Motion {
            last: ms,
            climb: p,
            descent: p,
        });
        if motion.isolated(ms, p) {
            self.blocked = true;
            self.recovery = None;
        } else if self.blocked && i.phase == FlightPhase::Airborne && t.abs_diff(u) <= PAIR_MS {
            self.relearn(t.min(u), p);
        }
        self.blocked
    }

    fn relearn(&mut self, now: u64, p: Heights) {
        let r = self.recovery.get_or_insert(Recovery {
            last: now,
            start: p,
            previous: p,
        });
        let climb = p.gps - r.start.gps;
        // A rapid equalization is not part of the following climb.
        let excess = (p.device - r.previous.device) - (p.gps - r.previous.gps);
        if now.checked_sub(r.last).is_none_or(|dt| dt > GAP_MS)
            || climb < 0.
            || excess > CABIN_SHORTFALL_FT
        {
            r.start = p;
        } else if climb >= LEARNING_CLIMB_FT {
            if p.device - r.start.device >= OUTSIDE * climb {
                self.blocked = false;
            }
            self.recovery = None;
            return;
        }
        r.last = now;
        r.previous = p;
    }
}

#[derive(Clone, Copy)]
struct Pair {
    ms: u64,
    panel: f64,
    device: f64,
    gps: Option<f64>,
}

impl Pair {
    fn offset(self) -> f64 {
        self.device - self.panel
    }

    fn aligned(panel: Option<Sample>, device: Option<Sample>, gps: Option<Sample>) -> Option<Self> {
        let ((p, panel), (d, device)) = panel.zip(device)?;
        if p.abs_diff(d) > PAIR_MS {
            return None;
        }
        let gps = gps
            .filter(|(g, _)| g.abs_diff(p) <= PAIR_MS && g.abs_diff(d) <= PAIR_MS)
            .map(|g| g.1);
        Some(Self {
            ms: p.min(d),
            panel,
            device,
            gps,
        })
    }
}

struct Parked {
    start: u64,
    last: u64,
    samples: u64,
    mean: f64,
    low: (f64, f64),
    high: (f64, f64),
}

impl Parked {
    fn new(p: Pair) -> Self {
        let levels = (p.panel, p.device);
        Self {
            start: p.ms,
            last: p.ms,
            samples: 1,
            mean: p.offset(),
            low: levels,
            high: levels,
        }
    }

    fn learn(&mut self, p: Pair) -> Option<f64> {
        self.low = (self.low.0.min(p.panel), self.low.1.min(p.device));
        self.high = (self.high.0.max(p.panel), self.high.1.max(p.device));
        if self.high.0 - self.low.0 > STEADY_FT || self.high.1 - self.low.1 > STEADY_FT {
            *self = Self::new(p);
        }
        if p.ms > self.last {
            self.last = p.ms;
            self.samples = self.samples.wrapping_add(1);
            self.mean += (p.offset() - self.mean) / self.samples as f64;
        }
        (p.ms.saturating_sub(self.start) >= DWELL_MS).then_some(self.mean)
    }
}

#[derive(Default)]
pub(super) struct Comparison {
    parked: Option<Parked>,
    baseline: Option<Pair>,
    parked_offset: Option<f64>,
    gps_device: Option<bool>,
    previous: Option<u64>,
    last_triple: Option<u64>,
    since: Option<u64>,
    dismissed: bool,
    visible: Option<(u64, f64)>,
    airborne: bool,
    pub(super) panel_supported: bool,
}

impl Comparison {
    pub(super) fn acknowledge(&mut self) {
        self.dismissed = true;
    }

    pub(super) fn update(
        &mut self,
        i: &Inputs,
        panel: Option<Sample>,
        device: Option<Sample>,
        gps: Option<Sample>,
        blocked: bool,
    ) -> Option<f64> {
        self.panel_supported = false;
        let air = i.phase == FlightPhase::Airborne;
        let parked = i.phase == FlightPhase::OnGround && i.parked;
        if self.airborne != air {
            self.interrupt();
            self.dismissed = false;
            self.airborne = air;
        }
        if !parked {
            self.parked = None;
        }
        let aligned = Pair::aligned(panel, device, gps);
        if aligned.is_none() || (air && aligned.is_some_and(|p| p.gps.is_none())) {
            let inputs_live = panel.is_some()
                && device.is_some()
                && (parked || (air && gps.is_some() && self.gps_device == Some(i.device_gps)));
            // An intermediate frame between members of a burst cannot decide
            // a new event. Keep a previously qualified one only while valid.
            return self
                .visible
                .filter(|(ms, _)| {
                    inputs_live
                        && !blocked
                        && !self.dismissed
                        && i.now.checked_sub(*ms).is_some_and(|dt| dt <= GAP_MS)
                })
                .map(|v| v.1);
        }
        self.visible = None;
        let p = aligned?;
        if self
            .previous
            .is_some_and(|t| p.ms.checked_sub(t).is_none_or(|dt| dt > GAP_MS))
        {
            self.interrupt();
        }
        self.previous = Some(p.ms);
        if p.gps.is_some()
            && self
                .gps_device
                .replace(i.device_gps)
                .is_some_and(|old| old != i.device_gps)
        {
            if let Some(base) = &mut self.baseline {
                base.gps = None;
            }
            self.since = None;
        }
        if parked && !blocked {
            if let Some(mean) = self.parked.get_or_insert_with(|| Parked::new(p)).learn(p) {
                self.parked_offset = Some(mean);
                if p.gps.is_some() {
                    self.baseline = Some(p);
                }
            }
            return self.event(p.ms, p.offset(), PARKED_FT, true);
        }
        if !air {
            self.since = None;
            return None;
        }
        self.in_flight(p, blocked)
    }

    fn interrupt(&mut self) {
        self.since = None;
        self.parked = None;
    }

    fn in_flight(&mut self, p: Pair, blocked: bool) -> Option<f64> {
        let shift = p.offset() - self.parked_offset?;
        // A parked offset needs only the two pressures. GPS may join later.
        if self.baseline.is_none_or(|b| b.gps.is_none()) && p.gps.is_some() {
            self.baseline = Some(p);
        }
        let base = self.baseline?;
        // A GPS sample from this burst may arrive on the next frame. Time
        // continuity from complete triples, never from the intermediate polls.
        if self
            .last_triple
            .is_none_or(|t| p.ms.saturating_sub(t) > GAP_MS)
        {
            self.since = None;
        }
        let (g, g0) = p.gps.zip(base.gps)?;
        self.last_triple = Some(p.ms);
        let panel_error = ((p.panel - base.panel) - (g - g0)).abs();
        let device_error = ((p.device - base.device) - (g - g0)).abs();
        self.panel_supported =
            shift.abs() > SHIFT_FT && device_error - panel_error >= GPS_MARGIN_FT;
        self.event(
            p.ms,
            shift,
            SHIFT_FT,
            !blocked && panel_error - device_error >= GPS_MARGIN_FT,
        )
    }

    fn event(&mut self, ms: u64, diff: f64, limit: f64, supported: bool) -> Option<f64> {
        // Ignore inverse-atmosphere round-off at the exact decision boundary.
        if diff.abs() <= limit + 1e-6 {
            self.since = None;
            self.dismissed = false;
        } else if !supported {
            self.since = None;
        } else if ms.saturating_sub(*self.since.get_or_insert(ms)) >= DWELL_MS && !self.dismissed {
            let value = diff.abs().round();
            self.visible = Some((ms, value));
            return Some(value);
        }
        None
    }
}
