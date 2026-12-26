//! `#v=2` [`SimulationLink`] export and import for EFB [`RouteToken`] plans.

#[cfg(test)]
mod tests;

use flightdeck_map::flight_plan::{approx_magnetic_variation_deg, magnetic_to_true_deg};
use sim_link::{
    Bearing, Duration as LinkDuration, Fix as LinkFix, Height, HeightDatum, HeightUnit, HoldLength,
    Leg as LinkLeg, Limit, Means, Micro, Milli, NavSet, North, PathTerminator, SimulationLink,
    StartTime, TimeUnit, TurnDirection, Vehicle, decode_fragment,
};
use sim_maplibre::FixId;

use super::distance_and_bearing_nm;
use crate::efb_plan::tokens::{HoldSpec, HoldTurn, RouteToken, RouteTokenKind, sanitize_ident};
use crate::esc_menu::catalog::HubCatalog;

/// What a link says beyond the chips of its route.
///
/// A chip shows only a part of a leg, and nothing of the aircraft, its sensors and its start. All
/// that is kept here, so that a route that was changed in one place goes back into a link with
/// everything that the change does not touch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkedRoute {
    /// The link that was read last, without its legs.
    link: Option<SimulationLink>,
    points: Vec<LinkedPoint>,
}

impl LinkedRoute {
    /// Goes on with another link. The earlier points stay, as an undo can bring them back.
    pub fn extend(&mut self, other: Self) {
        self.link = other.link.or(self.link.take());
        self.points.extend(other.points);
    }
}

/// A chip as the link gave it, with the leg to its fix and the legs around it that have no chip.
#[derive(Debug, Clone, PartialEq)]
struct LinkedPoint {
    token: RouteToken,
    before: Option<FixId>,
    /// The legs that a route flies before it comes to its first fix.
    ahead: Vec<LinkLeg>,
    leg: LinkLeg,
    after: Vec<LinkLeg>,
}

impl LinkedPoint {
    /// The legs of this point where `token` now stands behind the chip `before`.
    fn legs(&self, token: &RouteToken, before: Option<&RouteToken>) -> Vec<LinkLeg> {
        let mut leg = self.leg.clone();
        let is_behind_another = before.map(|before| before.id) != self.before;
        if is_behind_another && (before.is_none() || needs_its_predecessor(leg.path)) {
            leg = LinkLeg {
                fly_over: leg.fly_over,
                missed_approach: leg.missed_approach,
                roles: leg.roles,
                altitude: leg.altitude,
                second_altitude: leg.second_altitude,
                speed: leg.speed,
                ..LinkLeg::new(path_behind(before), leg.fix)
            };
        }
        if token.kind != self.token.kind
            || (token.lat_deg, token.lon_deg) != (self.token.lat_deg, self.token.lon_deg)
        {
            leg.fix = Some(link_fix(token));
        }
        if token.fly_over != self.token.fly_over {
            leg.fly_over = token.fly_over;
        }
        if token.altitude_ft != self.token.altitude_ft {
            leg.altitude = link_altitude(token);
        }
        let mut legs = Vec::new();
        if before.is_none() {
            legs.extend(self.ahead.iter().cloned());
        }
        legs.push(leg);
        if token.hold == self.token.hold {
            legs.extend(self.after.iter().cloned());
        } else {
            legs.extend(self.after.iter().filter(|leg| !is_hold(leg)).cloned());
            legs.extend(hold_link_leg(before, token));
        }
        legs
    }
}

/// Whether a leg of `path` is right only behind the fix that the link has before it.
const fn needs_its_predecessor(path: PathTerminator) -> bool {
    matches!(
        path,
        PathTerminator::If | PathTerminator::Rf | PathTerminator::Af
    )
}

/// Whether a leg of `path` begins at its fix, so that it ends at no point a chip could show.
const fn starts_at_its_fix(path: PathTerminator) -> bool {
    matches!(
        path,
        PathTerminator::Fa
            | PathTerminator::Fc
            | PathTerminator::Fd
            | PathTerminator::Fm
            | PathTerminator::Pi
    )
}

const fn is_hold(leg: &LinkLeg) -> bool {
    matches!(
        leg.path,
        PathTerminator::Ha | PathTerminator::Hf | PathTerminator::Hm
    )
}

const fn path_behind(before: Option<&RouteToken>) -> PathTerminator {
    if before.is_none() {
        PathTerminator::If
    } else {
        PathTerminator::Tf
    }
}

fn link_fix(token: &RouteToken) -> LinkFix {
    LinkFix {
        name: Some(sanitize_ident(&token.ident(), "FIX")),
        lat: Micro::from_scaled((token.lat_deg.clamp(-90.0, 90.0) * 1_000_000.0).round() as i64),
        lon: Micro::from_scaled((token.lon_deg.clamp(-180.0, 180.0) * 1_000_000.0).round() as i64),
    }
}

fn link_altitude(token: &RouteToken) -> Option<Limit<Height>> {
    let feet = token.altitude_ft.filter(|&feet| feet > 0)?;
    Some(Limit::At(Height {
        value: Milli::from_whole(i64::from(feet)),
        unit: HeightUnit::Foot,
    }))
}

fn hold_link_leg(before: Option<&RouteToken>, token: &RouteToken) -> Option<LinkLeg> {
    let hold = token.hold?;
    Some(build_hold_link_leg(
        before.unwrap_or(token),
        token,
        link_fix(token),
        hold,
    ))
}

