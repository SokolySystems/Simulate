//! Data-driven FAA Chart Users' Guide / IAC 1 / ForeFlight symbol classification,
//! zoom-banded admission, and deterministic screen-space decluttering.

/// Zoom-banded viewport admission, Mercator screen-cell decluttering, and planetary sites.
pub mod layout;

pub use layout::{planetary_sites, select_viewport_features};
use sim_scenery::{AerodromeTier, AirportDatabase, AirportRecord, RunwaySurfaceKind};

use super::simwpt::{
    FLAG_APT_BEACON_PART_TIME, FLAG_APT_CROSS_RUNWAY, FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON,
    FLAG_APT_HAS_FUEL, FLAG_APT_HAS_LIGHTING, FLAG_APT_LIGHTING_PART_TIME,
    FLAG_APT_LONG_RWY_OVER_8069, FLAG_APT_MILITARY, FLAG_APT_PRIVATE, FLAG_APT_TOWERED,
    FLAG_FIX_CNF, FLAG_FIX_COMPULSORY, FLAG_FIX_REPORTING, FLAG_FIX_RNAV_WP, NavPointKind,
    NavPointRecord,
};

/// Chart context controlling symbol ink polarity (e.g., VFR magenta NDB vs IFR brown NDB).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AeroChartStyle {
    /// Clean Terrain / Satellite / Vector aeronautical overlay.
    #[default]
    Base = 0,
    /// FAA VFR Sectional / Terminal chart overlay.
    VfrPaper = 1,
    /// FAA IFR Enroute Low chart overlay.
    IfrLow = 2,
    /// FAA IFR Enroute High chart overlay.
    IfrHigh = 3,
}

impl AeroChartStyle {
    /// Decodes a wire `u8` chart style selector (`0..=3`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::VfrPaper,
            2 => Self::IfrLow,
            3 => Self::IfrHigh,
            _ => Self::Base,
        }
    }

    /// Whether IFR brown LF/MF navaid portrayal should be used (`IfrLow` / `IfrHigh`).
    #[must_use]
    pub const fn is_ifr(self) -> bool {
        matches!(self, Self::IfrLow | Self::IfrHigh)
    }
}

/// Enriched, data-driven aeronautical or planetary feature for MapLibre rendering & inspection.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassifiedNavFeature {
    /// Uppercase primary identifier.
    pub ident: String,
    /// Source category.
    pub kind: NavPointKind,
    /// Human-readable name.
    pub name: String,
    /// Two-letter state or celestial region tag.
    pub region: String,
    /// Latitude (`deg`).
    pub lat_deg: f64,
    /// Longitude (`deg`).
    pub lon_deg: f64,
    /// Field elevation above datum (`ft`).
    pub elev_ft: i32,
    /// Parametric Rust sprite specification suffix under `"aero:<symbol_id>"`.
    pub symbol_id: String,
    /// Ident label string (`(IDENT)` for CNF fixes).
    pub tag_label: String,
    /// Label palette category key under `"aero_tag:<palette>|..."`.
    pub tag_palette: &'static str,
    /// Compact runway lighting code (`"L"`, `"*L"`, or `""`).
    pub lighting_code: &'static str,
    /// Whether the sprite should use light paper-chart white halo (`_lh` suffix).
    pub light_halo: bool,
    /// Whether the sprite should align with true ground north (`"map"` alignment).
    pub map_aligned: bool,
    /// Operating control tower flag.
    pub towered: bool,
    /// Hard-surfaced runway (`>= 1500 ft`) present.
    pub hard_surface: bool,
    /// Fuel / services tick marks active.
    pub has_fuel: bool,
    /// Rotating dusk-to-dawn beacon star active.
    pub has_beacon: bool,
    /// Rotating beacon operates part-time / on-request / non-continuous.
    pub beacon_part_time: bool,
    /// Published station magnetic variation (`+East / -West` degrees), when known.
    pub mag_var_deg: Option<f64>,
    /// Private-use landing facility.
    pub is_private: bool,
    /// Exclusive military facility.
    pub is_military: bool,
    /// Computer Navigation Fix (`CN`).
    pub is_cnf: bool,
    /// Longest runway true heading (`deg`), if known.
    pub rwy_hdg_deg: Option<f64>,
    /// Longest runway length (`ft`), `0` for non-airports.
    pub longest_rwy_ft: i32,
    /// Prominence tier (`1..=4`).
    pub tier: u8,
    /// Deterministic priority (lower draws/wins collision first).
    pub priority: u16,
    /// Surveyed runway end designators.
    pub runways: Vec<String>,
    /// True when true geographic runway length >= schematic icon runway size (IAC 2 TAC crossover).
    pub use_true_runway_pattern: bool,
    /// Conventional north-limit latitude (deg) for IAC 2 §3.9.8.2 rotating beacon placement.
    pub beacon_north_lat_deg: Option<f64>,
}

