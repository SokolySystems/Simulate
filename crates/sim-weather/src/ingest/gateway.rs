//! Unified versioned weather gateway bundle contract and offline synthetic
//! Mid-Atlantic multi-source dataset for deterministic testing and demo flights.

use serde::{Deserialize, Serialize};
use sim_atmosphere::{geometric_to_geopotential_m, isa_at_geopotential};
use sim_geo::UtcTime;

use crate::WeatherError;
use crate::ingest::awc::{
    AwcAirmet, AwcCloudLayer, AwcHazardType, AwcMetar, AwcPirep, AwcSigmet, AwcTaf, AwcTafForecast,
    AwcWindTemp, AwcWindTempLevel,
};
use crate::ingest::nexrad::{RadarMosaicGrid, StormCellReport};
use crate::ingest::notam::{
    NotamFeature, NotamFeatureCollection, NotamGeometry, NotamProperties, NotamRecord,
};
use crate::ingest::nwp::{
    DEFAULT_NWP_LAYERS, NwpColumn, NwpDomain, NwpGridCube, NwpLayerSample, NwpSurfaceCell,
};

/// Single gateway payload bundling AWC, FAA NOTAM, NEXRAD/MRMS, and 60-layer NWP feeds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherFeedBundle {
    /// Contract schema version (`1`).
    pub schema_version: u32,
    /// Upstream provider tag (e.g. `"gateway-awc-mrms-nems"`).
    pub source_id: String,
    /// Generation timestamp, Unix seconds.
    pub issued_utc_s: i64,
    /// Expiry timestamp, Unix seconds.
    pub valid_until_utc_s: i64,
    /// Nested 3D NWP atmospheric cubes (lowest resolution first, finest last).
    #[serde(default)]
    pub nwp_cubes: Vec<NwpGridCube>,
    /// Surface METAR reports.
    #[serde(default)]
    pub metars: Vec<AwcMetar>,
    /// Terminal Aerodrome Forecasts.
    #[serde(default)]
    pub tafs: Vec<AwcTaf>,
    /// Pilot reports.
    #[serde(default)]
    pub pireps: Vec<AwcPirep>,
    /// SIGMET polygons.
    #[serde(default)]
    pub sigmets: Vec<AwcSigmet>,
    /// G-AIRMET polygons.
    #[serde(default)]
    pub airmets: Vec<AwcAirmet>,
    /// Winds & temperatures aloft profiles.
    #[serde(default)]
    pub wind_temps: Vec<AwcWindTemp>,
    /// NEXRAD / MRMS reflectivity mosaics.
    #[serde(default)]
    pub radar_mosaics: Vec<RadarMosaicGrid>,
    /// Tracked convective storm cells.
    #[serde(default)]
    pub storm_cells: Vec<StormCellReport>,
    /// Normalized FAA / ICAO NOTAM records.
    #[serde(default)]
    pub notams: Vec<NotamRecord>,
}

impl WeatherFeedBundle {
    /// Decodes a [`WeatherFeedBundle`] from JSON and validates all gridded products.
    pub fn from_json(json: &str) -> Result<Self, WeatherError> {
        let bundle: Self =
            serde_json::from_str(json).map_err(|e| WeatherError::Json(e.to_string()))?;
        bundle.validate()?;
        Ok(bundle)
    }

    /// Validates every NWP cube and radar mosaic in the bundle.
    pub fn validate(&self) -> Result<(), WeatherError> {
        for cube in &self.nwp_cubes {
            cube.validate()?;
        }
        for grid in &self.radar_mosaics {
            grid.validate()?;
        }
        Ok(())
    }

    /// Ingests an FAA FNS GeoJSON [`NotamFeatureCollection`] into [`Self::notams`].
    pub fn append_notam_geojson(&mut self, fc: &NotamFeatureCollection) {
        for feat in &fc.features {
            self.notams.push(NotamRecord::from_feature(feat));
        }
    }
}

