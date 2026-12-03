//! Integration tests for `SIMWPT02` FAA CUG / ForeFlight data-driven symbology, cycle gating,
//! tap picking, and SDF vector sprite pixel invariants.

use sim_flightdeck::navdata::simwpt::{
    CATEGORY_BIT_ALL, FLAG_APT_BEACON_PART_TIME, FLAG_APT_CROSS_RUNWAY, FLAG_APT_HARD_SURFACE,
    FLAG_APT_HAS_BEACON, FLAG_APT_HAS_FUEL, FLAG_APT_HAS_LIGHTING, FLAG_APT_LIGHTING_PART_TIME,
    FLAG_APT_LONG_RWY_OVER_8069, FLAG_APT_PRIVATE, FLAG_APT_TOWERED, FLAG_FIX_CNF,
    FLAG_FIX_COMPULSORY, FLAG_FIX_REPORTING, FLAG_FIX_RNAV_WP,
};
use sim_flightdeck::{
    DisplayMetrics, FlightDeckSession, NavdataCycleWindow, PlanetaryReference,
    compute_map_symbology_scale, render_aero_sprite_rgba,
};

struct TestWpt<'a> {
    ident: &'a str,
    kind: u8,
    state: &'a str,
    lat: f64,
    lon: f64,
    name: &'a str,
    flags: u32,
    aux0: u16,
    aux1: u16,
}

fn encode_synthetic_simwpt(records: &[TestWpt<'_>], is_v2: bool) -> Vec<u8> {
    let (mut table, mut pool) = (Vec::new(), Vec::new());
    let mut sorted: Vec<&TestWpt<'_>> = records.iter().collect();
    if is_v2 {
        sorted.sort_by(|a, b| a.ident.cmp(b.ident));
    }
    for r in sorted {
        let mut ident_bytes = [0_u8; 8];
        for (dst, src) in ident_bytes.iter_mut().zip(r.ident.as_bytes()) {
            *dst = *src;
        }
        let nb = r.name.as_bytes();
        let nlen = u8::try_from(nb.len().min(250)).unwrap_or(0);
        let poff = u32::try_from(pool.len()).unwrap_or(0);
        if let Some(slice) = nb.get(..usize::from(nlen)) {
            pool.extend_from_slice(slice);
        }
        let mut st = [0_u8; 2];
        for (dst, src) in st.iter_mut().zip(r.state.as_bytes()) {
            *dst = *src;
        }
        table.extend_from_slice(&ident_bytes);
        table.extend_from_slice(&[r.kind, nlen, st[0], st[1]]);
        table.extend_from_slice(&((r.lat * 1_000_000.0).round() as i32).to_le_bytes());
        table.extend_from_slice(&((r.lon * 1_000_000.0).round() as i32).to_le_bytes());
        table.extend_from_slice(&poff.to_le_bytes());
        if is_v2 {
            table.extend_from_slice(&r.flags.to_le_bytes());
            table.extend_from_slice(&r.aux0.to_le_bytes());
            table.extend_from_slice(&r.aux1.to_le_bytes());
        }
    }
    let mut out = Vec::with_capacity(16 + table.len() + pool.len());
    out.extend_from_slice(if is_v2 { b"SIMWPT02" } else { b"SIMWPT01" });
    out.extend_from_slice(&(if is_v2 { 2_u32 } else { 1_u32 }).to_le_bytes());
    out.extend_from_slice(&u32::try_from(records.len()).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&pool);
    out
}

fn build_synthetic_simwpt2(records: &[TestWpt<'_>]) -> Vec<u8> {
    encode_synthetic_simwpt(records, true)
}

fn wpt<'a>(
    ident: &'a str,
    kind: u8,
    lat: f64,
    lon: f64,
    flags: u32,
    aux0: u16,
    aux1: u16,
) -> TestWpt<'a> {
    TestWpt {
        ident,
        kind,
        state: "NJ",
        lat,
        lon,
        name: ident,
        flags,
        aux0,
        aux1,
    }
}

