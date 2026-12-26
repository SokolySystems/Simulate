//! The display clock drives flight and instruments. Only a rendered outside
//! view may be retained. The optical sensor keeps its own exposure clock.

#[cfg(test)]
mod coordination;
mod display;
mod measurements;
mod quality;

use crate::flight::Flight;
use crate::map_rig::{MapFrameInput, MapLibreRig, WindowFrame};
use display::FrameTarget;
use quality::{Authorization, Ground, Mode, Quality, RESIDENCE_S, Rung};
pub(crate) use quality::{Performance, PresentationSettings};
use sim_core::SensorExposureEvent;
use sim_geo::BodyEllipsoid;
use sim_render::Camera;
use sim_scenario::OperatorViewportMode;

// The high tier retains its 960 px wide cloud pass at 1440 px.
const SPLIT_PIXELS: u64 = Rung::High.pixels();
const SCENERY_PERIOD_S: f64 = 1.0 / 30.0;
#[cfg(test)]
const DISPLAY_PERIOD_S: f64 = 1.0 / 60.0;

#[derive(Clone, Copy)]
struct Eye {
    mode: OperatorViewportMode,
    size: [u32; 2],
    camera: Camera,
    interior: bool,
    epoch: u32,
}

impl Eye {
    fn compatible(self, next: Self) -> bool {
        self.mode == next.mode
            && self.size == next.size
            && self.interior == next.interior
            && self.epoch == next.epoch
            && self.camera.fov_y_rad == next.camera.fov_y_rad
            && self.camera.near_m == next.camera.near_m
            && self
                .camera
                .pose
                .orientation
                .dot(next.camera.pose.orientation)
                .abs()
                > 0.9998
            && self
                .camera
                .pose
                .position_ecef
                .distance_squared(next.camera.pose.position_ecef)
                < 100.0
    }
}

#[derive(Clone, Copy)]
struct Refresh {
    seconds: f64,
    authority: Authorization,
}

#[derive(Clone, Copy, PartialEq)]
struct Session {
    epoch: u32,
    size: [u32; 2],
    mode: OperatorViewportMode,
    optical_idle: bool,
}

/// Per-window scheduling state. The capture queue survives wall-clock breaks.
#[derive(Default)]
pub(super) struct Presentation {
    /// Demand for the independent optical slot.
    pub(super) sensor_policy: super::SensorRenderPolicy,
    offered: Option<Refresh>,
    session: Option<Session>,
    submitted: Option<(f64, WindowFrame)>,
    quality: Quality,
    probe_delay_s: f64,
    force_refresh: bool,
    /// How long a frame may take on the display of the window, and whether it was asked.
    target: FrameTarget,
    display_known: bool,
    /// Whether the hardware tier or operator requests split cadence permanently.
    pub(super) limit: bool,
    explicit_pixels: Option<u64>,
    eye: Option<Eye>,
    clock: SceneryClock,
    pending: Option<SensorExposureEvent>,
}

impl super::CockpitRig {
    /// Offers one real display refresh. Batch renderers keep one world image
    /// per requested frame unless they explicitly exercise the live clock.
    pub(crate) fn offer_display_refresh(&mut self, wall_s: f64) {
        self.presentation.offered = Some(Refresh {
            seconds: wall_s,
            authority: Authorization::Disabled,
        });
    }

    /// Upgrade just this refresh. A clock offer alone (including a verification
    /// harness replaying the panel cadence) never enables adaptive rendering.
    pub(crate) fn authorize_live_presentation(&mut self, adaptive: bool) {
        if let Some(refresh) = &mut self.presentation.offered {
            refresh.authority = Authorization::Interactive { adaptive };
        }
    }

    /// A skipped swapchain acquisition does not count as a displayed world.
    pub(crate) fn finish_display_refresh(&mut self, presented: bool) {
        let state = &mut self.presentation;
        if let Some((dt, frame)) = state.submitted.take()
            && let Some(session) = state.session
        {
            if presented {
                state
                    .quality
                    .presented(dt, frame.fresh, frame.size, session.optical_idle);
            } else {
                state.quality.restart_measurement();
            }
        }
    }

