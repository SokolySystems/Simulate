//! Startup and teleport scenery warmup gate: holds flight paused while Online / Google 3D
//! Tiles scenery streams in, shows live progress, and releases when ready or skipped.

use sim_geo::BodyEllipsoid;
use sim_maplibre::{GoogleTilesProgress, GoogleTilesStatus};
use tracing::info;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use super::FlightApp;
use crate::cockpit_rig::CockpitRig;
use crate::esc_menu::{LoadingChrome, SceneryMode, flight_chrome_design, hit_loading_action};

/// Fallback ceiling (seconds) while waiting on initial Google 3D Tiles streaming.
const GOOGLE_WARMUP_TIMEOUT_S: f64 = 15.0;
/// Fallback ceiling (seconds) while waiting on non-Google Online terrain tiles.
const ONLINE_TERRAIN_TIMEOUT_S: f64 = 8.0;
/// Minimum dwell (seconds) before Online non-Google terrain can report settled.
const MIN_TERRAIN_WARMUP_S: f64 = 0.6;
/// Consecutive quiet frames required before Online non-Google terrain reports ready.
const SETTLED_FRAMES_NEEDED: u8 = 6;

/// Pure warmup state machine independent of windowing or GPU state.
#[derive(Debug, Default)]
pub(super) struct SceneryWarmup {
    phase: WarmupPhase,
}

#[derive(Debug, Default)]
enum WarmupPhase {
    #[default]
    Inactive,
    Loading {
        elapsed_s: f64,
        progress: f32,
        settled_frames: u8,
        google_active: bool,
        title: String,
        detail: String,
    },
    Ready {
        detail: String,
    },
}

impl SceneryWarmup {
    pub(super) const fn is_holding(&self) -> bool {
        !matches!(self.phase, WarmupPhase::Inactive)
    }

    pub(super) const fn is_ready(&self) -> bool {
        matches!(self.phase, WarmupPhase::Ready { .. })
    }

    pub(super) fn arm(&mut self, google_active: bool) {
        let (title, detail) = if google_active {
            ("LOADING 3D SCENERY", "CONNECTING TO GOOGLE 3D TILES...")
        } else {
            ("LOADING ONLINE SCENERY", "STREAMING TERRAIN & IMAGERY...")
        };
        self.phase = WarmupPhase::Loading {
            elapsed_s: 0.0,
            progress: 0.05,
            settled_frames: 0,
            google_active,
            title: title.to_owned(),
            detail: detail.to_owned(),
        };
    }

    pub(super) fn dismiss(&mut self) {
        self.phase = WarmupPhase::Inactive;
    }

    pub(super) fn step(
        &mut self,
        delta_s: f64,
        google_status: &GoogleTilesStatus,
        google_progress: Option<GoogleTilesProgress>,
        terrain_busy: bool,
    ) {
        let WarmupPhase::Loading {
            elapsed_s,
            progress,
            settled_frames,
            google_active,
            detail,
            ..
        } = &mut self.phase
        else {
            return;
        };
        let dt = if delta_s.is_finite() {
            delta_s.clamp(0.0, 0.25)
        } else {
            0.0
        };
        *elapsed_s += dt;

        if *google_active {
            if let Some(next_ready) =
                step_google(*elapsed_s, progress, detail, google_status, google_progress)
            {
                self.phase = WarmupPhase::Ready { detail: next_ready };
            }
            return;
        }

        *settled_frames = if terrain_busy {
            0
        } else {
            settled_frames.saturating_add(1)
        };
        let time_ramp = 0.10 + 0.80 * (*elapsed_s / ONLINE_TERRAIN_TIMEOUT_S) as f32;
        let settle_floor = if *settled_frames > 0 { 0.92 } else { 0.0 };
        *progress = progress.max(time_ramp.max(settle_floor).clamp(0.05, 0.99));
        *detail = if *settled_frames > 0 {
            "TERRAIN & IMAGERY SETTLING...".to_owned()
        } else {
            "STREAMING TERRAIN & IMAGERY...".to_owned()
        };
        let done = (*elapsed_s >= MIN_TERRAIN_WARMUP_S && *settled_frames >= SETTLED_FRAMES_NEEDED)
            || *elapsed_s >= ONLINE_TERRAIN_TIMEOUT_S;
        if done {
            self.phase = WarmupPhase::Ready {
                detail: "TERRAIN & IMAGERY READY".to_owned(),
            };
        }
    }