fn synthetic_nj_corridor_simwpt2() -> Vec<u8> {
    let ewr_f = FLAG_APT_TOWERED
        | FLAG_APT_HARD_SURFACE
        | FLAG_APT_HAS_FUEL
        | FLAG_APT_HAS_BEACON
        | FLAG_APT_HAS_LIGHTING
        | FLAG_APT_LONG_RWY_OVER_8069
        | FLAG_APT_CROSS_RUNWAY;
    let f47n =
        FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL | FLAG_APT_HAS_BEACON | FLAG_APT_HAS_LIGHTING;
    let fn51 = FLAG_APT_HARD_SURFACE
        | FLAG_APT_HAS_FUEL
        | FLAG_APT_HAS_LIGHTING
        | FLAG_APT_LIGHTING_PART_TIME
        | FLAG_APT_BEACON_PART_TIME;
    build_synthetic_simwpt2(&[
        TestWpt {
            ident: "KEWR",
            kind: 0,
            state: "NJ",
            lat: 40.6895,
            lon: -74.1745,
            name: "Newark Liberty Intl",
            flags: ewr_f,
            aux0: (6 << 9) | 26,
            aux1: 110,
        },
        wpt("47N", 0, 40.5784, -74.6020, f47n, (0x7F << 9) | 56, 35),
        wpt("N51", 0, 40.5836, -74.7364, fn51, (0x7F << 9) | 29, 56),
        wpt("SOFTF", 0, 40.3500, -74.8500, FLAG_APT_HAS_FUEL, 0xFFFF, 24),
        wpt("SOFT0", 0, 40.2500, -74.9500, 0, 0xFFFF, 18),
        wpt("PRVT1", 0, 40.7500, -74.9000, FLAG_APT_PRIVATE, 0xFFFF, 20),
        wpt(
            "NJ51",
            10,
            40.8200,
            -74.5000,
            FLAG_APT_HAS_LIGHTING,
            0xFFFF,
            1,
        ),
        wpt("6N7", 11, 40.7340, -73.9720, 0, 0xFFFF, 100),
        wpt("SBJ", 2, 40.5830, -74.7418, 0, 168, 0),
        wpt("GTN", 5, 38.9219, -77.0725, 0, 0xFFFF, 0),
        wpt("NDME1", 9, 40.1500, -74.2000, 0, 0xFFFF, 0),
        wpt(
            "CMPRP",
            6,
            40.4200,
            -74.4000,
            FLAG_FIX_REPORTING | FLAG_FIX_COMPULSORY,
            0xFFFF,
            0,
        ),
        wpt(
            "RNAVC",
            6,
            40.4800,
            -74.2000,
            FLAG_FIX_RNAV_WP | FLAG_FIX_COMPULSORY,
            0xFFFF,
            0,
        ),
        wpt("CFWBG", 6, 40.3000, -74.0500, FLAG_FIX_CNF, 0xFFFF, 0),
    ])
}

fn assert_vfr_corridor_contains(vfr_geo: &str) {
    for needle in [
        "\"symbol_id\":\"apt_xl_b_f_b_r025_x090\"",
        "\"icon_id\":\"aero:apt_xl_b_f_b_r025_x090_lh\"",
        "\"symbol_id\":\"apt_h_m_f_b_r055\"",
        "\"symbol_id\":\"apt_h_m_f_r030\"",
        "aero_tag:apt_ntwr|N51|*L",
        "\"symbol_id\":\"apt_s_m_f\"",
        "\"symbol_id\":\"apt_s_m\"",
        "\"symbol_id\":\"apt_r_m\"",
        "\"symbol_id\":\"apt_heli_m\"",
        "\"symbol_id\":\"apt_sea_c\"",
        "\"symbol_id\":\"nav_vordme\"",
        "\"has_mag_rose\":true,\"mag_var_deg\":-12.0",
        "\"has_beacon\":false,\"has_beacon_part_time\":true",
        "\"symbol_id\":\"nav_ndb\"",
        "\"symbol_id\":\"nav_ndb_dme\"",
        "\"symbol_id\":\"fix_rp_compulsory\"",
        "\"symbol_id\":\"fix_wp_compulsory\"",
        "\"symbol_id\":\"fix_cnf\"",
        "aero_tag:fix_cnf|(CFWBG)",
    ] {
        assert!(vfr_geo.contains(needle), "missing {needle}");
    }
}

