use glam::DVec3;
use sim_atmosphere::{
    AtmosphereContent, AtmosphereField, CloudField, FullColumnAtmosphere, IcingRegime,
    PrecipitationKind, RunwaySurfaceCondition,
};
use sim_geo::{Geodetic, UtcTime};

use crate::{
    AwcCloudLayer, AwcTaf, AwcTafForecast, ConvectiveCell, CustomWeatherParams,
    DeadReckoningWaypoint, DustStorm, Microburst, NotamFeature, NotamFeatureCollection,
    NotamGeometry, NotamProperties, StormCellReport, StormLifecycle, ThermalConfig,
    TropicalCyclone, WeatherFeedBundle, WeatherPhenomenon, WeatherPreset, WeatherWorld,
    classify_icing, dewpoint_from_t_rh, parse_fd_wind_group, parse_raw_metar,
    parse_runway_condition_from_notam, plan_dead_reckoning_route, radar_dbz_from_precip,
    relative_humidity_from_t_td, sample_orographic_wave, sample_thermal_draft,
    saturation_vapor_pressure_water_pa, solve_wind_triangle, synthesize_atis, synthesize_metar,
    synthetic_mid_atlantic_gateway_bundle, visibility_from_hydrometeors_m,
};

fn dov() -> Geodetic {
    Geodetic::from_degrees(39.1295, -75.4660, 8.5)
}

#[test]
fn moist_thermo_visibility_dbz_and_icing_consistent() {
    let es = saturation_vapor_pressure_water_pa(293.15);
    assert!((es - 2_338.0).abs() < 25.0, "es={es}");
    let td = dewpoint_from_t_rh(293.15, 0.5);
    let rh = relative_humidity_from_t_td(293.15, td);
    assert!((rh - 0.5).abs() < 0.01, "rh={rh}");
    let fog_vis = visibility_from_hydrometeors_m(0.000_4, PrecipitationKind::None, 0.0, 0.0);
    let clear_vis = visibility_from_hydrometeors_m(0.0, PrecipitationKind::None, 0.0, 0.0);
    assert!(fog_vis < 1_000.0 && clear_vis > 90_000.0);
    let dbz = radar_dbz_from_precip(PrecipitationKind::Rain, 25.0, 0.001, 0.0);
    assert!(dbz > 40.0 && dbz < 55.0, "dbz={dbz}");
    let (sev_glaze, reg_glaze) = classify_icing(271.15, 0.000_8, 22.0, PrecipitationKind::None);
    assert!(sev_glaze > 0.5 && reg_glaze == IcingRegime::Glaze);
    let (sev_sld, reg_sld) = classify_icing(270.15, 0.000_3, 60.0, PrecipitationKind::FreezingRain);
    assert!(sev_sld > 0.6 && reg_sld == IcingRegime::SupercooledLargeDroplet);
}

#[test]
fn raw_metar_and_fd_winds_aloft_parse_correctly() {
    let m =
        parse_raw_metar("SPECI KDOV 051055Z 25018G28KT 1.5SM +TSRA BKN018CB OVC035 M01/M03 A2978")
            .unwrap();
    assert_eq!(m.icao_id, "KDOV");
    assert_eq!(m.wdir, Some(250));
    assert_eq!(m.wspd, Some(18));
    assert_eq!(m.wgst, Some(28));
    assert_eq!(m.wx_string.as_deref(), Some("+TSRA"));
    assert_eq!(m.ceiling, Some(1_800));
    assert_eq!(
        m.clouds.first().and_then(|c| c.cloud_type.as_deref()),
        Some("CB")
    );
    assert!((m.temp.unwrap() + 1.0).abs() < 1e-9);
    assert!((m.dewp.unwrap() + 3.0).abs() < 1e-9);
    assert!((m.altim.unwrap() - 1008.466).abs() < 0.2);

    let calm = parse_fd_wind_group("9900", 3_000).unwrap();
    assert_eq!(calm.wind_dir_deg, None);
    assert_eq!(calm.wind_speed_kt, 0);
    let jet = parse_fd_wind_group("772452", 34_000).unwrap();
    assert_eq!(jet.wind_dir_deg, Some(270));
    assert_eq!(jet.wind_speed_kt, 124);
    assert_eq!(jet.temp_c, Some(-52.0));
}

