//! Cockpit overlay, interior visibility, and viewport mode toggle methods.

use sim_scenario::OperatorViewportMode;

use super::CockpitRig;

impl CockpitRig {
    /// Whether either the docked PFD or HSI is shown.
    #[must_use]
    pub const fn shows_instruments(&self) -> bool {
        self.show_pfd || self.show_hsi
    }

    /// Toggles both docked PFD and HSI panels together (`H`).
    pub fn toggle_instruments(&mut self) -> bool {
        let next = !self.shows_instruments();
        self.set_show_instruments(next);
        next
    }

    /// Explicitly shows or hides both docked PFD and HSI panels.
    pub fn set_show_instruments(&mut self, visible: bool) {
        self.show_pfd = visible;
        self.show_hsi = visible;
        if !visible {
            self.allow_efb_solo = false;
        }
    }

    /// Toggles the conformal HUD overlay on or off (`U`).
    pub fn toggle_conformal_hud(&mut self) -> bool {
        self.show_conformal_hud = !self.show_conformal_hud;
        self.show_conformal_hud
    }

    /// Explicitly shows or hides the conformal HUD overlay.
    pub fn set_show_conformal_hud(&mut self, visible: bool) {
        self.show_conformal_hud = visible;
    }

    /// Whether the conformal HUD should be synthesized for `viewport_mode` this frame.
    #[must_use]
    pub const fn should_show_hud(&self, viewport_mode: OperatorViewportMode) -> bool {
        self.show_conformal_hud
            && matches!(
                viewport_mode,
                OperatorViewportMode::Cockpit | OperatorViewportMode::HudForward
            )
            && self.sources.avionics
    }

    /// Whether the docked PFD panel (and SVS underlay) is currently shown.
    #[must_use]
    pub const fn shows_pfd(&self) -> bool {
        self.show_pfd
    }

    /// Toggles the docked PFD panel independently of the HSI and HUD.
    pub fn toggle_pfd(&mut self) -> bool {
        self.show_pfd = !self.show_pfd;
        if !self.shows_instruments() {
            self.allow_efb_solo = false;
        }
        self.show_pfd
    }

    /// Whether the docked HSI panel is currently shown.
    #[must_use]
    pub const fn shows_hsi(&self) -> bool {
        self.show_hsi
    }

    /// Toggles the docked HSI panel independently of the PFD and HUD.
    pub fn toggle_hsi(&mut self) -> bool {
        self.show_hsi = !self.show_hsi;
        if !self.shows_instruments() {
            self.allow_efb_solo = false;
        }
        self.show_hsi
    }

    /// Whether the conformal HUD is currently enabled.
    #[must_use]
    pub const fn shows_conformal_hud(&self) -> bool {
        self.show_conformal_hud
    }

    /// Whether the 3D cockpit airframe is shown in [`OperatorViewportMode::Cockpit`].
    #[must_use]
    pub const fn shows_cockpit_interior(&self) -> bool {
        self.show_cockpit_interior
    }

    /// Toggles the 3D cockpit airframe in [`OperatorViewportMode::Cockpit`].
    pub fn toggle_cockpit_interior(&mut self) -> bool {
        self.show_cockpit_interior = !self.show_cockpit_interior;
        self.show_cockpit_interior
    }

    /// Updates active EFB GPS flight-plan guidance fed into the HSI (`GPS` magenta CDI).
    pub fn set_efb_nav_guidance(&mut self, nav: Option<sim_indicate::GpsRouteNavGuidance>) {
        self.host.set_efb_nav(nav);
    }

    /// Saves `prev` view's `[PFD, HSI, HUD]` state and restores `next` view's defaults/state
    /// when cycling between [`OperatorViewportMode::Cockpit`] and [`OperatorViewportMode::HudForward`].
    pub fn on_viewport_mode_changed(
        &mut self,
        prev: OperatorViewportMode,
        next: OperatorViewportMode,
    ) {
        if prev == next {
            return;
        }
        let current = [self.show_pfd, self.show_hsi, self.show_conformal_hud];
        match prev {
            OperatorViewportMode::Cockpit => self.cockpit_overlay_state = current,
            OperatorViewportMode::HudForward => self.hud_forward_overlay_state = current,
            _ => {}
        }
        let restored = match next {
            OperatorViewportMode::Cockpit => Some(self.cockpit_overlay_state),
            OperatorViewportMode::HudForward => Some(self.hud_forward_overlay_state),
            _ => None,
        };
        if let Some([pfd, hsi, hud]) = restored {
            self.show_pfd = pfd;
            self.show_hsi = hsi;
            self.show_conformal_hud = hud;
            if !self.shows_instruments() {
                self.allow_efb_solo = false;
            }
        }
    }
}
