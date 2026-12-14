//! Airport, heliport, and seaplane base classification for `SIMWPT01`/`SIMWPT02`.

use flightbag::{AerodromeTier, AirportDatabase, AirportRecord, RunwaySurfaceKind};

use super::{AeroChartStyle, ClassifiedNavFeature};
use crate::navdata::simwpt::{
    FLAG_APT_BEACON_PART_TIME, FLAG_APT_CROSS_RUNWAY, FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON,
    FLAG_APT_HAS_FUEL, FLAG_APT_HAS_LIGHTING, FLAG_APT_LIGHTING_PART_TIME,
    FLAG_APT_LONG_RWY_OVER_8069, FLAG_APT_MILITARY, FLAG_APT_PRIVATE, FLAG_APT_TOWERED,
    NavPointKind, NavPointRecord,
};

pub(crate) fn lookup_airport<'a>(
    db: &'a AirportDatabase,
    ident: &str,
) -> Option<&'a AirportRecord> {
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
    let mut prim_hdg = (prim_bits < 180).then_some(prim_bits);
    let sec_step = ((rec.flags & FLAG_APT_CROSS_RUNWAY) != 0 && sec_bits < 12)
        .then(|| sec_bits.saturating_mul(15));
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
    flags_tuple: (bool, bool, bool, bool, bool, bool, bool),
    longest_ft: i32,
) -> (u8, u16) {
    let (towered, hard, has_fuel, is_private, is_military, over_8069, has_beacon) = flags_tuple;
    let is_minor_private = is_private && !is_military && !towered;
    let tier = if is_minor_private || kind == NavPointKind::Heliport {
        AerodromeTier::Tier4Minor as u8
    } else if let Some(a) = apt {
        a.tier as u8
    } else if (towered || is_military) && over_8069 {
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
            let base: u16 = if is_minor_private {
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
    let ink_tok = if all_water {
        "c"
    } else if towered {
        "b"
    } else {
        "m"
    };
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

struct AptFlags {
    towered: bool,
    hard: bool,
    has_fuel: bool,
    has_beacon: bool,
    beacon_part_time: bool,
    lighting_code: &'static str,
    is_private: bool,
    is_military: bool,
}

fn decode_apt_flags(rec: &NavPointRecord, apt: Option<&AirportRecord>) -> AptFlags {
    let has_v2 = rec.flags != 0 || rec.aux0 != 0xFFFF || rec.aux1 != 0;
    let has_lgt = (rec.flags & FLAG_APT_HAS_LIGHTING) != 0;
    let part_lgt = (rec.flags & FLAG_APT_LIGHTING_PART_TIME) != 0;
    AptFlags {
        towered: if has_v2 {
            (rec.flags & FLAG_APT_TOWERED) != 0
        } else {
            apt.is_some_and(|a| a.towered)
        },
        hard: if has_v2 {
            (rec.flags & FLAG_APT_HARD_SURFACE) != 0
        } else {
            apt.is_some_and(|a| a.hard_surface)
        },
        has_fuel: (rec.flags & FLAG_APT_HAS_FUEL) != 0,
        has_beacon: (rec.flags & FLAG_APT_HAS_BEACON) != 0,
        beacon_part_time: (rec.flags & FLAG_APT_BEACON_PART_TIME) != 0,
        lighting_code: if !has_lgt {
            ""
        } else if part_lgt {
            "*L"
        } else {
            "L"
        },
        is_private: (rec.flags & FLAG_APT_PRIVATE) != 0,
        is_military: (rec.flags & FLAG_APT_MILITARY) != 0,
    }
}

fn format_apt_identity(
    rec: &NavPointRecord,
    apt: Option<&AirportRecord>,
    all_water: bool,
    towered: bool,
) -> (String, String, &'static str) {
    let tag_palette = if all_water {
        "apt_water"
    } else if towered {
        "apt_twr"
    } else {
        "apt_ntwr"
    };
    let ident = apt.map_or_else(|| rec.ident.clone(), |a| a.ids.primary.to_string());
    let name = apt.map_or_else(
        || rec.name.clone(),
        |a| {
            if a.municipality.is_empty() {
                a.name.to_string()
            } else {
                format!("{} · {}", a.name, a.municipality)
            }
        },
    );
    (ident, name, tag_palette)
}

pub(super) fn classify_airport_like(
    rec: &NavPointRecord,
    airport_db: &AirportDatabase,
    style: AeroChartStyle,
) -> ClassifiedNavFeature {
    let apt = lookup_airport(airport_db, &rec.ident);
    let fl = decode_apt_flags(rec, apt);
    let (prim_hdg, sec_step, elev_ft, longest_ft, runways) = decode_apt_geometry(rec, apt);
    let over_8069 = (rec.flags & FLAG_APT_LONG_RWY_OVER_8069) != 0 || longest_ft > 8069;
    let all_water = rec.kind == NavPointKind::SeaplaneBase
        || apt.is_some_and(|a| {
            !a.runways.is_empty()
                && a.runways
                    .iter()
                    .all(|r| r.surface == RunwaySurfaceKind::Water)
        });
    let (symbol_id, map_aligned) = build_airport_symbol_id(
        rec.kind,
        all_water,
        fl.towered,
        fl.hard,
        fl.has_fuel,
        fl.has_beacon,
        fl.is_private,
        fl.is_military,
        over_8069,
        prim_hdg,
        sec_step,
    );
    let (tier, priority) = airport_tier_and_priority(
        rec.kind,
        apt,
        (
            fl.towered,
            fl.hard,
            fl.has_fuel,
            fl.is_private,
            fl.is_military,
            over_8069,
            fl.has_beacon,
        ),
        longest_ft,
    );
    let (ident, name, tag_palette) = format_apt_identity(rec, apt, all_water, fl.towered);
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
        lighting_code: fl.lighting_code,
        light_halo: style != AeroChartStyle::Base,
        map_aligned,
        towered: fl.towered,
        hard_surface: fl.hard,
        has_fuel: fl.has_fuel,
        has_beacon: fl.has_beacon,
        beacon_part_time: fl.beacon_part_time,
        mag_var_deg: None,
        is_private: fl.is_private,
        is_military: fl.is_military,
        is_cnf: false,
        rwy_hdg_deg: prim_hdg.map(f64::from),
        longest_rwy_ft: longest_ft,
        tier,
        priority,
        runways,
        use_true_runway_pattern: false,
        beacon_north_lat_deg: None,
        rwy_tier: None,
        detail_symbol_id: None,
    }
}