#[test]
fn simwpt2_classifies_faa_airports_navaids_fixes_and_enforces_cycle() -> Result<(), String> {
    let simwpt = synthetic_nj_corridor_simwpt2();
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())
        .map_err(|e| format!("session init failed: {e}"))?;
    let eff_from = 1_795_000_000.0;
    let eff_until = eff_from + 28.0 * 86_400.0;
    let cycle = NavdataCycleWindow {
        airac_code: "2612".to_owned(),
        effective_date: "2026-11-26".to_owned(),
        effective_from_utc_s: eff_from,
        effective_until_utc_s: eff_until,
    };
    assert!(session.load_navdata_simwpt(&simwpt, cycle));
    let eval_utc = eff_from + 3_600.0;
    let bbox = (38.5, -77.5, 41.2, -73.5);
    assert_vfr_corridor_contains(&session.aero_points_geojson(
        bbox,
        11.8,
        CATEGORY_BIT_ALL,
        1,
        true,
        eval_utc,
    ));

    let base_geo = session.aero_points_geojson(bbox, 11.8, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(base_geo.contains("\"icon_id\":\"aero:apt_xl_b_f_b_r025_x090\""));

    let ifr_geo = session.aero_points_geojson(bbox, 11.8, CATEGORY_BIT_ALL, 2, true, eval_utc);
    assert!(ifr_geo.contains("\"symbol_id\":\"nav_ndb_ifr\""));
    assert!(ifr_geo.contains("\"symbol_id\":\"nav_ndb_dme_ifr\""));
    assert!(ifr_geo.contains("\"icon_id\":\"aero:nav_ndb_ifr_lh\""));

    assert_eq!(
        session.aero_points_geojson(bbox, 3.0, CATEGORY_BIT_ALL, 1, false, eval_utc),
        "{\"type\":\"FeatureCollection\",\"features\":[]}"
    );
    let overview_geo = session.aero_points_geojson(bbox, 5.5, CATEGORY_BIT_ALL, 1, true, eval_utc);
    assert!(overview_geo.contains("\"symbol_id\":\"apt_ov_b_f\""));
    assert!(!overview_geo.contains("\"symbol_id\":\"apt_xl_b_f_b_r030_x090\""));
    assert!(overview_geo.contains("\"icon_id\":\"aero:apt_ov_b_f_lh\""));

    assert_eq!(
        session.aero_points_geojson(bbox, 11.8, CATEGORY_BIT_ALL, 1, false, eff_until + 5.0),
        "{\"type\":\"FeatureCollection\",\"features\":[]}"
    );
    Ok(())
}

fn pixel_at(img: &sim_flightdeck::RenderedAeroSprite, x: u32, y: u32) -> [u8; 4] {
    let off = usize::try_from((y * img.width + x) * 4).unwrap_or(0);
    [
        img.rgba.get(off).copied().unwrap_or(0),
        img.rgba.get(off + 1).copied().unwrap_or(0),
        img.rgba.get(off + 2).copied().unwrap_or(0),
        img.rgba.get(off + 3).copied().unwrap_or(0),
    ]
}

#[test]
fn scale_engine_adapts_across_screens_and_preserves_hierarchy() {
    let ipad_pro_11 = compute_map_symbology_scale(DisplayMetrics {
        viewport_width_pt: 1210.0,
        viewport_height_pt: 834.0,
        pixels_per_inch: 264.0,
        backing_scale: 2.0,
        viewing_distance_mm: 0.0,
        user_scale: 1.0,
    });
    assert!((ipad_pro_11.adaptive_scale - 1.0).abs() < 0.02);

    let ipad_mini = compute_map_symbology_scale(DisplayMetrics {
        viewport_width_pt: 1133.0,
        viewport_height_pt: 744.0,
        pixels_per_inch: 326.0,
        backing_scale: 2.0,
        viewing_distance_mm: 0.0,
        user_scale: 1.0,
    });
    assert!(
        ipad_mini.adaptive_scale > 1.05,
        "mini={}",
        ipad_mini.adaptive_scale
    );

    let iphone = compute_map_symbology_scale(DisplayMetrics {
        viewport_width_pt: 852.0,
        viewport_height_pt: 393.0,
        pixels_per_inch: 460.0,
        backing_scale: 3.0,
        viewing_distance_mm: 0.0,
        user_scale: 1.0,
    });
    assert!(
        (0.84..=0.95).contains(&iphone.adaptive_scale),
        "iphone={}",
        iphone.adaptive_scale
    );

    let desktop = compute_map_symbology_scale(DisplayMetrics {
        viewport_width_pt: 1728.0,
        viewport_height_pt: 1117.0,
        pixels_per_inch: 254.0,
        backing_scale: 2.0,
        viewing_distance_mm: 0.0,
        user_scale: 1.0,
    });
    assert!(
        desktop.adaptive_scale > 1.15,
        "desktop={}",
        desktop.adaptive_scale
    );

    // Monotonic visual hierarchy: Ownship > Traffic TA/RA > Traffic Airborne > Airport circle > NAVAID > Fix
    assert!(ipad_pro_11.ownship_icon_scale * 31.0 > ipad_pro_11.traffic_icon_z8 * 27.2);
    assert!(ipad_pro_11.traffic_icon_z8 * 27.2 > ipad_pro_11.traffic_icon_z8 * 17.6);
    assert!(ipad_pro_11.traffic_icon_z8 * 17.6 > ipad_pro_11.aero_icon_z7 * 16.8);
    assert!(ipad_pro_11.aero_icon_z7 * 16.8 > ipad_pro_11.aero_icon_z7 * 13.2);
}