/// Builds a rich, realistic, offline Mid-Atlantic (`KDOV` / Delaware / `KEWR` / `KJFK`)
/// gateway bundle containing 60-layer NWP, METARs, TAFs, PIREPs, G-AIRMETs, Winds Aloft,
/// NEXRAD squall mosaic, and FAA NOTAMs.
#[must_use]
pub fn synthetic_mid_atlantic_gateway_bundle(base_utc: UtcTime) -> WeatherFeedBundle {
    let t0 = base_utc.unix_seconds().round() as i64;
    let notams_fc = sample_notam_collection(t0);
    let mut bundle = WeatherFeedBundle {
        schema_version: 1,
        source_id: "offline-synthetic-midatlantic-v1".to_owned(),
        issued_utc_s: t0,
        valid_until_utc_s: t0.saturating_add(21_600),
        nwp_cubes: vec![sample_nems_60_layer_cube(t0 as f64)],
        metars: sample_metars(t0),
        tafs: sample_tafs(t0),
        pireps: sample_pireps(t0),
        sigmets: sample_sigmets(t0),
        airmets: sample_airmets(t0),
        wind_temps: sample_winds_aloft(t0),
        radar_mosaics: vec![sample_radar_mosaic(t0 as f64)],
        storm_cells: vec![StormCellReport {
            cell_id: "D4".to_owned(),
            lat: 39.28,
            lon: -75.85,
            valid_utc_s: t0 as f64,
            motion_ned_m_s: [4.5, 11.5, 0.0],
            core_radius_m: 8_500.0,
            max_dbz: 53.0,
            vil_kg_m2: 38.0,
            top_m: 12_800.0,
            hail_probability: 0.45,
            mesocyclone: false,
        }],
        notams: Vec::new(),
    };
    bundle.append_notam_geojson(&notams_fc);
    bundle
}

fn sample_nems_60_layer_cube(t0: f64) -> NwpGridCube {
    let rows = 4_usize;
    let cols = 4_usize;
    let mut columns = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        for c in 0..cols {
            let lat_off = r as f64;
            let lon_off = c as f64;
            let levels = build_60_levels(lat_off, lon_off);
            let slp = 100_900.0 + (lat_off * 180.0) - (lon_off * 120.0);
            columns.push(NwpColumn {
                surface: NwpSurfaceCell {
                    sea_level_pressure_pa: slp as f32,
                    surface_temp_k: (286.5 - lat_off * 1.1) as f32,
                    precip_rate_mm_h: if r == 1 && c == 1 { 4.2 } else { 0.0 },
                    precip_kind_code: if r == 1 && c == 1 { 1 } else { 0 },
                    snow_depth_m: 0.0,
                    cape_j_kg: if r == 1 { 650.0 } else { 140.0 },
                    aerosol_optical_depth: 0.09,
                },
                levels,
            });
        }
    }
    NwpGridCube {
        model_id: "NEMS-60L-SYNTH".to_owned(),
        domain: NwpDomain {
            valid_utc_s: t0,
            min_lat_deg: 38.0,
            min_lon_deg: -77.5,
            dlat_deg: 1.0,
            dlon_deg: 1.2,
            rows,
            cols,
        },
        columns,
    }
}

fn build_60_levels(lat_off: f64, lon_off: f64) -> Vec<NwpLayerSample> {
    let mut levels = Vec::with_capacity(DEFAULT_NWP_LAYERS);
    for k in 0..DEFAULT_NWP_LAYERS {
        let frac = k as f64 / (DEFAULT_NWP_LAYERS - 1) as f64;
        // Quadratic stretch from 0 m to 60 km so boundary layer & troposphere have fine spacing.
        let alt_m = 60_000.0 * frac * frac;
        let isa = isa_at_geopotential(geometric_to_geopotential_m(alt_m.min(32_000.0)))
            .ok()
            .unwrap_or(sim_atmosphere::IsaState {
                temperature_k: 228.65,
                pressure_pa: 868.0,
                density_kg_m3: 0.0132,
                speed_of_sound_m_s: 303.0,
            });
        let p_pa = if alt_m <= 32_000.0 {
            isa.pressure_pa
        } else {
            868.0 * libm::exp(-(alt_m - 32_000.0) / 7_200.0)
        };
        let jet = libm::exp(-((alt_m - 10_500.0) / 2_800.0).powi(2));
        let u_east = 6.0 + 36.0 * jet + 1.5 * lat_off;
        let v_north = 2.0 + 6.0 * jet - 1.0 * lon_off;
        let in_cloud =
            (alt_m > 1_200.0 && alt_m < 2_600.0) || (alt_m > 8_800.0 && alt_m < 10_200.0);
        let lwc = if alt_m > 1_200.0 && alt_m < 2_600.0 {
            0.000_25
        } else {
            0.0
        };
        levels.push(NwpLayerSample {
            altitude_m: alt_m as f32,
            pressure_pa: p_pa as f32,
            temperature_k: (isa.temperature_k - 1.5 + 0.4 * lon_off) as f32,
            relative_humidity: if in_cloud { 0.94 } else { 0.55 },
            wind_ned_m_s: [v_north as f32, u_east as f32, 0.0],
            cloud_fraction: if in_cloud { 0.55 } else { 0.0 },
            liquid_water_kg_m3: lwc,
            ice_water_kg_m3: if alt_m > 8_800.0 && alt_m < 10_200.0 {
                0.000_08
            } else {
                0.0
            },
            turbulence_edr: if jet > 0.65 { 0.14 } else { 0.03 },
        });
    }
    levels
}

