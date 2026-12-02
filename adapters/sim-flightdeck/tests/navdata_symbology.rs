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

fn build_synthetic_simwpt2(records: &[TestWpt<'_>]) -> Vec<u8> {
    let mut table = Vec::new();
    let mut pool = Vec::new();
    let mut sorted: Vec<&TestWpt<'_>> = records.iter().collect();
    sorted.sort_by(|a, b| a.ident.cmp(b.ident));

    for r in sorted {
        let mut ident_bytes = [0_u8; 8];
        for (dst, src) in ident_bytes.iter_mut().zip(r.ident.as_bytes()) {
            *dst = *src;
        }
        let name_bytes = r.name.as_bytes();
        let name_len = u8::try_from(name_bytes.len().min(250)).unwrap_or(0);
        let pool_off = u32::try_from(pool.len()).unwrap_or(0);
        if let Some(slice) = name_bytes.get(..usize::from(name_len)) {
            pool.extend_from_slice(slice);
        }
        let mut state_bytes = [0_u8; 2];
        for (dst, src) in state_bytes.iter_mut().zip(r.state.as_bytes()) {
            *dst = *src;
        }
        let lat_e6 = (r.lat * 1_000_000.0).round() as i32;
        let lon_e6 = (r.lon * 1_000_000.0).round() as i32;

        table.extend_from_slice(&ident_bytes);
        table.push(r.kind);
        table.push(name_len);
        table.extend_from_slice(&state_bytes);
        table.extend_from_slice(&lat_e6.to_le_bytes());
        table.extend_from_slice(&lon_e6.to_le_bytes());
        table.extend_from_slice(&pool_off.to_le_bytes());
        table.extend_from_slice(&r.flags.to_le_bytes());
        table.extend_from_slice(&r.aux0.to_le_bytes());
        table.extend_from_slice(&r.aux1.to_le_bytes());
    }

    let mut out = Vec::with_capacity(16 + table.len() + pool.len());
    out.extend_from_slice(b"SIMWPT02");
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(records.len()).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&pool);
    out
}

fn wpt<'a>(ident: &'a str, kind: u8, lat: f64, lon: f64, flags: u32, aux0: u16, aux1: u16) -> TestWpt<'a> {
    TestWpt { ident, kind, state: "NJ", lat, lon, name: ident, flags, aux0, aux1 }
}