#[test]
fn notam_geojson_and_ficon_runway_conditions_parse() {
    let fc = NotamFeatureCollection {
        collection_type: "FeatureCollection".into(),
        features: vec![NotamFeature {
            feature_type: "Feature".into(),
            geometry: Some(NotamGeometry::Point {
                coordinates: [-75.466, 39.1295],
            }),
            properties: NotamProperties {
                notam_id: "!DOV 12/009".into(),
                location: "KDOV".into(),
                affected_fir: "KZDC".into(),
                start_time: 100,
                end_time: Some(500),
                classification: "FICON".into(),
                floor_ft: Some(0),
                ceiling_ft: Some(500),
                text: "RWY 01/19 FICON 1/1/1 ICE".into(),
            },
        }],
    };
    let mut bundle = synthetic_mid_atlantic_gateway_bundle(UtcTime::from_unix_seconds(200.0));
    bundle.notams.clear();
    bundle.append_notam_geojson(&fc);
    assert_eq!(bundle.notams.len(), 1);
    assert_eq!(
        parse_runway_condition_from_notam(&bundle.notams[0].text),
        Some(RunwaySurfaceCondition::Ice)
    );
}

#[test]
fn clear_isa_matches_full_column_and_synthetic_feed_assimilates() {
    let pos = dov();
    let utc = UtcTime::from_unix_seconds(1_765_000_000.0);
    let clear = WeatherWorld::from_preset(WeatherPreset::ClearIsa, &pos, utc);
    let s_clear = clear.sample_air(&pos, utc).unwrap();
    let s_ref = FullColumnAtmosphere::new().sample(&pos, utc).unwrap();
    assert!((s_clear.pressure_pa - s_ref.pressure_pa).abs() < 1e-6);
    assert!(clear.sample_layers(&pos, utc).is_empty());

    let live = WeatherWorld::from_preset(WeatherPreset::LiveSyntheticFeed, &pos, utc);
    let json = serde_json::to_string(live.feed.as_ref().unwrap()).unwrap();
    let roundtrip = WeatherFeedBundle::from_json(&json).unwrap();
    assert_eq!(roundtrip.nwp_cubes[0].columns[0].levels.len(), 60);

    let s_live = live.sample_air(&pos, utc).unwrap();
    assert!((s_live.weather.sea_level_pressure_pa - 100_950.0).abs() < 80.0);
    assert!(s_live.weather.runway_condition == RunwaySurfaceCondition::Wet);
    assert!(live.sample_layers(&pos, utc).len() >= 2);
    // Above 50 km, weather cleanly splices back to upper-atmosphere column.
    let high = Geodetic {
        height_m: 60_000.0,
        ..pos
    };
    let s_high = live.sample_air(&high, utc).unwrap();
    let s_ref_high = FullColumnAtmosphere::new().sample(&high, utc).unwrap();
    assert!((s_high.pressure_pa - s_ref_high.pressure_pa).abs() < 1.0);
}

#[test]
fn convective_cell_and_microburst_produce_realistic_winds_and_shear() {
    let t0 = 1_765_000_000.0;
    let utc = UtcTime::from_unix_seconds(t0 + 60.0);
    let mut world = WeatherWorld::clear_earth();
    world.is_clear_isa = false;
    world.push_phenomenon(WeatherPhenomenon::ConvectiveCell(ConvectiveCell {
        center_lat_deg: 39.1295,
        center_lon_deg: -75.4660,
        reference_utc_s: t0,
        velocity_ned_m_s: [0.0, 0.0, 0.0],
        core_radius_m: 5_000.0,
        base_m: 600.0,
        top_m: 12_000.0,
        peak_updraft_m_s: 15.0,
        peak_downdraft_m_s: 12.0,
        peak_lwc_kg_m3: 0.0018,
        peak_precip_mm_h: 50.0,
        hail_intensity: 0.6,
        lightning_flash_rate_per_min: 20.0,
        lifecycle: StormLifecycle::Mature,
    }));
    let at_core = world
        .sample_air(&Geodetic::from_degrees(39.1295, -75.4660, 3_000.0), utc)
        .unwrap();
    assert!(
        at_core.wind_ned_m_s.z < -8.0,
        "expected updraft, got {:?}",
        at_core.wind_ned_m_s
    );
    assert!(at_core.weather.radar_reflectivity_dbz > 45.0);

    // Microburst: headwind on approach side (-N), downdraft at center, tailwind on departure (+N).
    let mut mb_world = WeatherWorld::clear_earth();
    mb_world.is_clear_isa = false;
    mb_world.push_phenomenon(WeatherPhenomenon::Microburst(Microburst {
        center_lat_lon: [39.1295, -75.4660],
        reference_utc_s: t0,
        duration_s: 300.0,
        radius_m: 1_500.0,
        top_m: 1_200.0,
        peak_outflow_m_s: 20.0,
        peak_downdraft_m_s: 12.0,
        rain_rate_mm_h: 30.0,
    }));
    let north_side = mb_world
        .sample_air(
            &Geodetic::from_degrees(39.1295 + 1_200.0 / 111_320.0, -75.4660, 60.0),
            utc,
        )
        .unwrap();
    let south_side = mb_world
        .sample_air(
            &Geodetic::from_degrees(39.1295 - 1_200.0 / 111_320.0, -75.4660, 60.0),
            utc,
        )
        .unwrap();
    assert!(north_side.wind_ned_m_s.x > 4.0 && south_side.wind_ned_m_s.x < -4.0);
}