/// Enriches and classifies one `SIMWPT01`/`SIMWPT02` record into exact FAA CUG / ForeFlight symbology.
#[must_use]
pub fn classify_record(
    rec: &NavPointRecord,
    airport_db: &AirportDatabase,
    style: AeroChartStyle,
) -> ClassifiedNavFeature {
    match rec.kind {
        NavPointKind::Airport | NavPointKind::Heliport | NavPointKind::SeaplaneBase => {
            classify_airport_like(rec, airport_db, style)
        }
        NavPointKind::Vortac
        | NavPointKind::VorDme
        | NavPointKind::Vor
        | NavPointKind::Tacan
        | NavPointKind::Dme
        | NavPointKind::Ndb
        | NavPointKind::NdbDme => classify_navaid(rec, style),
        NavPointKind::Fix | NavPointKind::VfrWaypoint | NavPointKind::PlanetarySite => {
            classify_fix_or_site(rec, style)
        }
    }
}

fn classify_navaid(rec: &NavPointRecord, style: AeroChartStyle) -> ClassifiedNavFeature {
    let ifr = style.is_ifr();
    let (sym, pal, tier): (&str, &str, u8) = match rec.kind {
        NavPointKind::Vortac => ("nav_vortac", "nav_vhf", 2),
        NavPointKind::VorDme => ("nav_vordme", "nav_vhf", 2),
        NavPointKind::Vor => ("nav_vor", "nav_vhf", 2),
        NavPointKind::Tacan => ("nav_tacan", "nav_vhf", 3),
        NavPointKind::Dme => ("nav_dme", "nav_vhf", 3),
        NavPointKind::Ndb => (
            if ifr { "nav_ndb_ifr" } else { "nav_ndb" },
            if ifr { "nav_ndb" } else { "apt_ntwr" },
            3,
        ),
        NavPointKind::NdbDme => (
            if ifr { "nav_ndb_dme_ifr" } else { "nav_ndb_dme" },
            if ifr { "nav_ndb" } else { "apt_ntwr" },
            3,
        ),
        _ => ("nav_vor", "nav_vhf", 3),
    };
    ClassifiedNavFeature {
        ident: rec.ident.clone(),
        kind: rec.kind,
        name: rec.name.clone(),
        region: rec.state.clone(),
        lat_deg: rec.lat_deg,
        lon_deg: rec.lon_deg,
        elev_ft: 0,
        symbol_id: sym.to_owned(),
        tag_label: rec.ident.clone(),
        tag_palette: pal,
        lighting_code: "",
        light_halo: style != AeroChartStyle::Base,
        map_aligned: false,
        towered: false,
        hard_surface: false,
        has_fuel: false,
        has_beacon: false,
        beacon_part_time: false,
        mag_var_deg: rec.navaid_mag_var_deg(),
        is_private: false,
        is_military: false,
        is_cnf: false,
        rwy_hdg_deg: None,
        longest_rwy_ft: 0,
        tier,
        priority: 200_u16.saturating_add(rec.kind.prominence_rank().saturating_mul(28)),
        runways: Vec::new(),
        use_true_runway_pattern: false,
        beacon_north_lat_deg: None,
    }
}