/// Builds the [`LinkLeg`]s of `tokens`. Points that `linked` knows keep what the chip leaves out.
fn build_simulation_link_legs(
    tokens: &[RouteToken],
    linked: &LinkedRoute,
) -> Result<Vec<LinkLeg>, String> {
    if tokens.len() < 2 {
        return Err("at least 2 route fixes are required to export a #v=2 link".to_owned());
    }
    let mut legs = Vec::with_capacity(tokens.len().saturating_add(2));
    let mut before = None;
    for token in tokens {
        if let Some(point) = linked.points.iter().find(|p| p.token.id == token.id) {
            legs.extend(point.legs(token, before));
        } else {
            let mut leg = LinkLeg::new(path_behind(before), Some(link_fix(token)));
            leg.fly_over = token.fly_over;
            leg.altitude = link_altitude(token);
            legs.push(leg);
            legs.extend(hold_link_leg(before, token));
        }
        before = Some(token);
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
    linked: &LinkedRoute,
    cruise_alt_m: i32,
) -> Result<String, String> {
    let legs = build_simulation_link_legs(tokens, linked)?;
    if let Some(link) = &linked.link {
        let mut link = link.clone();
        link.route = legs;
        let first = linked.points.iter().rfind(|point| point.before.is_none());
        if first.map(|point| point.token.id) != tokens.first().map(|token| token.id) {
            // The start lies before the fix that the link begins with, not before another one.
            link.start = None;
        }
        return link.fragment().map_err(|e| e.to_string());
    }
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

/// Reads a `#v=2` URL or fragment into [`RouteToken`]s with the names of `catalog`, and into what
/// the link says beyond them.
pub fn import_simulation_link_fragment(
    fragment_or_url: &str,
    next_id: &mut u32,
    catalog: &HubCatalog,
) -> Result<(Vec<RouteToken>, LinkedRoute), String> {
    let trimmed = fragment_or_url.trim();
    let raw_frag = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let mut link = decode_fragment(raw_frag).map_err(|e| e.to_string())?;
    let mut points: Vec<LinkedPoint> = Vec::new();
    let mut ahead = Vec::new();
    for leg in std::mem::take(&mut link.route) {
        if let Some(last) = points.last_mut()
            && (leg.fix.is_none()
                || is_hold(&leg)
                || (starts_at_its_fix(leg.path) && leg.fix == last.leg.fix))
        {
            if is_hold(&leg) {
                last.token.hold = Some(hold_spec(&leg, &last.token));
            }
            last.after.push(leg);
            continue;
        }
        let Some(fix) = &leg.fix else {
            ahead.push(leg);
            continue;
        };
        let id = FixId(*next_id);
        *next_id = next_id.wrapping_add(1);
        points.push(LinkedPoint {
            token: RouteToken {
                id,
                kind: kind_of(fix, id, catalog),
                lat_deg: fix.lat_deg(),
                lon_deg: fix.lon_deg(),
                altitude_ft: leg.altitude.map(altitude_ft),
                fly_over: leg.fly_over,
                hold: None,
            },
            before: points.last().map(|point| point.token.id),
            ahead: std::mem::take(&mut ahead),
            leg,
            after: Vec::new(),
        });
    }
    let tokens = points.iter().map(|point| point.token.clone()).collect();
    let link = Some(link);
    Ok((tokens, LinkedRoute { link, points }))
}

fn kind_of(fix: &LinkFix, id: FixId, catalog: &HubCatalog) -> RouteTokenKind {
    let name = fix.name.clone();
    let ident = name.unwrap_or_else(|| format!("P{:02}", id.0 % 100));
    let mut aerodromes = catalog.aerodromes.iter();
    let Some(entry) = aerodromes.find(|entry| entry.code.eq_ignore_ascii_case(&ident)) else {
        return RouteTokenKind::Waypoint { ident };
    };
    RouteTokenKind::Airport {
        code: entry.code.clone(),
        runway: entry.runways.first().map(|r| r.designator.clone()),
        ad_hoc: matches!(
            entry.kind,
            crate::esc_menu::catalog::AerodromeKind::AdHoc(_)
        ),
    }
}

/// The one altitude that a chip can show. Every altitude of a window fits, so it is the lower one.
fn altitude_ft(limit: Limit<Height>) -> i32 {
    let (Limit::At(height)
    | Limit::AtOrAbove(height)
    | Limit::AtOrBelow(height)
    | Limit::Between { lower: height, .. }) = limit;
    (height.metres() / super::METRES_PER_FOOT).round() as i32
}

/// The hold that a chip shows. Its length is a time, so a length in miles stays with the link.
fn hold_spec(leg: &LinkLeg, at: &RouteToken) -> HoldSpec {
    let standard = HoldSpec::default();
    HoldSpec {
        turn: match leg.turn {
            Some(TurnDirection::Left) => HoldTurn::Left,
            _ => HoldTurn::Right,
        },
        leg_seconds: match leg.hold_length {
            Some(HoldLength::Time(time)) => time.seconds(),
            _ => standard.leg_seconds,
        },
        inbound_course_deg: leg.course.map(|course| {
            let degrees = course.degrees.as_f64();
            match course.north {
                North::True => degrees,
                North::Magnetic => magnetic_to_true_deg(
                    degrees,
                    approx_magnetic_variation_deg(at.lat_deg, at.lon_deg),
                ),
            }
        }),
    }
}