fn sample_metars(t0: i64) -> Vec<AwcMetar> {
    vec![
        AwcMetar {
            icao_id: "KDOV".to_owned(),
            lat: 39.1295,
            lon: -75.4660,
            elev: 8.5,
            obs_time: t0,
            temp: Some(13.0),
            dewp: Some(9.0),
            wdir: Some(250),
            wspd: Some(14),
            wgst: Some(22),
            visib: Some("8".to_owned()),
            altim: Some(1009.5),
            slp: Some(1009.4),
            wx_string: Some("-RA".to_owned()),
            clouds: vec![
                AwcCloudLayer {
                    cover: "SCT".to_owned(),
                    base: Some(2_400),
                    cloud_type: None,
                },
                AwcCloudLayer {
                    cover: "BKN".to_owned(),
                    base: Some(4_500),
                    cloud_type: None,
                },
            ],
            ceiling: Some(4_500),
            raw_ob: "KDOV 051055Z 25014G22KT 8SM -RA SCT024 BKN045 13/09 A2981".to_owned(),
        },
        AwcMetar {
            icao_id: "KEWR".to_owned(),
            lat: 40.6925,
            lon: -74.1687,
            elev: 5.5,
            obs_time: t0,
            temp: Some(11.0),
            dewp: Some(7.0),
            wdir: Some(260),
            wspd: Some(16),
            wgst: Some(25),
            visib: Some("10+".to_owned()),
            altim: Some(1008.2),
            slp: Some(1008.1),
            wx_string: None,
            clouds: vec![AwcCloudLayer {
                cover: "SCT".to_owned(),
                base: Some(3_800),
                cloud_type: None,
            }],
            ceiling: None,
            raw_ob: "KEWR 051051Z 26016G25KT 10SM SCT038 11/07 A2977".to_owned(),
        },
    ]
}

fn sample_tafs(t0: i64) -> Vec<AwcTaf> {
    vec![AwcTaf {
        icao_id: "KDOV".to_owned(),
        lat: 39.1295,
        lon: -75.4660,
        elev: 8.5,
        issue_time: t0,
        fcsts: vec![AwcTafForecast {
            time_from: t0,
            time_to: t0.saturating_add(14_400),
            fcst_change: Some("TEMPO".to_owned()),
            wdir: Some(270),
            wspd: Some(18),
            wgst: Some(28),
            visib: Some("4".to_owned()),
            wx_string: Some("TSRA".to_owned()),
            clouds: vec![AwcCloudLayer {
                cover: "BKN".to_owned(),
                base: Some(2_200),
                cloud_type: Some("CB".to_owned()),
            }],
        }],
        raw_taf: "TAF KDOV 051100Z 0512/0612 25014G22KT P6SM SCT024 BKN045".to_owned(),
    }]
}

fn sample_pireps(t0: i64) -> Vec<AwcPirep> {
    vec![AwcPirep {
        obs_time: t0.saturating_sub(600),
        lat: 39.35,
        lon: -75.40,
        flight_level: 65,
        ac_type: "C172".to_owned(),
        temp: Some(-3.0),
        turb_intensity: 2,
        icing_intensity: 1,
        raw_ob: "DOV UA /OV DOV010015/TM 1045/FL065/TP C172/TA M03/TB MOD/IC LGT RIME".to_owned(),
    }]
}

fn sample_sigmets(t0: i64) -> Vec<AwcSigmet> {
    vec![AwcSigmet {
        id: "SIGMET_E_1".to_owned(),
        hazard: AwcHazardType::Convection,
        valid_from: t0.saturating_sub(1_800),
        valid_to: t0.saturating_add(7_200),
        base_ft: 2_000,
        top_ft: 42_000,
        severity: "SEV".to_owned(),
        polygon: vec![
            (39.05, -76.05),
            (39.55, -76.05),
            (39.55, -75.55),
            (39.05, -75.55),
        ],
        movement_dir_kt: Some((250, 24)),
    }]
}