fn classify_fix_or_site(rec: &NavPointRecord, style: AeroChartStyle) -> ClassifiedNavFeature {
    let is_comp = (rec.flags & FLAG_FIX_COMPULSORY) != 0;
    let is_cnf = (rec.flags & FLAG_FIX_CNF) != 0;
    let is_rep = (rec.flags & FLAG_FIX_REPORTING) != 0;
    let is_rnav = (rec.flags & FLAG_FIX_RNAV_WP) != 0;

    let (sym, pal, tag_label, tier, prio): (&str, &str, String, u8, u16) =
        if rec.kind == NavPointKind::PlanetarySite {
            ("site_planetary", "site_planet", rec.ident.clone(), 1, 15)
        } else if rec.kind == NavPointKind::VfrWaypoint {
            let clean = rec.ident.starts_with("VP");
            let sym = if clean { "fix_vfr_wp" } else { "fix_vfr_flag" };
            (sym, if clean { "fix_vfr" } else { "apt_ntwr" }, rec.ident.clone(), 4, 420)
        } else if is_cnf {
            ("fix_cnf", "fix_cnf", format!("({})", rec.ident), 4, 480)
        } else if is_rep {
            let sym = if is_comp { "fix_rp_compulsory" } else { "fix_rp_open" };
            (sym, "fix_rep", rec.ident.clone(), 4, if is_comp { 390 } else { 445 })
        } else if is_rnav || rec.flags == 0 {
            let looks_rnav = rec.ident.len() == 5 && rec.ident.bytes().all(|b| b.is_ascii_alphabetic());
            if !looks_rnav && rec.flags == 0 {
                ("fix_rp_open", "fix_rep", rec.ident.clone(), 4, 445)
            } else {
                let sym = if is_comp { "fix_wp_compulsory" } else { "fix_wp_open" };
                (sym, "fix_rnav", rec.ident.clone(), 4, if is_comp { 385 } else { 440 })
            }
        } else {
            ("fix_rp_open", "fix_rep", rec.ident.clone(), 4, 445)
        };

    ClassifiedNavFeature {
        ident: rec.ident.clone(),
        kind: rec.kind,
        name: rec.name.clone(),
        region: rec.state.clone(),
        lat_deg: rec.lat_deg,
        lon_deg: rec.lon_deg,
        elev_ft: 0,
        symbol_id: sym.to_owned(),
        tag_label,
        tag_palette: pal,
        lighting_code: "",
        light_halo: rec.kind != NavPointKind::PlanetarySite && style != AeroChartStyle::Base,
        map_aligned: false,
        towered: false,
        hard_surface: false,
        has_fuel: false,
        has_beacon: false,
        beacon_part_time: false,
        mag_var_deg: None,
        is_private: false,
        is_military: false,
        is_cnf,
        rwy_hdg_deg: None,
        longest_rwy_ft: 0,
        tier,
        priority: prio,
        runways: Vec::new(),
        use_true_runway_pattern: false,
        beacon_north_lat_deg: None,
    }
}

pub(crate) fn lookup_airport<'a>(db: &'a AirportDatabase, ident: &str) -> Option<&'a AirportRecord> {
    if let Some((_, apt)) = db.by_code(ident) {
        return Some(apt);
    }
    if ident.len() == 3 {
        let k_code = format!("K{ident}");
        if let Some((_, apt)) = db.by_code(&k_code) {
            return Some(apt);
        }
    }
    None
}

