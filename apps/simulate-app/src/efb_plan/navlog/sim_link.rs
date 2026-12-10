//! `#v=2` [`SimulationLink`] export and import for EFB [`RouteToken`] plans.

use sim_link::{
    Bearing, Duration as LinkDuration, Fix as LinkFix, Height, HeightDatum, HeightUnit, HoldLength,
    Leg as LinkLeg, Limit, Means, Micro, Milli, NavSet, North, PathTerminator, SimulationLink,
    StartTime, TimeUnit, TurnDirection, Vehicle, decode_fragment,
};
use sim_maplibre::FixId;

use super::distance_and_bearing_nm;
use crate::efb_plan::tokens::{HoldSpec, HoldTurn, RouteToken, RouteTokenKind, sanitize_ident};
use crate::esc_menu::catalog::HubCatalog;

/// Builds [`LinkLeg`]s (`IF`, `TF`, and optional `HM` holds) for `tokens`.
pub fn build_simulation_link_legs(tokens: &[RouteToken]) -> Result<Vec<LinkLeg>, String> {
    if tokens.len() < 2 {
        return Err("at least 2 route fixes are required to export a #v=2 link".to_owned());
    }
    let mut legs = Vec::with_capacity(tokens.len().saturating_add(2));
    for (idx, token) in tokens.iter().enumerate() {
        let fix = LinkFix {
            name: Some(sanitize_ident(&token.ident(), "FIX")),
            lat: Micro::from_scaled((token.lat_deg.clamp(-90.0, 90.0) * 1_000_000.0).round() as i64),
            lon: Micro::from_scaled(
                (token.lon_deg.clamp(-180.0, 180.0) * 1_000_000.0).round() as i64
            ),
        };
        let mut leg = LinkLeg::new(
            if idx == 0 {
                PathTerminator::If
            } else {
                PathTerminator::Tf
            },
            Some(fix.clone()),
        );
        leg.fly_over = token.fly_over;
        if let Some(alt_ft) = token.altitude_ft.filter(|&ft| ft > 0) {
            leg.altitude = Some(Limit::At(Height {
                value: Milli::from_whole(i64::from(alt_ft)),
                unit: HeightUnit::Foot,
            }));
        }
        legs.push(leg);
        if let Some(hold) = token.hold {
            let prev = tokens.get(idx.saturating_sub(1)).unwrap_or(token);
            legs.push(build_hold_link_leg(prev, token, fix, hold));
        }
    }
    Ok(legs)
}

fn build_hold_link_leg(
    prev: &RouteToken,
    token: &RouteToken,
    fix: LinkFix,
    hold: HoldSpec,
) -> LinkLeg {
    let (_, inbound) =
        distance_and_bearing_nm([prev.lat_deg, prev.lon_deg], [token.lat_deg, token.lon_deg]);
    let raw_deg = hold.inbound_course_deg.unwrap_or(inbound).rem_euclid(360.0);
    let deg_milli = ((raw_deg * 1_000.0).round() as i64).rem_euclid(360_000);
    let sec_milli = (hold.leg_seconds.clamp(30.0, 300.0) * 1_000.0).round() as i64;
    let mut hm = LinkLeg::new(PathTerminator::Hm, Some(fix));
    hm.course = Some(Bearing {
        degrees: Milli::from_scaled(deg_milli),
        north: North::True,
    });
    hm.turn = Some(match hold.turn {
        HoldTurn::Right => TurnDirection::Right,
        HoldTurn::Left => TurnDirection::Left,
    });
    hm.hold_length = Some(HoldLength::Time(LinkDuration {
        value: Milli::from_scaled(sec_milli),
        unit: TimeUnit::Second,
    }));
    hm
}

/// Exports `tokens` (requires `>= 2` tokens) into a canonical `#v=2` [`SimulationLink`]
/// URL fragment (`v=2&r=IF,...;TF,...`).
pub fn export_simulation_link_fragment(
    tokens: &[RouteToken],
    cruise_alt_m: i32,
) -> Result<String, String> {
    let legs = build_simulation_link_legs(tokens)?;
    let link = SimulationLink {
        route: legs,
        default_height: Some(Milli::from_whole(i64::from(
            cruise_alt_m.clamp(100, 12_000),
        ))),
        datum: HeightDatum::MeanSeaLevel,
        start: None,
        time: StartTime {
            year: 2026,
            month: 5,
            day: 28,
            hour: 12,
            minute: 0,
            second: 0,
        },
        vehicle: Vehicle::C172,
        cruise_speed: None,
        seed: 42,
        sets: vec![NavSet(vec![
            Means::Ins,
            Means::Baro,
            Means::Gnss,
            Means::Visual,
        ])],
        steering_set: 0,
        outages: Vec::new(),
        spoof: None,
        camera: None,
        auto_start: false,
        budget_mb: 256,
    };
    link.fragment().map_err(|e| e.to_string())
}

/// Imports a `#v=2` URL or fragment into [`RouteToken`]s resolved against `catalog`.
pub fn import_simulation_link_fragment(
    fragment_or_url: &str,
    next_id: &mut u32,
    catalog: &HubCatalog,
) -> Result<Vec<RouteToken>, String> {
    let trimmed = fragment_or_url.trim();
    let raw_frag = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let link = decode_fragment(raw_frag).map_err(|e| e.to_string())?;
    let mut tokens: Vec<RouteToken> = Vec::new();
    for leg in &link.route {
        if matches!(
            leg.path,
            PathTerminator::Ha | PathTerminator::Hf | PathTerminator::Hm
        ) {
            if let Some(last) = tokens.last_mut() {
                last.hold = Some(HoldSpec {
                    turn: match leg.turn {
                        Some(TurnDirection::Left) => HoldTurn::Left,
                        _ => HoldTurn::Right,
                    },
                    leg_seconds: 60.0,
                    inbound_course_deg: leg.course.map(|c| c.degrees.as_f64()),
                });
            }
            continue;
        }
        let Some(fix) = &leg.fix else {
            continue;
        };
        let [lat_deg, lon_deg] = [fix.lat_deg(), fix.lon_deg()];
        let id = FixId(*next_id);
        *next_id = next_id.wrapping_add(1);
        let ident = fix
            .name
            .clone()
            .unwrap_or_else(|| format!("P{:02}", id.0 % 100));
        let kind = if let Some(entry) = catalog
            .aerodromes
            .iter()
            .find(|a| a.code.eq_ignore_ascii_case(&ident))
        {
            RouteTokenKind::Airport {
                code: entry.code.clone(),
                runway: entry.runways.first().map(|r| r.designator.clone()),
                ad_hoc: matches!(
                    entry.kind,
                    crate::esc_menu::catalog::AerodromeKind::AdHoc(_)
                ),
            }
        } else {
            RouteTokenKind::Waypoint { ident }
        };
        tokens.push(RouteToken {
            id,
            kind,
            lat_deg,
            lon_deg,
            altitude_ft: None,
            fly_over: leg.fly_over,
            hold: None,
        });
    }
    Ok(tokens)
}