#[test]
fn hurricane_eye_and_eyewall_pressure_and_winds_match_profile() {
    let t0 = 1_765_000_000.0;
    let anchor = dov();
    let cane = WeatherWorld::from_preset(
        WeatherPreset::HurricaneEyewall,
        &anchor,
        UtcTime::from_unix_seconds(t0),
    );
    let eye = cane
        .sample_air(
            &Geodetic::from_degrees(39.1295 + 0.12, -75.4660 + 0.18, 200.0),
            UtcTime::from_unix_seconds(t0),
        )
        .unwrap();
    let eyewall = cane
        .sample_air(
            &Geodetic::from_degrees(
                39.1295 + 0.12 + 24_000.0 / 111_320.0,
                -75.4660 + 0.18,
                200.0,
            ),
            UtcTime::from_unix_seconds(t0),
        )
        .unwrap();
    assert!(eye.weather.sea_level_pressure_pa < 96_000.0);
    assert!(eyewall.wind_ned_m_s.length() > eye.wind_ned_m_s.length() + 25.0);
    let _ = TropicalCyclone {
        eye_lat_lon: [0.0, 0.0],
        reference_utc_s: 0.0,
        motion_ned_m_s: [0.0; 3],
        radius_max_wind_m: 1.0,
        outer_radius_m: 2.0,
        pressure_drop_pa: 0.0,
        peak_wind_m_s: 0.0,
        holland_b: 1.5,
        northern_hemisphere: true,
    };
}

#[test]
fn thermals_orographic_waves_and_planetary_worlds_work() {
    let pos = Geodetic::from_degrees(39.2, -75.5, 800.0);
    let utc = UtcTime::from_unix_seconds(1_765_000_000.0);
    let mut found_lift = false;
    for i in 0..25 {
        let p = Geodetic::from_degrees(39.1 + i as f64 * 0.015, -75.5 + i as f64 * 0.01, 800.0);
        let (w_ned, _) = sample_thermal_draft(&ThermalConfig::SOARING, &p, utc, None);
        if w_ned < -0.5 {
            found_lift = true;
            break;
        }
    }
    assert!(found_lift, "expected thermal updraft in soaring grid");
    let (ridge_w, _) =
        sample_orographic_wave(DVec3::new(0.0, 15.0, 0.0), [0.0, -0.2], 200.0, 0.012);
    assert!(ridge_w < -1.0, "expected upslope ridge lift, got {ridge_w}");

    let mut mars = WeatherWorld::mars_baseline();
    mars.push_phenomenon(WeatherPhenomenon::DustStorm(DustStorm {
        center_lat_lon: [0.0, 0.0],
        reference_utc_s: 0.0,
        velocity_ned_m_s: [0.0, 12.0, 0.0],
        radius_m: 50_000.0,
        top_m: 25_000.0,
        peak_optical_depth: 3.5,
        gust_m_s: 15.0,
    }));
    let mars_sample = mars
        .sample_air(
            &Geodetic::from_degrees(0.0, 0.0, 500.0),
            UtcTime::from_unix_seconds(0.0),
        )
        .unwrap();
    assert!(mars_sample.pressure_pa < 1_000.0 && mars_sample.weather.aerosol_optical_depth > 3.0);

    let titan = WeatherWorld::titan_baseline();
    let titan_sample = titan.sample_air(&pos, utc).unwrap();
    assert!(titan_sample.pressure_pa > 120_000.0 && titan_sample.temperature_k < 105.0);
}