    pub(super) fn chrome(&self) -> Option<LoadingChrome> {
        match &self.phase {
            WarmupPhase::Inactive => None,
            WarmupPhase::Loading {
                progress,
                title,
                detail,
                ..
            } => Some(LoadingChrome {
                title: title.clone(),
                detail: detail.clone(),
                action: "FLY NOW (SPACE)".to_owned(),
                progress_pct: (progress * 100.0).round().clamp(0.0, 99.0) as u8,
                ready: false,
            }),
            WarmupPhase::Ready { detail } => Some(LoadingChrome {
                title: "SCENERY READY".to_owned(),
                detail: detail.clone(),
                action: "START FLIGHT (SPACE / ENTER)".to_owned(),
                progress_pct: 100,
                ready: true,
            }),
        }
    }
}

fn step_google(
    elapsed_s: f64,
    progress: &mut f32,
    detail: &mut String,
    google_status: &GoogleTilesStatus,
    google_progress: Option<GoogleTilesProgress>,
) -> Option<String> {
    if matches!(google_status, GoogleTilesStatus::Error { .. }) {
        return Some("3D TILES UNAVAILABLE - TERRAIN FALLBACK".to_owned());
    }
    let Some(gp) = google_progress else {
        if elapsed_s >= ONLINE_TERRAIN_TIMEOUT_S {
            return Some("SCENERY READY".to_owned());
        }
        return None;
    };
    *progress = progress.max(gp.progress.clamp(0.05, 1.0));
    *detail = if gp.drawn_tiles == 0 {
        "LOADING 3D TILESET INDEX...".to_owned()
    } else {
        format!(
            "{} TILES READY - {} FOREGROUND PENDING",
            gp.drawn_tiles, gp.foreground_pending
        )
    };
    if gp.ready || elapsed_s >= GOOGLE_WARMUP_TIMEOUT_S {
        let summary = if gp.drawn_tiles > 0 {
            format!("{} 3D TILES READY", gp.drawn_tiles)
        } else {
            "SCENERY READY".to_owned()
        };
        return Some(summary);
    }
    None
}

impl FlightApp {
    /// Arms startup/teleport scenery warmup when Online Earth scenery is active on the main
    /// window (never in Offline catalog mode, Lunar/Space worlds, or page/split-panel views).
    pub(super) fn arm_scenery_warmup(&mut self) {
        let earth = self.flight.world().body() == BodyEllipsoid::WGS84;
        let eligible = self.cockpit_rig.is_some()
            && self.hub.scenery == SceneryMode::Online
            && earth
            && !self.flight.in_space()
            && self.page_map.is_none()
            && self.panels.is_none()
            && !self.flight.shows_page();
        if eligible {
            self.warmup.arm(self.google_key_active());
        } else {
            self.warmup.dismiss();
        }
    }

    /// Advances scenery warmup tracking using the latest rendered map and Google 3D Tiles state.
    pub(super) fn step_scenery_warmup(&mut self, elapsed_s: f64) {
        if !self.warmup.is_holding() || self.esc_menu.is_open() {
            return;
        }
        if self.hub.scenery != SceneryMode::Online
            || self.flight.world().body() != BodyEllipsoid::WGS84
            || self.flight.in_space()
        {
            self.warmup.dismiss();
            return;
        }
        let google_status = self.google_3dtiles_status();
        let google_progress = self
            .cockpit_rig
            .as_ref()
            .and_then(CockpitRig::google_3dtiles_progress);
        let terrain_busy = self
            .cockpit_rig
            .as_ref()
            .and_then(CockpitRig::maps)
            .is_some_and(|m| m.truth().needs_redraw());
        self.warmup
            .step(elapsed_s, &google_status, google_progress, terrain_busy);
    }

    pub(super) fn loading_chrome(&self) -> Option<LoadingChrome> {
        (!self.esc_menu.is_open())
            .then(|| self.warmup.chrome())
            .flatten()
    }

    pub(super) fn dismiss_warmup(&mut self) {
        if !self.warmup.is_holding() {
            return;
        }
        self.warmup.dismiss();
        self.flight.note_wall_break();
        info!("scenery warmup dismissed; flight active");
    }