fn sample_airmets(t0: i64) -> Vec<AwcAirmet> {
    vec![AwcAirmet {
        tag: "GAIRMET_ZULU_E".to_owned(),
        hazard: AwcHazardType::Icing,
        valid_time: t0,
        duration_s: 10_800,
        base_ft: 4_500,
        top_ft: 14_000,
        freezing_level_ft: Some(4_500),
        polygon: vec![(38.5, -76.8), (41.2, -76.8), (41.2, -73.8), (38.5, -73.8)],
    }]
}

fn sample_winds_aloft(t0: i64) -> Vec<AwcWindTemp> {
    vec![AwcWindTemp {
        station_id: "DOV".to_owned(),
        lat: 39.13,
        lon: -75.47,
        valid_from: t0.saturating_sub(3_600),
        valid_to: t0.saturating_add(18_000),
        levels: vec![
            AwcWindTempLevel {
                altitude_ft: 3_000,
                wind_dir_deg: Some(255),
                wind_speed_kt: 22,
                temp_c: None,
            },
            AwcWindTempLevel {
                altitude_ft: 6_000,
                wind_dir_deg: Some(265),
                wind_speed_kt: 28,
                temp_c: Some(-1.0),
            },
            AwcWindTempLevel {
                altitude_ft: 9_000,
                wind_dir_deg: Some(270),
                wind_speed_kt: 35,
                temp_c: Some(-7.0),
            },
            AwcWindTempLevel {
                altitude_ft: 12_000,
                wind_dir_deg: Some(275),
                wind_speed_kt: 42,
                temp_c: Some(-14.0),
            },
            AwcWindTempLevel {
                altitude_ft: 18_000,
                wind_dir_deg: Some(275),
                wind_speed_kt: 58,
                temp_c: Some(-26.0),
            },
            AwcWindTempLevel {
                altitude_ft: 30_000,
                wind_dir_deg: Some(268),
                wind_speed_kt: 88,
                temp_c: Some(-47.0),
            },
        ],
    }]
}

fn sample_radar_mosaic(t0: f64) -> RadarMosaicGrid {
    let rows = 12_usize;
    let cols = 12_usize;
    let mut dbz = vec![-32.0_f32; rows * cols];
    let mut top = vec![0.0_f32; rows * cols];
    let mut vil = vec![0.0_f32; rows * cols];
    for r in 0..rows {
        for c in 0..cols {
            let dr = (r as f64) - 6.0;
            let dc = (c as f64) - 4.0;
            let dist = libm::hypot(dr, dc);
            if dist <= 3.5 {
                let idx = r * cols + c;
                if let Some(slot) = dbz.get_mut(idx) {
                    *slot = (52.0 - dist * 10.0) as f32;
                }
                if let Some(slot) = top.get_mut(idx) {
                    *slot = (12_500.0 - dist * 2_000.0) as f32;
                }
                if let Some(slot) = vil.get_mut(idx) {
                    *slot = (36.0 - dist * 8.0).max(0.0) as f32;
                }
            }
        }
    }
    RadarMosaicGrid {
        valid_utc_s: t0,
        origin_lat_deg: 38.7,
        origin_lon_deg: -76.3,
        dlat_deg: 0.1,
        dlon_deg: 0.1,
        rows,
        cols,
        storm_motion_ned_m_s: [4.5, 11.5, 0.0],
        reflectivity_dbz: dbz,
        echo_top_m: top,
        vil_kg_m2: vil,
    }
}

fn sample_notam_collection(t0: i64) -> NotamFeatureCollection {
    NotamFeatureCollection {
        collection_type: "FeatureCollection".to_owned(),
        features: vec![NotamFeature {
            feature_type: "Feature".to_owned(),
            geometry: Some(NotamGeometry::Point {
                coordinates: [-75.4660, 39.1295],
            }),
            properties: NotamProperties {
                notam_id: "!DOV 12/001".to_owned(),
                location: "KDOV".to_owned(),
                affected_fir: "KZDC".to_owned(),
                start_time: t0.saturating_sub(1_800),
                end_time: Some(t0.saturating_add(14_400)),
                classification: "FICON".to_owned(),
                floor_ft: Some(0),
                ceiling_ft: Some(500),
                text: "RWY 01/19 FICON 5/5/5 WET OBSERVED".to_owned(),
            },
        }],
    }
}