fn synthetic_nj_corridor_simwpt2() -> Vec<u8> {
    let ewr_f = FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL | FLAG_APT_HAS_BEACON
        | FLAG_APT_HAS_LIGHTING | FLAG_APT_LONG_RWY_OVER_8069 | FLAG_APT_CROSS_RUNWAY;
    let f47n = FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL | FLAG_APT_HAS_BEACON | FLAG_APT_HAS_LIGHTING;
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
        wpt("NJ51", 10, 40.8200, -74.5000, FLAG_APT_HAS_LIGHTING, 0xFFFF, 1),
        wpt("6N7", 11, 40.7340, -73.9720, 0, 0xFFFF, 100),
        wpt("SBJ", 2, 40.5830, -74.7418, 0, 168, 0),
        wpt("GTN", 5, 38.9219, -77.0725, 0, 0xFFFF, 0),
        wpt("NDME1", 9, 40.1500, -74.2000, 0, 0xFFFF, 0),
        wpt("CMPRP", 6, 40.4200, -74.4000, FLAG_FIX_REPORTING | FLAG_FIX_COMPULSORY, 0xFFFF, 0),
        wpt("RNAVC", 6, 40.4800, -74.2000, FLAG_FIX_RNAV_WP | FLAG_FIX_COMPULSORY, 0xFFFF, 0),
        wpt("CFWBG", 6, 40.3000, -74.0500, FLAG_FIX_CNF, 0xFFFF, 0),
    ])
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
    let vfr_geo = session.aero_points_geojson((38.5, -77.5, 41.2, -73.5), 11.8, CATEGORY_BIT_ALL, 1, true, eval_utc);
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

    let base_geo = session.aero_points_geojson((38.5, -77.5, 41.2, -73.5), 11.8, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(base_geo.contains("\"icon_id\":\"aero:apt_xl_b_f_b_r025_x090\""));

    let ifr_geo = session.aero_points_geojson((38.5, -77.5, 41.2, -73.5), 11.8, CATEGORY_BIT_ALL, 2, true, eval_utc);
    assert!(ifr_geo.contains("\"symbol_id\":\"nav_ndb_ifr\""));
    assert!(ifr_geo.contains("\"symbol_id\":\"nav_ndb_dme_ifr\""));
    assert!(ifr_geo.contains("\"icon_id\":\"aero:nav_ndb_ifr_lh\""));

    let globe_geo = session.aero_points_geojson((38.5, -77.5, 41.2, -73.5), 3.0, CATEGORY_BIT_ALL, 1, false, eval_utc);
    assert_eq!(globe_geo, "{\"type\":\"FeatureCollection\",\"features\":[]}");

    let overview_geo = session.aero_points_geojson((38.5, -77.5, 41.2, -73.5), 5.5, CATEGORY_BIT_ALL, 1, true, eval_utc);
    assert!(overview_geo.contains("\"symbol_id\":\"apt_ov_b_f\""));
    assert!(!overview_geo.contains("\"symbol_id\":\"apt_xl_b_f_b_r030_x090\""));
    assert!(overview_geo.contains("\"icon_id\":\"aero:apt_ov_b_f_lh\""));

    let expired_utc = eff_until + 5.0;
    assert_eq!(
        session.aero_points_geojson((38.5, -77.5, 41.2, -73.5), 11.8, CATEGORY_BIT_ALL, 1, false, expired_utc),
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
fn aero_sprites_honor_corners_and_halos() -> Result<(), String> {
    let specs = [
        "apt_xl_b_f_b_r030_x090", "apt_xl_b_f_b_r000", "apt_h_b_f_r000", "apt_h_m_f_b_r060",
        "apt_h_m_r030", "apt_s_m_f", "apt_s_m", "apt_r_m", "apt_heli_m", "apt_sea_c", "apt_mil_b",
        "apt_ov_b_f", "apt_ov_b", "apt_ov_m_f", "apt_ov_m", "apt_ov_mil", "apt_beacon_b",
        "apt_beacon_m", "apt_beacon_c",
        "nav_vor", "nav_vordme", "nav_vortac", "nav_tacan", "nav_dme", "nav_ndb", "nav_ndb_ifr",
        "nav_ndb_dme", "nav_ndb_dme_ifr", "nav_mag_rose", "fix_rp_compulsory", "fix_rp_open",
        "fix_wp_compulsory", "fix_wp_open", "fix_wp_flyover_compulsory", "fix_wp_flyover_open",
        "fix_vfr_wp", "fix_vfr_flag", "fix_cnf", "site_planetary",
    ];
    for base in specs {
        for suffix in ["", "_lh"] {
            let spec = format!("{base}{suffix}");
            let img = render_aero_sprite_rgba(&spec, 2.0)
                .ok_or_else(|| format!("missing sprite {spec}"))?;
            let (w, h) = (img.width, img.height);
            for (cx, cy) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                assert_eq!(pixel_at(&img, cx, cy)[3], 0, "corner ({cx},{cy}) must be transparent on {spec}");
            }
            let peak = img.rgba.iter().skip(3).step_by(4).copied().max().unwrap_or(0);
            assert!(peak >= 200, "low peak alpha for {spec}: {peak}");
        }
    }

    // Zero white halo on light-chart sprites (`_lh`): exterior pixels stay transparent (alpha == 0).
    let vor_lh = render_aero_sprite_rgba("nav_vor_lh", 2.0).ok_or("missing nav_vor_lh")?;
    assert_eq!(pixel_at(&vor_lh, vor_lh.width / 2, vor_lh.height / 2 - 20)[3], 0);
    let soft_lh = render_aero_sprite_rgba("apt_s_m_lh", 2.0).ok_or("missing apt_s_m_lh")?;
    assert_eq!(pixel_at(&soft_lh, soft_lh.width / 2, soft_lh.height / 2)[3], 0);
    assert_eq!(pixel_at(&soft_lh, soft_lh.width / 2 + 23, soft_lh.height / 2)[3], 0);
    let mag_rose = render_aero_sprite_rgba("nav_mag_rose", 2.0).ok_or("missing nav_mag_rose")?;
    assert!(pixel_at(&mag_rose, mag_rose.width / 2, mag_rose.height / 2 - 40)[3] >= 180);

    if let Ok(dump_dir) = std::env::var("SIM_SPRITE_DUMP_DIR") {
        let root = std::path::Path::new(&dump_dir);
        std::fs::create_dir_all(root).map_err(|e| format!("mkdir failed: {e}"))?;
        for base in specs {
            for suffix in ["", "_lh"] {
                let spec = format!("{base}{suffix}");
                if let Some(img) = render_aero_sprite_rgba(&spec, 3.0) {
                    let meta = format!("{} {}\n", img.width, img.height);
                    let mut blob = meta.into_bytes();
                    blob.extend_from_slice(&img.rgba);
                    std::fs::write(root.join(format!("{spec}.rgba3")), blob)
                        .map_err(|e| format!("write failed: {e}"))?;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn aero_sprites_render_hollow_airports_and_beacon_star() -> Result<(), String> {
    let hollow = render_aero_sprite_rgba("apt_s_m_f", 2.0).ok_or("missing apt_s_m_f")?;
    assert_eq!(pixel_at(&hollow, hollow.width / 2, hollow.height / 2)[3], 0);
    let ring_px = pixel_at(&hollow, hollow.width / 2 + 14, hollow.height / 2);
    assert!(ring_px[3] >= 200 && ring_px[0] > ring_px[1] && ring_px[2] > ring_px[1], "bad soft ring {ring_px:?}");

    // IAC 2 Appendix 5 hard-surface circle: crisp white oriented runway bars inside solid FAA ink circle.
    let hard_blue = render_aero_sprite_rgba("apt_h_b_f_r000", 2.0).ok_or("missing apt_h_b_f_r000")?;
    let rwy_fill = pixel_at(&hard_blue, hard_blue.width / 2, hard_blue.height / 2);
    assert!(
        rwy_fill[3] >= 240 && rwy_fill[0] >= 235 && rwy_fill[1] >= 235 && rwy_fill[2] >= 235,
        "hard circle runway bar must be crisp white: {rwy_fill:?}"
    );
    let disc_body = pixel_at(&hard_blue, hard_blue.width / 2 + 9, hard_blue.height / 2);
    assert!(disc_body[3] >= 220 && disc_body[2] > disc_body[0].saturating_add(80), "circle disc not FAA blue: {disc_body:?}");

    let ext_blue = render_aero_sprite_rgba("apt_xl_b_f_b_r030_x090", 2.0).ok_or("missing apt_xl_b_f_b_r030_x090")?;
    let ext_center = pixel_at(&ext_blue, ext_blue.width / 2, ext_blue.height / 2);
    assert!(
        ext_center[3] >= 240 && ext_center[0] >= 235 && ext_center[1] >= 235 && ext_center[2] >= 235,
        "extended hard runway center must be crisp white: {ext_center:?}"
    );

    for ov_spec in ["apt_ov_b", "apt_ov_m_f", "apt_ov_mil"] {
        let ov = render_aero_sprite_rgba(ov_spec, 2.0).ok_or_else(|| format!("missing {ov_spec}"))?;
        assert!(pixel_at(&ov, ov.width / 2, ov.height / 2)[3] < 15, "overview center must be hollow for {ov_spec}");
        assert!(pixel_at(&ov, ov.width / 2 + 11, ov.height / 2)[3] >= 180, "overview ring must be bold ink for {ov_spec}");
    }

    let bcn = render_aero_sprite_rgba("apt_beacon_b", 2.0).ok_or("missing apt_beacon_b")?;
    assert!(pixel_at(&bcn, bcn.width / 2, bcn.height / 2)[3] < 20, "standalone beacon center must be open");
    assert!(pixel_at(&bcn, bcn.width / 2, bcn.height / 2 - 12)[3] >= 180, "standalone beacon must span >= 13 pt diameter");

    for beacon_spec in ["apt_h_m_f_b_r060", "apt_xl_b_f_b_r030_x090"] {
        let img = render_aero_sprite_rgba(beacon_spec, 2.0).ok_or("missing beacon sprite")?;
        let cx = img.width / 2;
        let star_y = (img.height as f32 * 0.5 - 15.6 * 2.0).round() as u32;
        assert!(pixel_at(&img, cx, star_y)[3] < 40, "open-star center must be hollow for {beacon_spec}");
        assert!(pixel_at(&img, cx, star_y.saturating_sub(6))[3] >= 180, "open-star upper arm not opaque for {beacon_spec}");
        assert_eq!(pixel_at(&img, cx - 16, star_y)[3], 0, "left flank must be transparent for {beacon_spec}");
        assert_eq!(pixel_at(&img, cx + 16, star_y)[3], 0, "right flank must be transparent for {beacon_spec}");
    }
    Ok(())
}

#[test]
fn iac_waypoint_sprites_render_hollow_open_stars_and_flyover_rings() -> Result<(), String> {
    let wp_comp = render_aero_sprite_rgba("fix_wp_compulsory", 2.0).ok_or("missing fix_wp_compulsory")?;
    assert!(pixel_at(&wp_comp, wp_comp.width / 2, wp_comp.height / 2)[3] >= 240);
    assert!(pixel_at(&wp_comp, wp_comp.width / 2 + 11, wp_comp.height / 2)[3] >= 200);

    let wp_open = render_aero_sprite_rgba("fix_wp_open", 2.0).ok_or("missing fix_wp_open")?;
    assert_eq!(pixel_at(&wp_open, wp_open.width / 2, wp_open.height / 2)[3], 0);
    assert!(pixel_at(&wp_open, wp_open.width / 2 + 11, wp_open.height / 2)[3] >= 200);
    assert!(pixel_at(&wp_open, wp_open.width / 2, wp_open.height / 2 - 11)[3] >= 200);

    let wp_fo = render_aero_sprite_rgba("fix_wp_flyover_open", 2.0).ok_or("missing fix_wp_flyover_open")?;
    assert_eq!(pixel_at(&wp_fo, wp_fo.width / 2, wp_fo.height / 2)[3], 0);
    assert!(pixel_at(&wp_fo, wp_fo.width / 2 + 20, wp_fo.height / 2)[3] >= 180);
    Ok(())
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
    assert!(ipad_mini.adaptive_scale > 1.05, "mini={}", ipad_mini.adaptive_scale);

    let iphone = compute_map_symbology_scale(DisplayMetrics {
        viewport_width_pt: 852.0,
        viewport_height_pt: 393.0,
        pixels_per_inch: 460.0,
        backing_scale: 3.0,
        viewing_distance_mm: 0.0,
        user_scale: 1.0,
    });
    assert!((0.84..=0.95).contains(&iphone.adaptive_scale), "iphone={}", iphone.adaptive_scale);

    let desktop = compute_map_symbology_scale(DisplayMetrics {
        viewport_width_pt: 1728.0,
        viewport_height_pt: 1117.0,
        pixels_per_inch: 254.0,
        backing_scale: 2.0,
        viewing_distance_mm: 0.0,
        user_scale: 1.0,
    });
    assert!(desktop.adaptive_scale > 1.15, "desktop={}", desktop.adaptive_scale);

    // Monotonic visual hierarchy: Ownship > Traffic TA/RA > Traffic Airborne > Airport circle > NAVAID > Fix
    assert!(ipad_pro_11.ownship_icon_scale * 31.0 > ipad_pro_11.traffic_icon_z8 * 27.2);
    assert!(ipad_pro_11.traffic_icon_z8 * 27.2 > ipad_pro_11.traffic_icon_z8 * 17.6);
    assert!(ipad_pro_11.traffic_icon_z8 * 17.6 > ipad_pro_11.aero_icon_z7 * 16.8);
    assert!(ipad_pro_11.aero_icon_z7 * 16.8 > ipad_pro_11.aero_icon_z7 * 13.2);
}

#[test]
fn iac2_dynamic_crossover_switches_large_airports_to_true_runways_before_small_airports() -> Result<(), String> {
    let simwpt = synthetic_nj_corridor_simwpt2();
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())
        .map_err(|e| format!("session init failed: {e}"))?;
    let eff_from = 1_795_000_000.0;
    let cycle = NavdataCycleWindow {
        airac_code: "2612".to_owned(),
        effective_date: "2026-11-26".to_owned(),
        effective_from_utc_s: eff_from,
        effective_until_utc_s: eff_from + 28.0 * 86_400.0,
    };
    assert!(session.load_navdata_simwpt(&simwpt, cycle));
    let eval_utc = eff_from + 60.0;

    // z=7.0: enroute hollow overview circles (`use_true_runway:false`, no true runway lines).
    let z7 = session.aero_points_geojson((40.4, -75.0, 40.9, -74.0), 7.0, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(z7.contains("\"symbol_id\":\"apt_ov_b_f\""));
    assert!(!z7.contains("\"kind\":\"iac_runway_line\""));

    // z=9.0: KEWR (11,000 ft -> ~29 pt) crosses over to true-to-scale runways; N51 (3,735 ft -> ~9.8 pt) keeps circle icon.
    let z9 = session.aero_points_geojson((40.4, -75.0, 40.9, -74.0), 9.0, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(z9.contains("\"ident\":\"KEWR\""), "missing KEWR in z9");
    assert!(z9.contains("\"display_name\":\"NEWARK LIBERTY"), "missing uppercase display_name for KEWR");
    assert!(!z9.contains("NEWARK LIBERTY INTL ·"), "display_name should strip municipality suffix");
    assert!(z9.contains("\"kind\":\"iac_runway_line\",\"ident\":\"KEWR\""));
    assert!(z9.contains("\"width_scale\":"));
    assert!(z9.contains("\"kind\":\"iac_runway_end\",\"ident\":\"KEWR\""));
    assert!(z9.contains("\"ident\":\"N51\""), "missing N51 in z9");
    assert!(!z9.contains("\"kind\":\"iac_runway_line\",\"ident\":\"N51\""));

    // z=10.5: N51 also crosses over (~27.8 pt >= ~17.9 pt icon) to true-to-scale runways.
    let z105 = session.aero_points_geojson((40.4, -75.0, 40.9, -74.0), 10.5, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert!(z105.contains("\"kind\":\"iac_runway_line\",\"ident\":\"N51\""));
    assert!(z105.contains("\"kind\":\"iac_runway_end\",\"ident\":\"N51\""));

    // Stable numeric GeoJSON feature IDs remain identical across zooms & scales.
    let kewr_id_prefix = "\"type\":\"Feature\",\"id\":";
    assert!(z7.contains(kewr_id_prefix), "missing numeric feature id in z7");
    let extract_kewr_fragment = |geo: &str| -> Option<String> {
        let pos = geo.find("\"ident\":\"KEWR\",\"kind\":\"airport\"")?;
        let head = geo.get(..pos)?.rsplit("{\"type\":\"Feature\",\"id\":").next()?;
        Some(head.split(',').next()?.to_owned())
    };
    let id7 = extract_kewr_fragment(&z7);
    let id9 = extract_kewr_fragment(&z9);
    let id105 = extract_kewr_fragment(&z105);
    assert!(id7.is_some() && id7 == id9 && id9 == id105, "KEWR id changed across zooms: {id7:?} vs {id9:?} vs {id105:?}");

    // beacon_north_lat is zoom-invariant for true-runway airports.
    let z92 = session.aero_points_geojson((40.4, -75.0, 40.9, -74.0), 9.2, CATEGORY_BIT_ALL, 0, false, eval_utc);
    let z108 = session.aero_points_geojson((40.4, -75.0, 40.9, -74.0), 10.8, CATEGORY_BIT_ALL, 0, false, eval_utc);
    let extract_beacon_lat = |geo: &str| -> Option<String> {
        let idx = geo.find("\"beacon_north_lat\":")?;
        Some(geo.get(idx..)?.split(',').next()?.to_owned())
    };
    assert_eq!(extract_beacon_lat(&z92), extract_beacon_lat(&z108), "beacon_north_lat drifted with zoom");

    // Intra-band decluttered outputs remain identical across minor zoom changes (z10.6 vs z10.9).
    let z106 = session.aero_points_geojson((40.4, -75.0, 40.9, -74.0), 10.6, CATEGORY_BIT_ALL, 0, false, eval_utc);
    let z109 = session.aero_points_geojson((40.4, -75.0, 40.9, -74.0), 10.9, CATEGORY_BIT_ALL, 0, false, eval_utc);
    assert_eq!(z106, z109, "aero_points_geojson drifted within the same zoom band");
    Ok(())
}

fn build_synthetic_simwpt1(records: &[TestWpt<'_>]) -> Vec<u8> {
    let (mut table, mut pool) = (Vec::new(), Vec::new());
    for r in records {
        let mut id = [0_u8; 8];
        for (d, s) in id.iter_mut().zip(r.ident.as_bytes()) { *d = *s; }
        let nb = r.name.as_bytes();
        let nlen = u8::try_from(nb.len().min(250)).unwrap_or(0);
        let poff = u32::try_from(pool.len()).unwrap_or(0);
        if let Some(sl) = nb.get(..usize::from(nlen)) { pool.extend_from_slice(sl); }
        let mut st = [0_u8; 2];
        for (d, s) in st.iter_mut().zip(r.state.as_bytes()) { *d = *s; }
        table.extend_from_slice(&id);
        table.extend_from_slice(&[r.kind, nlen, st[0], st[1]]);
        table.extend_from_slice(&((r.lat * 1_000_000.0).round() as i32).to_le_bytes());
        table.extend_from_slice(&((r.lon * 1_000_000.0).round() as i32).to_le_bytes());
        table.extend_from_slice(&poff.to_le_bytes());
    }
    let mut out = Vec::with_capacity(16 + table.len() + pool.len());
    out.extend_from_slice(b"SIMWPT01");
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(records.len()).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&pool);
    out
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
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96()).map_err(|e| format!("{e}"))?;
    let (cycle, t) = test_cycle_2612();
    assert!(session.load_navdata_simwpt(&simwpt1, cycle));
    let before = session.aero_points_geojson((39.5, -75.5, 41.2, -73.5), 11.8, CATEGORY_BIT_ALL, 0, false, t);
    assert!(!before.contains("apt_h_m_f_b_r055"));
    assert_eq!(session.supplement_navdata_simwpt_v2(&synthetic_nj_corridor_simwpt2()), 4);
    let after = session.aero_points_geojson((39.5, -75.5, 41.2, -73.5), 11.8, CATEGORY_BIT_ALL, 0, false, t);
    assert!(after.contains("\"symbol_id\":\"apt_h_m_f_b_r055\"") && after.contains("\"symbol_id\":\"apt_h_m_f_r030\""));
    let with_ticks = render_aero_sprite_rgba("apt_ov_m_f", 2.0).ok_or("missing apt_ov_m_f")?;
    let no_ticks = render_aero_sprite_rgba("apt_ov_m", 2.0).ok_or("missing apt_ov_m")?;
    assert!(pixel_at(&with_ticks, with_ticks.width / 2 + 15, with_ticks.height / 2)[3] >= 200);
    assert_eq!(pixel_at(&no_ticks, with_ticks.width / 2 + 15, with_ticks.height / 2)[3], 0);
    Ok(())
}

#[test]
fn regional_zoom_admits_high_airport_density_independent_of_navaids() -> Result<(), String> {
    let mut recs = vec![
        wpt("A1T", 0, 40.68, -74.17, FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL, 0xFFFF, 80),
        wpt("A2T", 0, 40.86, -74.02, FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL, 0xFFFF, 50),
        wpt("A3T", 0, 40.50, -74.35, FLAG_APT_HARD_SURFACE, 0xFFFF, 46),
    ];
    for (idx, ident) in ["V01", "V02", "V03", "V04", "V05", "V06"].iter().enumerate() {
        let base = [(40.68, -74.17), (40.86, -74.02), (40.50, -74.35)][idx % 3];
        recs.push(wpt(ident, 2, base.0, base.1, 0, 180, 0));
    }
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96()).map_err(|e| format!("{e}"))?;
    let (cycle, t) = test_cycle_2612();
    assert!(session.load_navdata_simwpt(&build_synthetic_simwpt2(&recs), cycle));
    let out = session.aero_points_geojson((40.0, -75.0, 41.5, -73.0), 7.2, CATEGORY_BIT_ALL, 0, false, t);
    for apt in ["A1T", "A2T", "A3T"] {
        assert!(out.contains(&format!("\"ident\":\"{apt}\"")), "missing {apt}");
    }
    Ok(())
}