#[test]
fn dead_reckoning_navlog_synthetic_metar_and_content_hash_work() {
    // Eastbound flight (TC=090) at 100 kt TAS with 20 kt wind blowing south (from north):
    // must crab left (negative WCA -> heading ~078.5 deg).
    let sol = solve_wind_triangle(90.0, 100.0, DVec3::new(-20.0 / 1.943_844_49, 0.0, 0.0));
    assert!(sol.wind_correction_deg < -10.0 && sol.groundspeed_kt < 100.0);

    let utc = UtcTime::from_unix_seconds(1_765_000_000.0);
    let custom = WeatherWorld::from_custom(
        &CustomWeatherParams {
            qnh_hpa: 992.0,
            surface_temp_c: -5.0,
            wind_dir_deg: 310.0,
            wind_speed_kt: 20.0,
            precip_kind: PrecipitationKind::Snow,
            precip_rate_mm_h: 2.0,
            ..CustomWeatherParams::default()
        },
        &dov(),
        utc,
    );
    let route = vec![
        DeadReckoningWaypoint {
            name: "KDOV".into(),
            position: Geodetic::from_degrees(39.13, -75.47, 1_524.0),
        },
        DeadReckoningWaypoint {
            name: "KEWR".into(),
            position: Geodetic::from_degrees(40.69, -74.17, 1_524.0),
        },
    ];
    let legs = plan_dead_reckoning_route(&custom, &route, 110.0, utc).unwrap();
    assert_eq!(legs.len(), 1);
    assert!(
        legs[0].altimetry_error_ft < -300.0,
        "High-to-Low/Hot-to-Cold: true alt < indicated"
    );

    let metar = synthesize_metar(&custom, "KDOV", &dov(), utc).unwrap();
    assert!(metar.contains("KDOV") && metar.contains("Q0992") && metar.contains("SN"));
    let atis = synthesize_atis(&custom, "KDOV", 'B', &dov(), utc).unwrap();
    assert!(atis.contains("INFO B") && atis.contains("RWYCC"));

    let mut bytes_a = Vec::new();
    custom.visit_content(&mut |b| bytes_a.extend_from_slice(b));
    let mut bytes_b = Vec::new();
    WeatherWorld::clear_earth().visit_content(&mut |b| bytes_b.extend_from_slice(b));
    assert_ne!(bytes_a, bytes_b);
}

#[test]
fn taf_fallback_and_advected_storm_cell_assimilate_without_slp_double_count() {
    let t0 = 1_765_000_000.0;
    let pos = dov();
    let mut bundle = synthetic_mid_atlantic_gateway_bundle(UtcTime::from_unix_seconds(t0));
    bundle.metars.clear();
    bundle.radar_mosaics.clear();
    bundle.tafs = vec![AwcTaf {
        icao_id: "KDOV".into(),
        lat: 39.1295,
        lon: -75.4660,
        elev: 8.5,
        issue_time: t0 as i64 - 300,
        fcsts: vec![AwcTafForecast {
            time_from: t0 as i64,
            time_to: t0 as i64 + 7_200,
            fcst_change: Some("FM".into()),
            wdir: Some(180),
            wspd: Some(22),
            wgst: Some(34),
            visib: Some("2.0".into()),
            wx_string: Some("+RA".into()),
            clouds: vec![AwcCloudLayer {
                cover: "BKN".into(),
                base: Some(1_200),
                cloud_type: Some("CB".into()),
            }],
        }],
        raw_taf: String::new(),
    }];
    bundle.storm_cells = vec![StormCellReport {
        cell_id: "T1".into(),
        lat: 39.1295,
        lon: -75.4660,
        valid_utc_s: t0,
        motion_ned_m_s: [0.0, 20.0, 0.0],
        core_radius_m: 4_000.0,
        max_dbz: 55.0,
        vil_kg_m2: 40.0,
        top_m: 11_000.0,
        hail_probability: 0.7,
        mesocyclone: true,
    }];
    let mut world = WeatherWorld::clear_earth();
    world.set_feed_bundle(Some(bundle));
    let s0 = world
        .sample_air(&pos, UtcTime::from_unix_seconds(t0))
        .unwrap();
    assert!(s0.weather.radar_reflectivity_dbz > 50.0);
    assert!(s0.weather.turbulence_edr > 0.5);
    assert!(s0.weather.precip_kind == PrecipitationKind::Hail);
    assert!(s0.weather.visibility_m <= 3_300.0);
    assert!(
        !world
            .sample_layers(&pos, UtcTime::from_unix_seconds(t0))
            .is_empty()
    );

    // After 10 minutes at 20 m/s east, cell moves ~12 km away so core dBZ drops at anchor.
    let s1 = world
        .sample_air(&pos, UtcTime::from_unix_seconds(t0 + 600.0))
        .unwrap();
    assert!(s1.weather.radar_reflectivity_dbz < s0.weather.radar_reflectivity_dbz);

    // Check QNH / surface pressure consistency: station pressure closely matches hypsometric QNH.
    let live = WeatherWorld::from_preset(
        WeatherPreset::LiveSyntheticFeed,
        &pos,
        UtcTime::from_unix_seconds(t0),
    );
    let s_live = live
        .sample_air(&pos, UtcTime::from_unix_seconds(t0))
        .unwrap();
    assert!(
        (s_live.pressure_pa - s_live.weather.sea_level_pressure_pa).abs() < 400.0,
        "station p={} vs slp={}",
        s_live.pressure_pa,
        s_live.weather.sea_level_pressure_pa
    );
}