fn assert_kewr_invariants(
    session: &FlightDeckSession,
    eval_utc: f64,
    z7: &str,
    z9: &str,
    z105: &str,
) {
    let bbox = (40.4, -75.0, 40.9, -74.0);
    assert!(z7.contains("\"type\":\"Feature\",\"id\":"));
    let extract_kewr_id = |geo: &str| -> Option<String> {
        let pos = geo.find("\"ident\":\"KEWR\",\"kind\":\"airport\"")?;
        let head = geo
            .get(..pos)?
            .rsplit("{\"type\":\"Feature\",\"id\":")
            .next()?;
        Some(head.split(',').next()?.to_owned())
    };
    let (id7, id9, id105) = (
        extract_kewr_id(z7),
        extract_kewr_id(z9),
        extract_kewr_id(z105),
    );
    assert!(id7.is_some() && id7 == id9 && id9 == id105);

    let z92 = session.aero_points_geojson(bbox, 9.2, CATEGORY_BIT_ALL, 0, false, eval_utc);
    let z108 = session.aero_points_geojson(bbox, 10.8, CATEGORY_BIT_ALL, 0, false, eval_utc);
    let beacon_lat = |geo: &str| -> Option<String> {
        Some(
            geo.get(geo.find("\"beacon_north_lat\":")?..)?
                .split(',')
                .next()?
                .to_owned(),
        )
    };
    assert_eq!(beacon_lat(&z92), beacon_lat(&z108));

    let z106 = session.aero_points_geojson(bbox, 10.6, CATEGORY_BIT_ALL, 0, false, eval_utc);
    let z109 = session.aero_points_geojson(bbox, 10.9, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert_eq!(z106, z109);
}

#[test]
fn iac2_dynamic_crossover_switches_large_airports_to_true_runways_before_small_airports()
-> Result<(), String> {
    let simwpt = synthetic_nj_corridor_simwpt2();
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())
        .map_err(|e| format!("session init failed: {e}"))?;
    let (cycle, eval_utc) = test_cycle_2612();
    assert!(session.load_navdata_simwpt(&simwpt, cycle));
    let bbox = (40.4, -75.0, 40.9, -74.0);

    let z7 = session.aero_points_geojson(bbox, 7.0, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(
        z7.contains("\"symbol_id\":\"apt_ov_b_f\"") && !z7.contains("\"kind\":\"iac_runway_line\"")
    );

    let z9 = session.aero_points_geojson(bbox, 9.0, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(z9.contains("\"ident\":\"KEWR\"") && z9.contains("\"display_name\":\"NEWARK LIBERTY"));
    assert!(!z9.contains("NEWARK LIBERTY INTL ·"));
    assert!(z9.contains("\"kind\":\"iac_runway_line\",\"ident\":\"KEWR\""));
    assert!(
        z9.contains("\"width_scale\":")
            && z9.contains("\"kind\":\"iac_runway_end\",\"ident\":\"KEWR\"")
    );
    assert!(
        z9.contains("\"ident\":\"N51\"")
            && !z9.contains("\"kind\":\"iac_runway_line\",\"ident\":\"N51\"")
    );

    let z105 = session.aero_points_geojson(bbox, 10.5, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(z105.contains("\"kind\":\"iac_runway_line\",\"ident\":\"N51\""));
    assert!(z105.contains("\"kind\":\"iac_runway_end\",\"ident\":\"N51\""));
    assert_kewr_invariants(&session, eval_utc, &z7, &z9, &z105);
    Ok(())
}

fn build_synthetic_simwpt1(records: &[TestWpt<'_>]) -> Vec<u8> {
    encode_synthetic_simwpt(records, false)
}

fn test_cycle_2612() -> (NavdataCycleWindow, f64) {
    let eff = 1_795_000_000.0;
    let c = NavdataCycleWindow {
        airac_code: "2612".to_owned(),
        effective_date: "2026-11-26".to_owned(),
        effective_from_utc_s: eff,
        effective_until_utc_s: eff + 28.0 * 86_400.0,
    };
    (c, eff + 60.0)
}

#[test]
fn simwpt1_supplemented_by_simwpt2_restores_fuel_ticks_and_beacons() -> Result<(), String> {
    let simwpt1 = build_synthetic_simwpt1(&[
        wpt("KEWR", 0, 40.6895, -74.1745, 0, 0xFFFF, 0),
        wpt("47N", 0, 40.5784, -74.6020, 0, 0xFFFF, 0),
        wpt("N51", 0, 40.5836, -74.7364, 0, 0xFFFF, 0),
        wpt("SOFT0", 0, 40.2500, -74.9500, 0, 0xFFFF, 0),
    ]);
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())
        .map_err(|e| format!("{e}"))?;
    let (cycle, t) = test_cycle_2612();
    assert!(session.load_navdata_simwpt(&simwpt1, cycle));
    let before = session.aero_points_geojson(
        (39.5, -75.5, 41.2, -73.5),
        11.8,
        CATEGORY_BIT_ALL,
        0,
        false,
        t,
    );
    assert!(!before.contains("apt_h_m_f_b_r055"));
    assert_eq!(
        session.supplement_navdata_simwpt_v2(&synthetic_nj_corridor_simwpt2()),
        4
    );
    let after = session.aero_points_geojson(
        (39.5, -75.5, 41.2, -73.5),
        11.8,
        CATEGORY_BIT_ALL,
        0,
        false,
        t,
    );
    assert!(
        after.contains("\"symbol_id\":\"apt_h_m_f_b_r055\"")
            && after.contains("\"symbol_id\":\"apt_h_m_f_r030\"")
    );
    let with_ticks = render_aero_sprite_rgba("apt_ov_m_f", 2.0).ok_or("missing apt_ov_m_f")?;
    let no_ticks = render_aero_sprite_rgba("apt_ov_m", 2.0).ok_or("missing apt_ov_m")?;
    assert!(
        pixel_at(
            &with_ticks,
            with_ticks.width / 2 + 15,
            with_ticks.height / 2
        )[3] >= 200
    );
    assert_eq!(
        pixel_at(&no_ticks, with_ticks.width / 2 + 15, with_ticks.height / 2)[3],
        0
    );
    Ok(())
}

#[test]
fn regional_zoom_admits_high_airport_density_independent_of_navaids() -> Result<(), String> {
    let mut recs = vec![
        wpt(
            "A1T",
            0,
            40.68,
            -74.17,
            FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL,
            0xFFFF,
            80,
        ),
        wpt(
            "A2T",
            0,
            40.86,
            -74.02,
            FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL,
            0xFFFF,
            50,
        ),
        wpt("A3T", 0, 40.50, -74.35, FLAG_APT_HARD_SURFACE, 0xFFFF, 46),
    ];
    for (idx, ident) in ["V01", "V02", "V03", "V04", "V05", "V06"]
        .iter()
        .enumerate()
    {
        let base = [(40.68, -74.17), (40.86, -74.02), (40.50, -74.35)][idx % 3];
        recs.push(wpt(ident, 2, base.0, base.1, 0, 180, 0));
    }
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())
        .map_err(|e| format!("{e}"))?;
    let (cycle, t) = test_cycle_2612();
    assert!(session.load_navdata_simwpt(&build_synthetic_simwpt2(&recs), cycle));
    let out = session.aero_points_geojson(
        (40.0, -75.0, 41.5, -73.0),
        7.2,
        CATEGORY_BIT_ALL,
        0,
        false,
        t,
    );
    for apt in ["A1T", "A2T", "A3T"] {
        assert!(
            out.contains(&format!("\"ident\":\"{apt}\"")),
            "missing {apt}"
        );
    }
    Ok(())
}
