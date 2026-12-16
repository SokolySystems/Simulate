//! Unit tests for `flightdeck_map::georef` (`/VP` affine solver & APD vector/threshold/graticule fits).

use flightdeck_map::georef::{
    ApdGraticuleSolveInput, ApdThresholdCandidateInput, ApdThresholdSolveInput,
    ApdTokenPointsInput, ApdVectorSolveInput, GeoPdfViewportInput, GeorefBox, GraticuleTickSample,
    PdfPoint, PdfRunwayPolyInput, SurveyedRunwaySegmentInput, solve_apd_from_graticule,
    solve_apd_from_thresholds, solve_apd_from_vector_runways, solve_geopdf_viewport,
    wgs84_meters_per_degree,
};

#[test]
fn geopdf_vp_solves_rotated_and_rejects_degenerate() {
    let reg = solve_geopdf_viewport(&GeoPdfViewportInput {
        bbox: [50.0, 100.0, 450.0, 700.0],
        lpts: vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
        gpts: vec![40.50, -74.80, 40.52, -74.60, 40.72, -74.58, 40.70, -74.78],
    });
    assert!(reg.is_some());
    if let Some(r) = reg {
        assert!((r.center_latitude_deg - 40.61).abs() < 1e-4);
        assert!((r.center_longitude_deg - (-74.69)).abs() < 1e-4);
        assert!((r.corners_lon_lat[1] - 40.70).abs() < 1e-4);
        assert!((r.viewport_box.width() - 400.0).abs() < 1e-6);
    }
    assert!(
        solve_geopdf_viewport(&GeoPdfViewportInput {
            bbox: [0.0, 0.0, 5.0, 500.0],
            lpts: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
            gpts: vec![40.0, -74.0, 40.1, -74.0, 40.0, -73.9],
        })
        .is_none()
    );
    assert!(
        solve_geopdf_viewport(&GeoPdfViewportInput {
            bbox: [0.0, 0.0, 200.0, 200.0],
            lpts: vec![0.0, 0.0, 1.0, 0.0],
            gpts: vec![40.0, -74.0, 40.1, -74.0],
        })
        .is_none()
    );
}

#[test]
fn apd_vector_runways_fit_rotated_diagram_and_labels() {
    let ref_lat = 40.6413;
    let ref_lon = -73.7781;
    let (m_lon, m_lat) = wgs84_meters_per_degree(ref_lat);
    let segs = vec![
        SurveyedRunwaySegmentInput {
            end_a: "04L".to_owned(),
            end_b: "22R".to_owned(),
            lon_a: ref_lon - 900.0 / m_lon,
            lat_a: ref_lat - 1200.0 / m_lat,
            lon_b: ref_lon + 900.0 / m_lon,
            lat_b: ref_lat + 1200.0 / m_lat,
        },
        SurveyedRunwaySegmentInput {
            end_a: "13R".to_owned(),
            end_b: "31L".to_owned(),
            lon_a: ref_lon - 1600.0 / m_lon,
            lat_a: ref_lat + 900.0 / m_lat,
            lon_b: ref_lon + 1600.0 / m_lon,
            lat_b: ref_lat - 900.0 / m_lat,
        },
    ];
    let to_pdf = |e: f64, n: f64| -> PdfPoint {
        let theta = 0.25_f64;
        let s = 10.0_f64;
        PdfPoint {
            x: 300.0 + (theta.cos() * e + theta.sin() * n) / s,
            y: 400.0 + (-theta.sin() * e + theta.cos() * n) / s,
        }
    };
    let p0 = to_pdf(-900.0, -1200.0);
    let p1 = to_pdf(900.0, 1200.0);
    let q0 = to_pdf(-1600.0, 900.0);
    let q1 = to_pdf(1600.0, -900.0);
    let len_p = (p1.x - p0.x).hypot(p1.y - p0.y);
    let len_q = (q1.x - q0.x).hypot(q1.y - q0.y);
    let solved = solve_apd_from_vector_runways(&ApdVectorSolveInput {
        pdf_runways: vec![
            PdfRunwayPolyInput {
                p0,
                p1,
                length_pt: len_p,
            },
            PdfRunwayPolyInput {
                p0: q0,
                p1: q1,
                length_pt: len_q,
            },
        ],
        runway_segments: segs,
        token_points: vec![ApdTokenPointsInput {
            designator: "04L".to_owned(),
            points: vec![to_pdf(-960.0, -1280.0)],
        }],
        ref_lat_deg: ref_lat,
        ref_lon_deg: ref_lon,
        media_box: GeorefBox {
            x_min: 0.0,
            y_min: 0.0,
            x_max: 600.0,
            y_max: 800.0,
        },
    });
    assert!(solved.is_some());
    if let Some(reg) = solved {
        assert!((reg.center_latitude_deg - ref_lat).abs() < 1e-3);
        assert!((reg.center_longitude_deg - ref_lon).abs() < 1e-3);
    }
}