    pub(super) fn handle_warmup_key(&mut self, event: &KeyEvent) -> bool {
        if !self.warmup.is_holding() || event.state != ElementState::Pressed || event.repeat {
            return false;
        }
        if matches!(
            event.physical_key,
            PhysicalKey::Code(KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter)
        ) {
            self.dismiss_warmup();
            return true;
        }
        false
    }

    pub(super) fn warmup_pressed(&mut self) -> bool {
        if !self.warmup.is_holding() {
            return false;
        }
        let surface_px = self.surface_size();
        let efb = self.efb_chrome();
        let design = flight_chrome_design(efb.as_ref(), surface_px);
        if hit_loading_action(self.cursor_px, surface_px, design, self.warmup.is_ready()) {
            self.dismiss_warmup();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use sim_maplibre::{GoogleTilesProgress, GoogleTilesStatus};

    use super::{
        MIN_TERRAIN_WARMUP_S, ONLINE_TERRAIN_TIMEOUT_S, SETTLED_FRAMES_NEEDED, SceneryWarmup,
    };

    fn gp(
        progress: f32,
        drawn_tiles: usize,
        fg_pending: usize,
        ready: bool,
    ) -> GoogleTilesProgress {
        GoogleTilesProgress {
            progress,
            loaded_tiles: drawn_tiles,
            drawn_tiles,
            primary_pending: fg_pending,
            foreground_pending: fg_pending,
            ready,
        }
    }

    #[test]
    fn google_warmup_is_monotonic_and_releases_when_ready() {
        let mut w = SceneryWarmup::default();
        assert!(!w.is_holding());
        w.arm(true);
        assert!(w.is_holding());
        assert!(!w.is_ready());

        let active = GoogleTilesStatus::Connecting;
        w.step(0.1, &active, Some(gp(0.45, 12, 8, false)), true);
        let pct_mid = w.chrome().map_or(0, |c| c.progress_pct);
        assert_eq!(pct_mid, 45);
        assert!(!w.is_ready());

        // Temporary dip in progress estimate must never move the bar backward.
        w.step(0.1, &active, Some(gp(0.20, 12, 20, false)), true);
        assert_eq!(w.chrome().map_or(0, |c| c.progress_pct), 45);

        w.step(0.1, &active, Some(gp(1.0, 42, 0, true)), false);
        assert!(w.is_ready());
        let ready = w.chrome();
        assert!(
            ready
                .as_ref()
                .is_some_and(|c| c.ready && c.progress_pct == 100)
        );

        w.dismiss();
        assert!(!w.is_holding());
        assert!(w.chrome().is_none());
    }

    #[test]
    fn google_error_transitions_immediately_to_ready_fallback() {
        let mut w = SceneryWarmup::default();
        w.arm(true);
        w.step(
            0.05,
            &GoogleTilesStatus::Error {
                message: "forbidden".to_owned(),
            },
            Some(gp(1.0, 0, 0, true)),
            false,
        );
        assert!(w.is_ready());
        assert!(
            w.chrome()
                .is_some_and(|c| c.ready && c.detail.contains("FALLBACK"))
        );
    }

    #[test]
    fn online_terrain_settles_after_quiet_frames_or_timeout() {
        let mut w = SceneryWarmup::default();
        w.arm(false);
        for _ in 0..SETTLED_FRAMES_NEEDED {
            w.step(0.05, &GoogleTilesStatus::Disabled, None, false);
        }
        assert!(!w.is_ready());

        w.step(
            MIN_TERRAIN_WARMUP_S,
            &GoogleTilesStatus::Disabled,
            None,
            true,
        );
        assert!(!w.is_ready());
        for _ in 0..SETTLED_FRAMES_NEEDED {
            w.step(0.02, &GoogleTilesStatus::Disabled, None, false);
        }
        assert!(w.is_ready());

        let mut timeout_w = SceneryWarmup::default();
        timeout_w.arm(false);
        let steps = (ONLINE_TERRAIN_TIMEOUT_S / 0.25).ceil() as usize + 4;
        for _ in 0..steps {
            timeout_w.step(0.25, &GoogleTilesStatus::Disabled, None, true);
        }
        assert!(timeout_w.is_ready());
    }
}