fn decode_apt_geometry(
    rec: &NavPointRecord,
    apt: Option<&AirportRecord>,
) -> (Option<u16>, Option<u16>, i32, i32, Vec<String>) {
    let prim_bits = rec.aux0 & 0x1FF;
    let sec_bits = (rec.aux0 >> 9) & 0x7F;
    let mut prim_hdg = if prim_bits < 180 { Some(prim_bits) } else { None };
    let sec_step = if (rec.flags & FLAG_APT_CROSS_RUNWAY) != 0 && sec_bits < 12 {
        Some(sec_bits.saturating_mul(15))
    } else {
        None
    };

    let mut elev_ft = 0_i32;
    let mut longest_ft = i32::from(rec.aux1).saturating_mul(100);
    let mut runways = Vec::new();
    if let Some(a) = apt {
        elev_ft = (f64::from(a.elevation_msl_m) * 3.280_839_9).round() as i32;
        if longest_ft == 0 {
            longest_ft = (f64::from(a.longest_runway_m) * 3.280_839_9).round() as i32;
        }
        if prim_hdg.is_none() {
            prim_hdg = a
                .runways
                .iter()
                .max_by(|x, y| x.length_m.total_cmp(&y.length_m))
                .and_then(|r| r.ends.first())
                .map(|e| (f64::from(e.true_heading_deg).rem_euclid(180.0).round() as u16) % 180);
        }
        for rwy in &a.runways {
            for end in &rwy.ends {
                let t = end.designator.as_str();
                if !t.is_empty() {
                    runways.push(t.to_owned());
                }
            }
        }
    }
    (prim_hdg, sec_step, elev_ft, longest_ft, runways)
}

fn quantize_5(hdg_deg: u16) -> u16 {
    (((hdg_deg + 2) / 5) % 36).saturating_mul(5)
}

fn airport_tier_and_priority(
    kind: NavPointKind,
    apt: Option<&AirportRecord>,
    flags_tuple: (bool, bool, bool, bool, bool, bool),
    longest_ft: i32,
) -> (u8, u16) {
    let (towered, hard, has_fuel, is_private, over_8069, has_beacon) = flags_tuple;
    let tier = if is_private || kind == NavPointKind::Heliport {
        AerodromeTier::Tier4Minor as u8
    } else if let Some(a) = apt {
        a.tier as u8
    } else if towered && over_8069 {
        1
    } else if towered || (hard && longest_ft >= 4400) {
        2
    } else if hard {
        3
    } else {
        4
    };
    let priority = match tier {
        1 => {
            let len_penalty = 12_u16.saturating_sub((longest_ft.max(0) / 1000).min(12) as u16);
            10_u16
                .saturating_add(len_penalty)
                .saturating_add(if has_fuel { 0 } else { 2 })
        }
        2 => {
            let len_penalty = 10_u16.saturating_sub((longest_ft.max(0) / 800).min(10) as u16);
            40_u16
                .saturating_add(if towered { 0 } else { 12 })
                .saturating_add(len_penalty)
                .saturating_add(if has_fuel { 0 } else { 2 })
        }
        3 => {
            let len_penalty = 12_u16.saturating_sub((longest_ft.max(0) / 400).min(12) as u16);
            80_u16
                .saturating_add(len_penalty)
                .saturating_add(if has_fuel { 0 } else { 4 })
                .saturating_add(if has_beacon { 0 } else { 2 })
        }
        _ => {
            let base: u16 = if is_private {
                180
            } else if kind == NavPointKind::Heliport {
                165
            } else if kind == NavPointKind::SeaplaneBase {
                155
            } else {
                130
            };
            let len_penalty = 12_u16.saturating_sub((longest_ft.max(0) / 400).min(12) as u16);
            base.saturating_add(len_penalty)
                .saturating_add(if has_fuel { 0 } else { 3 })
        }
    };
    (tier, priority)
}

#[allow(clippy::too_many_arguments)]
fn build_airport_symbol_id(
    kind: NavPointKind,
    all_water: bool,
    towered: bool,
    hard: bool,
    has_fuel: bool,
    has_beacon: bool,
    is_private: bool,
    is_military: bool,
    over_8069: bool,
    prim_hdg: Option<u16>,
    sec_step: Option<u16>,
) -> (String, bool) {
    let kind_tok = if kind == NavPointKind::Heliport {
        "heli"
    } else if all_water {
        "sea"
    } else if is_private && !towered {
        "r"
    } else if is_military && !hard {
        "mil"
    } else if hard && over_8069 {
        "xl"
    } else if hard {
        "h"
    } else {
        "s"
    };
    let ink_tok = if all_water { "c" } else if towered { "b" } else { "m" };
    let mut symbol_id = format!("apt_{kind_tok}_{ink_tok}");
    if has_fuel {
        symbol_id.push_str("_f");
    }
    if has_beacon {
        symbol_id.push_str("_b");
    }
    let map_aligned = matches!(kind_tok, "h" | "xl");
    if map_aligned && let Some(h) = prim_hdg {
        symbol_id.push_str(&format!("_r{:03}", quantize_5(h)));
        if let Some(xh) = sec_step {
            symbol_id.push_str(&format!("_x{:03}", quantize_5(xh)));
        }
    }
    (symbol_id, map_aligned)
}