#[test]
fn apd_thresholds_ransac_north_up_handles_ray_offsets_and_outliers() {
    let ref_lat = 40.78_f64;
    let ref_lon = -73.87_f64;
    let cos_lat = ref_lat.to_radians().cos().max(0.15);
    let m_lon = 111_320.0 * cos_lat;
    let m_lat = 111_132.0;
    let s = 10.0_f64;
    let end =
        |d: &str, te: f64, tn: f64, oe: f64, on: f64, shift: f64| -> ApdThresholdCandidateInput {
            let px = 300.0 + (te + oe * shift) / s;
            let py = 400.0 + (tn + on * shift) / s;
            ApdThresholdCandidateInput {
                designator: d.to_owned(),
                lon_deg: ref_lon + te / m_lon,
                lat_deg: ref_lat + tn / m_lat,
                label_lon_deg: ref_lon + (te + oe * 105.0) / m_lon,
                label_lat_deg: ref_lat + (tn + on * 105.0) / m_lat,
                outbound_east: oe,
                outbound_north: on,
                pdf_points: vec![PdfPoint { x: px, y: py }, PdfPoint { x: 40.0, y: 40.0 }],
            }
        };
    let solved = solve_apd_from_thresholds(&ApdThresholdSolveInput {
        candidates: vec![
            end("04", -600.0, -800.0, -0.6, -0.8, 320.0),
            end("22", 600.0, 800.0, 0.6, 0.8, 120.0),
            end("13", -900.0, 500.0, -0.87, 0.49, 140.0),
            end("31", 900.0, -500.0, 0.87, -0.49, 110.0),
        ],
        ref_lat_deg: ref_lat,
        ref_lon_deg: ref_lon,
        media_box: GeorefBox {
            x_min: 0.0,
            y_min: 0.0,
            x_max: 600.0,
            y_max: 800.0,
        },
    });
    assert!(solved.is_some());
    if let Some(reg) = solved {
        assert!((reg.center_latitude_deg - ref_lat).abs() < 1e-3);
        assert!((reg.center_longitude_deg - ref_lon).abs() < 1e-3);
    }
}

#[test]
fn apd_graticule_ticks_fit_linear_and_reject_anisotropic() {
    let valid = solve_apd_from_graticule(&ApdGraticuleSolveInput {
        lat_ticks: vec![
            GraticuleTickSample {
                pos: 100.0,
                deg: 40.68,
            },
            GraticuleTickSample {
                pos: 500.0,
                deg: 40.70,
            },
        ],
        lon_ticks: vec![
            GraticuleTickSample {
                pos: 100.0,
                deg: -74.19,
            },
            GraticuleTickSample {
                pos: 500.0,
                deg: -74.1636,
            },
        ],
        media_box: GeorefBox {
            x_min: 0.0,
            y_min: 0.0,
            x_max: 600.0,
            y_max: 800.0,
        },
    });
    assert!(valid.is_some());

    let skewed = solve_apd_from_graticule(&ApdGraticuleSolveInput {
        lat_ticks: vec![
            GraticuleTickSample {
                pos: 100.0,
                deg: 40.68,
            },
            GraticuleTickSample {
                pos: 500.0,
                deg: 40.70,
            },
        ],
        lon_ticks: vec![
            GraticuleTickSample {
                pos: 100.0,
                deg: -74.19,
            },
            GraticuleTickSample {
                pos: 500.0,
                deg: -74.10,
            },
        ],
        media_box: GeorefBox {
            x_min: 0.0,
            y_min: 0.0,
            x_max: 600.0,
            y_max: 800.0,
        },
    });
    assert!(skewed.is_none());
}
