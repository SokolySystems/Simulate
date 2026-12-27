//! What installed avionics have in common with the rest of the simulator: one route and one
//! autopilot with the tablet, the traffic on the air, the runway in use, and the keys that
//! stand for their knobs.

mod route;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests;
mod traffic;

use sim_avionics_bay::{PanelKey, PanelUse};
use sim_core::SimInstant;

use crate::avionics_panel::InstalledPanels;
use crate::cockpit_rig::CockpitRig;
use crate::efb_plan::EfbWorkspace;
use crate::equipment::Equipment;
use crate::error::AppSimError;
use crate::esc_menu::HubCatalog;
use crate::flight::Flight;
use crate::keyboard::CockpitAction;
use route::RouteExchange;

/// What passes between the avionics and the rest from frame to frame.
#[derive(Default)]
pub(crate) struct PanelDesk {
    /// The panels, until there is a cockpit to put them in.
    waiting: InstalledPanels,
    route: RouteExchange,
    /// When the traffic receiver last reported.
    heard: Option<SimInstant>,
    /// Which aircraft the program could not bring, and why.
    missing: Vec<String>,
}

impl PanelDesk {
    /// Has the makers of `equipment` equip the aircraft of `flight`, and keeps their panels.
    /// The aircraft packages the program brings are read first, and an aircraft has its
    /// systems before avionics are switched on in it.
    pub(crate) fn new(equipment: Equipment, flight: &mut Flight) -> Result<Self, AppSimError> {
        let parts = equipment.into_parts();
        flight.bring_packages(&parts.package_dirs);
        flight.equip_systems(parts.systems)?;
        flight.equip(parts.makers)?;
        Ok(Self {
            waiting: InstalledPanels::new(parts.panels),
            missing: parts.missing,
            ..Self::default()
        })
    }

    /// Which aircraft the program could not bring, and why.
    pub(crate) fn missing_aircraft(&self) -> &[String] {
        &self.missing
    }

    /// The panels, for the cockpit they are drawn in.
    pub(crate) fn take_panels(&mut self) -> InstalledPanels {
        std::mem::take(&mut self.waiting)
    }

    /// Everything that passes between the avionics of `flight` and the rest in one frame.
    /// Returns whether the route on the `tablet` changed.
    pub(crate) fn step(
        &mut self,
        flight: &mut Flight,
        rig: Option<&mut CockpitRig>,
        (tablet, catalog): (&mut EfbWorkspace, &HubCatalog),
    ) -> bool {
        let changed = self.share_route(flight, (tablet, catalog));
        if let Some(rig) = &rig
            && flight.avionics().is_some()
        {
            traffic::hear(&mut self.heard, flight, rig.supervisor());
            flight.land_on(rig.runway_in_use(flight));
        }
        self.panels(rig).attend(flight);
        changed
    }

    /// Takes the power from the avionics of `flight` for good, and tells their panel.
    pub(crate) fn switch_off(&mut self, flight: &mut Flight, rig: Option<&mut CockpitRig>) {
        flight.switch_avionics_off();
        self.panels(rig).attend(flight);
    }

    /// The panels, in the cockpit `rig` when there is one.
    pub(crate) fn panels<'a>(
        &'a mut self,
        rig: Option<&'a mut CockpitRig>,
    ) -> &'a mut InstalledPanels {
        rig.map_or(&mut self.waiting, CockpitRig::installed_panels)
    }

    /// Offers the tablet's route to the avionics or shows theirs on the tablet, whichever was
    /// changed. Returns whether the tablet's changed.
    pub(crate) fn share_route(
        &mut self,
        flight: &mut Flight,
        (tablet, catalog): (&mut EfbWorkspace, &HubCatalog),
    ) -> bool {
        self.route.share(flight, tablet, catalog)
    }

    /// Hands over from the tablet's autopilot to the avionics' once they have sensor readings. Returns whether the route on the tablet
    /// changed.
    ///
    /// The tablet lets go whatever the avionics answer. An autopilot of the simulator's own
    /// would fly past the clutches and breakers of an aircraft that has servos.
    pub(crate) fn hand_autopilot_over(
        &mut self,
        flight: &mut Flight,
        (tablet, catalog): (&mut EfbWorkspace, &HubCatalog),
    ) -> bool {
        let request = tablet.autopilot.is_engaged() && flight.avionics_can_fly();
        let changed = request && {
            tablet.autopilot.disengage();
            self.share_route(flight, (tablet, catalog))
        };
        if let Some(engaged) = flight.panel_autopilot(request) {
            tablet.status_banner = if engaged {
                route::flown_on(flight, tablet)
            } else {
                "AUTOPILOT DID NOT ENGAGE ON THE PANEL: YOU FLY"
            }
            .to_owned();
        } else if request {
            tablet.status_banner = "PANEL STARTING: YOU FLY".to_owned();
        }
        changed
    }

    /// Does what a key of the keyboard stands for on the avionics of `flight`: with the control
    /// they use as that if they have one, else as a [`PanelKey`]. Returns whether nothing else
    /// is to be done for it.
    pub(crate) fn press_key(
        &mut self,
        action: CockpitAction,
        flight: &mut Flight,
        rig: Option<&mut CockpitRig>,
    ) -> bool {
        if flight.avionics().is_none() {
            return false;
        }
        let (used_as, clicks, key) = match action {
            CockpitAction::ToggleAutopilot if flight.avionics_can_fly() => {
                (PanelUse::Autopilot, None, PanelKey::Autopilot)
            }
            CockpitAction::TogglePfd => {
                if let Some(panel) = self.panels(rig).of(flight) {
                    panel.next_size();
                }
                return true;
            }
            CockpitAction::HeadingBugLeft => (PanelUse::Heading, Some(-1), PanelKey::HeadingLeft),
            CockpitAction::HeadingBugRight => (PanelUse::Heading, Some(1), PanelKey::HeadingRight),
            CockpitAction::SyncHeadingBug => (PanelUse::HeadingSync, None, PanelKey::HeadingSync),
            CockpitAction::BaroDown => (PanelUse::Baro, Some(-1), PanelKey::BaroDown),
            CockpitAction::BaroUp => (PanelUse::Baro, Some(1), PanelKey::BaroUp),
            CockpitAction::SyncBaroQnh => (PanelUse::BaroLocal, None, PanelKey::BaroLocal),
            _ => return false,
        };
        // One or the other: what a control of the set does would count twice with its key.
        if !flight.work_used(used_as, clicks)
            && let Some(avionics) = flight.avionics_mut()
        {
            avionics.press(key);
        }
        key == PanelKey::Autopilot
    }
}

/// Shows the route on the `tablet` flown to the point the avionics of `flight` fly to.
pub(crate) fn follow_active_point(flight: &Flight, tablet: &mut EfbWorkspace) {
    if let Some(avionics) = flight.avionics()
        && let Some(route) = avionics.route()
        && route.len() == tablet.tokens.len()
    {
        tablet.progress.to_fix = avionics.active_point();
    }
}
