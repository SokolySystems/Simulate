//! Data-driven FAA Chart Users' Guide / IAC 1 / ForeFlight symbol classification,
//! zoom-banded admission, and deterministic screen-space decluttering.

mod airport;
/// Zoom-banded viewport admission, Mercator screen-cell decluttering, and planetary sites.
pub mod layout;
mod planetary;

use airport::classify_airport_like;
pub(crate) use airport::lookup_airport;
use flightbag::{AirportDatabase, AirportRecord};
use great_circle::LatLon;
pub(crate) use layout::is_legacy_vot_record;
pub use layout::{select_viewport_features, select_viewport_features_with_filter};
pub use planetary::planetary_sites;

/// Monotonic MapLibre zoom thresholds at which paved airport symbols transition cleanly
/// to IAC true-to-scale runway outlines (`0` longest -> `4` shortest).
pub const RWY_CROSSOVER_ZOOMS: [f64; 5] = [8.5, 9.3, 10.0, 10.5, 11.4];

/// Detail zoom threshold at which Sectional/TAC runway casings turn off and circular
/// airport reference symbols reappear cleanly inside detailed airport pavement.
pub const RWY_DETAIL_ZOOM: f64 = 13.4;

/// Longest paved runway length in feet for `apt`, or `0` when unpaved/absent.
#[must_use]
pub fn longest_paved_runway_ft(apt: &AirportRecord) -> i32 {
    let max_m = apt
        .runways
        .iter()
        .filter(|r| !r.surface.is_unpaved())
        .map(|r| f64::from(r.length_m))
        .fold(0.0_f64, f64::max);
    (max_m / 0.3048).round() as i32
}

/// Deterministic IAC crossover zoom tier (`0..=4`) shared across navdata and `airport_runways`.
#[must_use]
pub fn airport_runway_crossover_tier(apt: &AirportRecord) -> Option<u8> {
    let longest_ft = longest_paved_runway_ft(apt);
    if longest_ft < 1_000 {
        return None;
    }
    let len_m = f64::from(longest_ft) * 0.3048;
    let cos_lat = apt.lat_deg.to_radians().cos().abs().max(0.15);
    let z_exact = ((18.5 * 78_271.517 * cos_lat) / len_m).log2();
    let idx = RWY_CROSSOVER_ZOOMS
        .iter()
        .position(|&z| z_exact <= z)
        .unwrap_or(RWY_CROSSOVER_ZOOMS.len().saturating_sub(1));
    u8::try_from(idx).ok()
}

use super::simwpt::{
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
    /// Shared deterministic IAC crossover zoom tier (`0..=4`) when paved airport geometry exists.
    pub rwy_tier: Option<u8>,
    /// Circular ARP airport icon suffix shown once runway detail casing turns off at high zoom.
    pub detail_symbol_id: Option<String>,
    /// True when this radio navaid sits on or adjacent (`<= 1.6 km`) to a paved airport layout.
    pub colocated_vor: bool,
}

impl ClassifiedNavFeature {
    /// Where the feature is.
    #[must_use]
    pub const fn position(&self) -> LatLon {
        LatLon::new(self.lat_deg, self.lon_deg)
    }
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
            if ifr {
                "nav_ndb_dme_ifr"
            } else {
                "nav_ndb_dme"
            },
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
        rwy_tier: None,
        detail_symbol_id: None,
        colocated_vor: false,
    }
}

fn fix_or_site_spec(rec: &NavPointRecord) -> (&'static str, &'static str, String, u8, u16, bool) {
    let is_comp = (rec.flags & FLAG_FIX_COMPULSORY) != 0;
    let is_cnf = (rec.flags & FLAG_FIX_CNF) != 0;
    let is_rep = (rec.flags & FLAG_FIX_REPORTING) != 0;
    let is_rnav = (rec.flags & FLAG_FIX_RNAV_WP) != 0;
    if rec.kind == NavPointKind::PlanetarySite {
        (
            "site_planetary",
            "site_planet",
            rec.ident.clone(),
            1,
            15,
            is_cnf,
        )
    } else if rec.kind == NavPointKind::VfrWaypoint {
        let clean = rec.ident.starts_with("VP");
        let sym = if clean { "fix_vfr_wp" } else { "fix_vfr_flag" };
        let pal = if clean { "fix_vfr" } else { "apt_ntwr" };
        (sym, pal, rec.ident.clone(), 4, 420, is_cnf)
    } else if is_cnf {
        (
            "fix_cnf",
            "fix_cnf",
            format!("({})", rec.ident),
            4,
            480,
            is_cnf,
        )
    } else if is_rep {
        let sym = if is_comp {
            "fix_rp_compulsory"
        } else {
            "fix_rp_open"
        };
        let prio = if is_comp { 390 } else { 445 };
        (sym, "fix_rep", rec.ident.clone(), 4, prio, is_cnf)
    } else if is_rnav || rec.flags == 0 {
        let looks_rnav = rec.ident.len() == 5 && rec.ident.bytes().all(|b| b.is_ascii_alphabetic());
        if !looks_rnav && rec.flags == 0 {
            ("fix_rp_open", "fix_rep", rec.ident.clone(), 4, 445, is_cnf)
        } else {
            let sym = if is_comp {
                "fix_wp_compulsory"
            } else {
                "fix_wp_open"
            };
            let prio = if is_comp { 385 } else { 440 };
            (sym, "fix_rnav", rec.ident.clone(), 4, prio, is_cnf)
        }
    } else {
        ("fix_rp_open", "fix_rep", rec.ident.clone(), 4, 445, is_cnf)
    }
}

fn classify_fix_or_site(rec: &NavPointRecord, style: AeroChartStyle) -> ClassifiedNavFeature {
    let (sym, pal, tag_label, tier, prio, is_cnf) = fix_or_site_spec(rec);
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
        rwy_tier: None,
        detail_symbol_id: None,
        colocated_vor: false,
    }
}
