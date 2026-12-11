//! Canonical synchronization between avionics panel links (`flightdeck_link::ActiveRoute` /
//! [`RouteWaypoint`]) and [`super::EfbWorkspace`] route chips.

use flightdeck_link::{ActiveRoute, RouteWaypoint};
use flightdeck_map::route_editor::{format_coordinate_ident, sanitize_route_ident};
use sim_maplibre::RouteProgress;

use super::EfbWorkspace;
use super::tokens::{RouteToken, RouteTokenKind, parse_single_token};
use crate::esc_menu::catalog::HubCatalog;

impl EfbWorkspace {
    /// Replaces the active EFB route with `waypoints` received from an external panel link
    /// (for example an iPad EFB's `Send to Panel` `FPN/RI` write).
    ///
    /// Returns `true` when at least one valid route chip was loaded.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "canonical EFB/panel route adapter")
    )]
    pub fn apply_panel_route(
        &mut self,
        waypoints: &[RouteWaypoint],
        catalog: &HubCatalog,
        engage_autopilot: bool,
    ) -> bool {
        if waypoints.is_empty() {
            return false;
        }
        let mut new_tokens = Vec::with_capacity(waypoints.len());
        for wp in waypoints {
            if !wp.latitude_deg.is_finite() || !wp.longitude_deg.is_finite() {
                continue;
            }
            let id = self.alloc_fix_id();
            let resolved = parse_single_token(&wp.ident, id, catalog)
                .filter(|tok| {
                    !wp.has_coords
                        || ((tok.lat_deg - wp.latitude_deg).abs() < 0.02
                            && (tok.lon_deg - wp.longitude_deg).abs() < 0.02)
                })
                .unwrap_or_else(|| {
                    let fallback = format_coordinate_ident(wp.latitude_deg, wp.longitude_deg);
                    let ident = sanitize_route_ident(&wp.ident, &fallback);
                    RouteToken {
                        id,
                        kind: RouteTokenKind::Waypoint { ident },
                        lat_deg: wp.latitude_deg,
                        lon_deg: wp.longitude_deg,
                        altitude_ft: None,
                        fly_over: false,
                        hold: None,
                    }
                });
            new_tokens.push(resolved);
        }
        if new_tokens.is_empty() {
            return false;
        }
        self.push_undo();
        self.tokens = new_tokens;
        self.selected_chip = Some(0);
        self.progress = RouteProgress {
            to_fix: Some(usize::from(self.tokens.len() >= 2)),
            complete: false,
            hold: None,
        };
        self.status_banner = format!("PANEL ROUTE LOADED ({} WPT)", self.tokens.len());
        if engage_autopilot {
            self.autopilot.engage();
        }
        true
    }

    /// Exports the current EFB route as a canonical `flightdeck_link::ActiveRoute` and
    /// zero-based active leg origin index.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "canonical EFB/panel route adapter")
    )]
    #[must_use]
    pub fn export_panel_route(&self) -> (ActiveRoute, usize) {
        let waypoints: Vec<RouteWaypoint> = self
            .tokens
            .iter()
            .map(|tok| RouteWaypoint {
                ident: tok.ident(),
                latitude_deg: tok.lat_deg,
                longitude_deg: tok.lon_deg,
                has_coords: true,
                altitude_constraint: None,
            })
            .collect();
        let leg_idx = self.active_leg_index();
        let active_leg = waypoints
            .get(leg_idx)
            .zip(waypoints.get(leg_idx.saturating_add(1)))
            .map(|(from, to)| (from.clone(), to.clone()));
        (
            ActiveRoute {
                waypoints,
                active_leg,
                ..ActiveRoute::default()
            },
            leg_idx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_route_resolves_airports_pushes_undo_and_engages_autopilot() {
        let catalog = HubCatalog::with_global_airports();
        let mut ws = EfbWorkspace::default();
        let points = vec![
            RouteWaypoint {
                ident: "KDOV".to_owned(),
                latitude_deg: 39.1295,
                longitude_deg: -75.4660,
                has_coords: true,
                altitude_constraint: None,
            },
            RouteWaypoint {
                ident: "TESTX".to_owned(),
                latitude_deg: 39.9000,
                longitude_deg: -74.9000,
                has_coords: true,
                altitude_constraint: None,
            },
            RouteWaypoint {
                ident: "KEWR".to_owned(),
                latitude_deg: 40.6925,
                longitude_deg: -74.1687,
                has_coords: true,
                altitude_constraint: None,
            },
        ];

        assert!(ws.apply_panel_route(&points, &catalog, true));
        assert_eq!(ws.tokens.len(), 3);
        assert!(matches!(
            ws.tokens.first().map(|t| &t.kind),
            Some(RouteTokenKind::Airport { code, .. }) if code == "KDOV"
        ));
        assert!(matches!(
            ws.tokens.get(1).map(|t| &t.kind),
            Some(RouteTokenKind::Waypoint { ident }) if ident == "TESTX"
        ));
        assert!(ws.autopilot.is_engaged());

        let (exported, leg_idx) = ws.export_panel_route();
        assert_eq!(exported.waypoints.len(), 3);
        assert_eq!(leg_idx, 0);
        assert_eq!(
            exported.waypoints.first().map(|p| p.ident.as_str()),
            Some("KDOV")
        );
        assert!(exported.active_leg.is_some());
    }
}