fn classify_airport_like(
    rec: &NavPointRecord,
    airport_db: &AirportDatabase,
    style: AeroChartStyle,
) -> ClassifiedNavFeature {
    let apt = lookup_airport(airport_db, &rec.ident);
    let has_v2 = rec.flags != 0 || rec.aux0 != 0xFFFF || rec.aux1 != 0;
    let towered = if has_v2 { (rec.flags & FLAG_APT_TOWERED) != 0 } else { apt.is_some_and(|a| a.towered) };
    let hard = if has_v2 { (rec.flags & FLAG_APT_HARD_SURFACE) != 0 } else { apt.is_some_and(|a| a.hard_surface) };
    let has_fuel = (rec.flags & FLAG_APT_HAS_FUEL) != 0;
    let has_beacon = (rec.flags & FLAG_APT_HAS_BEACON) != 0;
    let beacon_part_time = (rec.flags & FLAG_APT_BEACON_PART_TIME) != 0;
    let has_lgt = (rec.flags & FLAG_APT_HAS_LIGHTING) != 0;
    let part_lgt = (rec.flags & FLAG_APT_LIGHTING_PART_TIME) != 0;
    let is_private = (rec.flags & FLAG_APT_PRIVATE) != 0;
    let is_military = (rec.flags & FLAG_APT_MILITARY) != 0;
    let (prim_hdg, sec_step, elev_ft, longest_ft, runways) = decode_apt_geometry(rec, apt);
    let over_8069 = (rec.flags & FLAG_APT_LONG_RWY_OVER_8069) != 0 || longest_ft > 8069;
    let all_water = rec.kind == NavPointKind::SeaplaneBase
        || apt.is_some_and(|a| !a.runways.is_empty() && a.runways.iter().all(|r| r.surface == RunwaySurfaceKind::Water));

    let (symbol_id, map_aligned) = build_airport_symbol_id(
        rec.kind, all_water, towered, hard, has_fuel, has_beacon, is_private, is_military,
        over_8069, prim_hdg, sec_step,
    );
    let (tier, priority) = airport_tier_and_priority(
        rec.kind,
        apt,
        (towered, hard, has_fuel, is_private, over_8069, has_beacon),
        longest_ft,
    );
    let tag_palette = if all_water { "apt_water" } else if towered { "apt_twr" } else { "apt_ntwr" };
    let lighting_code = if has_lgt { if part_lgt { "*L" } else { "L" } } else { "" };
    let ident = apt.map_or_else(|| rec.ident.clone(), |a| a.ids.primary.to_string());
    let name = apt.map_or_else(
        || rec.name.clone(),
        |a| if a.municipality.is_empty() { a.name.to_string() } else { format!("{} · {}", a.name, a.municipality) },
    );

    ClassifiedNavFeature {
        ident: ident.clone(),
        kind: rec.kind,
        name,
        region: rec.state.clone(),
        lat_deg: apt.map_or(rec.lat_deg, |a| a.lat_deg),
        lon_deg: apt.map_or(rec.lon_deg, |a| a.lon_deg),
        elev_ft,
        symbol_id,
        tag_label: ident,
        tag_palette,
        lighting_code,
        light_halo: style != AeroChartStyle::Base,
        map_aligned,
        towered,
        hard_surface: hard,
        has_fuel,
        has_beacon,
        beacon_part_time,
        mag_var_deg: None,
        is_private,
        is_military,
        is_cnf: false,
        rwy_hdg_deg: prim_hdg.map(f64::from),
        longest_rwy_ft: longest_ft,
        tier,
        priority,
        runways,
        use_true_runway_pattern: false,
        beacon_north_lat_deg: None,
    }
}