    /// Last live report, frozen while the ESC menu pauses the simulation.
    pub(crate) fn performance(&self) -> Option<Performance> {
        self.presentation.quality.report
    }

    /// The live overlay is hidden when the presentation clock is suspended.
    pub(crate) fn live_performance(&self) -> Option<Performance> {
        self.presentation.session.and(self.performance())
    }
}

impl Presentation {
    /// Measures against `target` from now on.
    fn follow(&mut self, target: FrameTarget) {
        if self.target != target {
            self.target = target;
            self.clock = SceneryClock::default();
            self.quality.follow(target);
        }
    }

    /// A staggered exposure is still required even if its reader just detached.
    pub(super) fn has_pending_exposure(&self) -> bool {
        self.pending.is_some()
    }

    /// Drop all window state except any optical work still due.
    pub(super) fn invalidate_window(&mut self) {
        self.clock = SceneryClock::default();
        self.offered = None;
        self.session = None;
        self.submitted = None;
        self.probe_delay_s = 0.0;
        self.quality.configure(Mode::Off, true);
        self.force_refresh = true;
    }

    /// Use the existing panel limits and preserve explicit pixel overrides.
    pub(super) fn for_display(handheld: bool) -> Self {
        let cap = cfg!(not(target_arch = "wasm32"))
            && std::env::var("SIMULATE_SCENERY_HZ").as_deref() == Ok("30");
        let explicit_pixels = std::env::var("SIMULATE_SCENERY_MAX_PIXELS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map(|pixels| if pixels == 0 { u64::MAX } else { pixels });
        Self {
            explicit_pixels,
            limit: handheld || cap,
            ..Self::default()
        }
    }

    fn configure_display(
        &mut self,
        refresh: Refresh,
        input: &MapFrameInput<'_>,
        flight: &Flight,
        preview_idle: bool,
        maps: &MapLibreRig,
    ) -> Option<f64> {
        let viewport = input.supervisor.viewport_mode();
        let measured = refresh.authority != Authorization::Disabled
            && flight.world().body() == BodyEllipsoid::WGS84
            && !flight.in_space()
            && !flight.shows_page()
            && flight.rewind_offset_s() == 0.0
            && viewport != OperatorViewportMode::ChartMap;
        let primary = measured && primary_eye(viewport, input.extra_camera_slots.len());
        let ground = if maps.uses_live_ground() {
            Ground::Streamed
        } else if maps.catalog_backed() {
            Ground::Catalog
        } else {
            Ground::Unavailable
        };
        let mode = refresh.authority.mode(
            primary,
            preview_idle,
            ground,
            self.explicit_pixels.is_some(),
        );
        let next = measured.then_some(Session {
            epoch: flight.discontinuity(),
            size: input.surface_size,
            mode: viewport,
            optical_idle: preview_idle,
        });
        let changed = self.session != next;
        self.session = next;
        if changed || mode != Mode::Active {
            self.probe_delay_s = 0.0;
        }
        self.force_refresh |= self.quality.configure(mode, changed || !measured);
        next.map(|_| refresh.seconds)
    }

    /// Stage the measured draw until the swapchain confirms presentation.
    pub(super) fn submitted(&mut self, interval: Option<f64>, frame: Option<WindowFrame>) {
        self.submitted = interval.zip(frame);
    }

    /// Preserve the stamped optical exposure while staggering its GPU work
    /// with the world. Only the interactive window can delay that work, and
    /// never by more than one refresh. Replays and sensor views are immediate.
    pub(super) fn schedule(
        &mut self,
        input: &mut MapFrameInput<'_>,
        flight: &Flight,
        preview_idle: bool,
        maps: &MapLibreRig,
    ) -> (Option<SensorExposureEvent>, Option<f64>) {
        let epoch = flight.discontinuity();
        let mode = input.supervisor.viewport_mode();
        let wall = self.offered.take();
        self.submitted = None;
        let interval = wall
            .and_then(|refresh| self.configure_display(refresh, input, flight, preview_idle, maps));
        input.reset_scenery_history = std::mem::take(&mut self.force_refresh);
        let latest = input
            .sensor_exposures
            .last()
            .copied()
            .filter(|_| !preview_idle);
        let pending = self
            .pending
            .take()
            .filter(|_| self.eye.is_some_and(|e| e.epoch == epoch));
        if !matches!(
            mode,
            OperatorViewportMode::Cockpit | OperatorViewportMode::HudForward
        ) || wall.is_none()
        {
            self.eye = None;
            self.clock = SceneryClock::default();
            if wall.is_none() {
                // Paused ESC frames use the baseline and keep the last report.
                // The next live session starts with an empty measurement window.
                self.session = None;
                input.reset_scenery_history |= self.quality.suspend();
                self.probe_delay_s = 0.0;
            }
            return (latest.or(pending), interval);
        }
        let next = Eye {
            mode,
            size: input.surface_size,
            camera: input.otw_camera,
            interior: input.show_cockpit_interior,
            epoch,
        };
        let valid =
            !input.reset_scenery_history && self.eye.is_some_and(|eye| eye.compatible(next));
        let dt = wall.map_or(0.0, |refresh| refresh.seconds);
        let (reuse, limited) = self.scenery_cadence(dt, valid);
        let split = limited && valid && dt < SCENERY_PERIOD_S;
        // Pick the phase once from the 30 Hz exposure clock, even if the GPU
        // preview is idle. Attaching a reader must not move a scenery deadline.
        // At 250 Hz two exposures can arrive on adjacent 60 Hz refreshes.
        let align = split && !input.sensor_exposures.is_empty() && !self.clock.aligned;
        if align {
            self.clock.aligned = true;
            self.clock.elapsed = dt;
            self.clock.retained = true;
        }
        input.retain_scenery = reuse || align;
        let baseline = if limited {
            self.explicit_pixels.unwrap_or(SPLIT_PIXELS)
        } else {
            input.scenery_pixels
        };
        let commit = !input.retain_scenery && quality::measurable(dt);
        input.scenery_pixels = self.quality.pixels(baseline, commit);
        if !input.retain_scenery {
            self.eye = Some(next);
        }
        let exposure = if split && (pending.is_some() || !input.retain_scenery) {
            self.pending = latest;
            pending
        } else {
            latest.or(pending)
        };
        (exposure, interval)
    }

    fn scenery_cadence(&mut self, dt: f64, valid: bool) -> (bool, bool) {
        let was_limited = self.limit || self.clock.limited_s > 0.0 || self.probe_delay_s > 0.0;
        // Keep the normal clock counting down independently. Revoking live
        // authority can then remove the DRS hold without extending its baseline.
        if self.quality.hold_split() && was_limited {
            self.probe_delay_s = RESIDENCE_S;
        } else if quality::measurable(dt) {
            self.probe_delay_s = (self.probe_delay_s - dt).max(0.0);
        }
        let capped = self.limit || self.probe_delay_s > 0.0;
        let reuse = self.clock.retain(dt, capped, valid, self.target);
        let limited = capped || self.clock.limited_s > 0.0;
        if limited != was_limited {
            self.quality.restart_measurement();
        }
        (reuse, limited)
    }
}

fn primary_eye(mode: OperatorViewportMode, extra_views: usize) -> bool {
    extra_views == 0
        && matches!(
            mode,
            OperatorViewportMode::Cockpit | OperatorViewportMode::HudForward
        )
}

#[derive(Default)]
struct SceneryClock {
    elapsed: f64,
    missed: f64,
    limited_s: f64,
    retained: bool,
    aligned: bool,
    slow_display: bool,
}

impl SceneryClock {
    fn retain(&mut self, dt: f64, limit: bool, valid: bool, target: FrameTarget) -> bool {
        if !dt.is_finite() || dt <= 0.0 || dt > 0.15 {
            *self = Self::default();
            return false;
        }
        // Occasional missed refreshes during tile loads must not cut the
        // scenery cadence indefinitely. Probe full rate after sustained recovery.
        if self.limited_s > 0.0 {
            self.limited_s = (self.limited_s - dt).max(0.0);
        } else {
            let excess = (dt - target.seconds() - 0.00025).clamp(-0.004, 0.008);
            self.missed = (self.missed * 0.98 + excess).max(0.0);
            if self.missed > 0.020 {
                self.limited_s = 8.0;
                self.missed = 0.0;
            }
        }
        if !valid || (!limit && self.limited_s == 0.0) {
            self.elapsed = 0.0;
            self.retained = false;
            self.aligned = false;
            return false;
        }
        // Carry fractional overshoot to avoid drifting to 20 Hz when a
        // 60 Hz display alternates just above and below 16.67 ms.
        self.elapsed += dt;
        // If every full frame already takes 33 ms, a deadline alone would
        // always request another full frame. Give the panel a chance to
        // catch up first. Don't accumulate a debt of missed scenery frames.
        // A real 30 Hz display also runs slowly on the lightweight frame.
        // Keep the world at display rate until faster refreshes resume.
        if dt + 0.002 < SCENERY_PERIOD_S {
            self.slow_display = false;
        } else if self.retained {
            self.slow_display = true;
        }
        if (!self.retained && !self.slow_display) || self.elapsed + 0.002 < SCENERY_PERIOD_S {
            self.retained = true;
            self.elapsed = self.elapsed.min(SCENERY_PERIOD_S);
            return true;
        }
        self.retained = false;
        self.elapsed = (self.elapsed - SCENERY_PERIOD_S).min(target.seconds());
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refreshing_panels_does_not_multiply_scenery_work() {
        for hz in [60_u32, 90, 120, 144] {
            let mut clock = SceneryClock::default();
            let fresh = (0..hz * 10)
                .filter(|&n| {
                    let jitter = if n % 2 == 0 { -0.0008 } else { 0.0008 };
                    !clock.retain(
                        1.0 / f64::from(hz) + jitter,
                        true,
                        n != 0,
                        FrameTarget::default(),
                    )
                })
                .count();
            assert_eq!(fresh, 300);
        }
    }

    #[test]
    fn a_slow_world_cannot_starve_the_first_panel_refresh() {
        let mut clock = SceneryClock::default();
        assert!((0..5).any(|_| clock.retain(0.034, false, true, FrameTarget::default())));
        for _ in 0..90 {
            assert!(!clock.retain(0.003, false, true, FrameTarget::default()));
            assert!(clock.retain(0.034, false, true, FrameTarget::default()));
        }
        assert!(!clock.retain(0.003, false, false, FrameTarget::default()));
        assert!(clock.retain(DISPLAY_PERIOD_S, false, true, FrameTarget::default()));
    }

    #[test]
    fn a_thirty_hz_display_does_not_get_halved_again() {
        let mut clock = SceneryClock::default();
        let updates = (0..60)
            .filter(|_| !clock.retain(SCENERY_PERIOD_S, true, true, FrameTarget::default()))
            .count();
        assert_eq!(updates, 59);
        assert!(clock.retain(DISPLAY_PERIOD_S, true, true, FrameTarget::default()));
    }

    #[test]
    fn sustained_fifty_five_hz_is_already_too_slow_for_the_panel() {
        let mut clock = SceneryClock::default();
        assert!((0..40).any(|_| clock.retain(1.0 / 55.0, false, true, FrameTarget::default())));
    }

    #[test]
    fn overload_yields_to_instruments_and_recovers() {
        let mut clock = SceneryClock::default();
        assert!((0..60).all(|_| !clock.retain(
            DISPLAY_PERIOD_S,
            false,
            true,
            FrameTarget::default()
        )));
        assert!((0..8).any(|_| clock.retain(0.023, false, true, FrameTarget::default())));
        assert!(!clock.retain(0.008, false, false, FrameTarget::default()));
        assert!(clock.retain(0.008, false, true, FrameTarget::default()));
        for _ in 0..600 {
            clock.retain(DISPLAY_PERIOD_S, false, true, FrameTarget::default());
        }
        assert!(!clock.retain(DISPLAY_PERIOD_S, false, true, FrameTarget::default()));
        assert!(!clock.retain(f64::NAN, true, true, FrameTarget::default()));
    }
}
