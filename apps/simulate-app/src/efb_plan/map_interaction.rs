//! Shared EFB moving-map tap, airport pick, and rubber-band leg-drag insertion handlers,
//! delegating detour/coordinate logic to [`flightdeck_map::route_editor`].

use flightdeck_map::route_editor::{
    EARTH_MEAN_RADIUS_M, RoutePointCoord, format_coordinate_ident, optimal_insertion_index,
};
use sim_maplibre::FixId;

use super::tokens::{RouteToken, RouteTokenKind, parse_single_token};
use super::{EfbTab, EfbWorkspace};
use crate::esc_menu::catalog::HubCatalog;

impl EfbWorkspace {
    /// Splits `leg_index` (`tokens[leg_index] -> tokens[leg_index + 1]`) by inserting either
    /// `snapped_airport` or a free coordinate waypoint at `(lat_deg, lon_deg)`.
    pub fn insert_waypoint_on_leg(
        &mut self,
        leg_index: usize,
        lat_deg: f64,
        lon_deg: f64,
        snapped_airport: Option<&str>,
        catalog: &HubCatalog,
    ) -> bool {
        if leg_index.wrapping_add(1) >= self.tokens.len()
            || !lat_deg.is_finite()
            || !lon_deg.is_finite()
        {
            return false;
        }
        let id = self.alloc_fix_id();
        let tok = snapped_airport
            .and_then(|code| parse_single_token(code, id, catalog))
            .unwrap_or_else(|| make_map_pin(id, lat_deg, lon_deg));
        let label = tok.ident();
        let insert_at = leg_index.wrapping_add(1).min(self.tokens.len());
        self.push_undo();
        self.tokens.insert(insert_at, tok);
        self.selected_chip = Some(insert_at);
        self.tab = EfbTab::Route;
        self.clamp_progress();
        self.status_banner = format!("SPLIT LEG {} WITH {label}", leg_index.wrapping_add(1));
        true
    }

    pub(super) fn handle_efb_map_click_only(
        &mut self,
        picked_fix: Option<FixId>,
        geodetic_deg: Option<[f64; 2]>,
    ) -> bool {
        if self.ad_hoc.pick_mode.is_efb_map() {
            if let Some([lat, lon]) = geodetic_deg {
                let _done = self.ad_hoc.record_point(lat, lon);
                self.status_banner.clone_from(&self.ad_hoc.status);
                return true;
            }
            return false;
        }
        if let Some(fix_id) = picked_fix
            && let Some(pos) = self.tokens.iter().position(|t| t.id == fix_id)
        {
            self.selected_chip = Some(pos);
            self.tab = EfbTab::Route;
            return true;
        }
        if self.map_click_insert
            && matches!(self.tab, EfbTab::Route | EfbTab::NavLog)
            && let Some([lat_deg, lon_deg]) = geodetic_deg
        {
            let id = self.alloc_fix_id();
            let tok = make_map_pin(id, lat_deg, lon_deg);
            return self.insert_optimal_token(tok, false);
        }
        false
    }

    /// Handles an Expanded EFB map click with optional airport picking (matching iPad EFB's
    /// tap-airport optimal insertion even when `map_click_insert` is off).
    pub fn handle_efb_map_click_with_airport(
        &mut self,
        picked_fix: Option<FixId>,
        picked_airport: Option<&str>,
        geodetic_deg: Option<[f64; 2]>,
        catalog: &HubCatalog,
    ) -> bool {
        if self.handle_efb_map_click_only(picked_fix, geodetic_deg) {
            return true;
        }
        if matches!(self.tab, EfbTab::Route | EfbTab::NavLog)
            && let Some(code) = picked_airport
        {
            let id = self.alloc_fix_id();
            if let Some(tok) = parse_single_token(code, id, catalog) {
                if let Some(pos) = self.tokens.iter().position(|t| t.ident() == tok.ident()) {
                    self.selected_chip = Some(pos);
                    self.tab = EfbTab::Route;
                    self.status_banner = format!("SELECTED {}", tok.ident());
                    return true;
                }
                return self.insert_optimal_token(tok, true);
            }
        }
        false
    }

    fn insert_optimal_token(&mut self, tok: RouteToken, is_airport: bool) -> bool {
        let coords: Vec<RoutePointCoord> = self
            .tokens
            .iter()
            .map(|t| RoutePointCoord {
                lat_deg: t.lat_deg,
                lon_deg: t.lon_deg,
            })
            .collect();
        let active_to = self.active_leg_index().saturating_add(1);
        let (insert_at, _) = optimal_insertion_index(
            &coords,
            active_to,
            tok.lat_deg,
            tok.lon_deg,
            is_airport,
            EARTH_MEAN_RADIUS_M,
        );
        let ident = tok.ident();
        let clamped = insert_at.min(self.tokens.len());
        self.push_undo();
        self.tokens.insert(clamped, tok);
        self.selected_chip = Some(clamped);
        self.clamp_progress();
        self.status_banner = format!("INSERTED {ident} AT POS {}", clamped.wrapping_add(1));
        true
    }
}

fn make_map_pin(id: FixId, lat_deg: f64, lon_deg: f64) -> RouteToken {
    let ident = format_coordinate_ident(lat_deg, lon_deg);
    RouteToken {
        id,
        kind: RouteTokenKind::MapPin { ident },
        lat_deg,
        lon_deg,
        altitude_ft: Some(2_500),
        fly_over: false,
        hold: None,
    }
}
