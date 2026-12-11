use glam::DVec3;
use sim_geo::{Geodetic, LocalFrame, egm96_undulation_m, geodetic_to_ecef};

use super::builtin_airport_database;
use crate::{
    AerodromeId, AerodromeRecord, AirportSceneryExt, AuthoritativeWorldSurface,
    CatalogVerticalDatum, OsmAerodromeDiagram, RunwayEndSceneryExt, SurfaceSampleSource,
    WorldSurfaceQuery,
};

#[test]
fn osm_and_flightbag_graphs_hold_true_ellipsoidal_heights() {
    let db = builtin_airport_database();
    let (_, kewr) = db.by_code("KEWR").unwrap();
    let graph = kewr.to_flightbag_graph(CatalogVerticalDatum::OrthometricMslEgm96);
    assert_eq!(graph.facility.as_str(), "KEWR");
    assert_eq!(graph.runway_ends.len(), 6);
    assert!(!graph.taxi_edges.is_empty(), "OSM taxiways conflated");
    for end in &graph.runway_ends {
        let record = kewr
            .runways
            .iter()
            .flat_map(|r| &r.ends)
            .find(|e| e.designator.as_str() == end.designator.as_str())
            .unwrap();
        let n = egm96_undulation_m(
            end.threshold.latitude_deg.to_radians(),
            end.threshold.longitude_deg.to_radians(),
        );
        assert!(
            (end.threshold.ellipsoidal_height_m - (f64::from(record.elevation_msl_m) + n)).abs()
                < 1e-6
        );
    }
    let (_, kdov) = db.by_code("KDOV").unwrap();
    let osm_tower = kdov.tower_viewpoint(CatalogVerticalDatum::EllipsoidWgs84);
    let diagram = OsmAerodromeDiagram::builtin(AerodromeId::DoverKdov).unwrap();
    assert_eq!(osm_tower, diagram.tower_viewpoint);
}

#[test]
fn surface_geojson_draws_any_airport_including_nzsp() {
    let db = builtin_airport_database();
    let (_, egll) = db.by_code("EGLL").unwrap();
    let value: serde_json::Value = serde_json::from_str(&egll.to_surface_geojson()).unwrap();
    let features = value["features"].as_array().unwrap();
    let count = |kind: &str| {
        features
            .iter()
            .filter(|f| f["properties"]["kind"] == kind)
            .count()
    };
    assert_eq!(count("runway_pavement"), 2);
    assert_eq!(count("runway_centerline"), 2);
    assert_eq!(count("threshold_bar"), 4);

    let (_, n47) = db.by_code("47N").unwrap();
    let osm: serde_json::Value = serde_json::from_str(&n47.to_surface_geojson()).unwrap();
    assert!(osm["features"].as_array().unwrap().len() > 50);

    let (_, nzsp) = db.by_code("NZSP").unwrap();
    let nzsp_val: serde_json::Value = serde_json::from_str(&nzsp.to_surface_geojson()).unwrap();
    let pavement = nzsp_val["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| {
            matches!(
                f["properties"]["kind"].as_str(),
                Some("runway_pavement" | "runway_turf")
            )
        })
        .unwrap();
    let ring = pavement["geometry"]["coordinates"][0].as_array().unwrap();
    let ecef = |idx: usize| -> DVec3 {
        let lon = ring[idx][0].as_f64().unwrap();
        let lat = ring[idx][1].as_f64().unwrap();
        geodetic_to_ecef(&Geodetic::from_degrees(lat, lon, 0.0))
    };
    let (p0, p1, p2) = (ecef(0), ecef(1), ecef(2));
    assert!(((p1 - p0).length() - 46.0).abs() < 0.05);
    assert!(((p2 - p1).length() - 3_658.0).abs() < 0.1);
    let cos_corner = (p1 - p0).normalize().dot((p2 - p1).normalize()).abs();
    assert!(cos_corner < 1e-4, "skewed corner cos={cos_corner}");

    let graph = nzsp.to_flightbag_graph(CatalogVerticalDatum::OrthometricMslEgm96);
    let summary = AerodromeRecord::from_surface_graph(graph, "South Pole", "AQ", 2_835.0).summary();
    let sf = &summary.runways[0].short_final;
    let thr = &summary.runways[0].threshold;
    let to_thr = geodetic_to_ecef(&thr.position) - geodetic_to_ecef(&sf.position);
    let sf_ned = LocalFrame::at(&sf.position).ecef_to_ned_vector(to_thr);
    let expected_hdg = sf_ned.y.atan2(sf_ned.x).rem_euclid(std::f64::consts::TAU);
    assert!((sf.heading_rad - expected_hdg).abs().to_degrees() < 0.05);
}

#[test]
fn a_picked_airport_becomes_live_ground() {
    let (_, egll) = builtin_airport_database().by_code("EGLL").unwrap();
    let mut surface = AuthoritativeWorldSurface::earth_live_dem();
    surface.set_extra_runways(egll.runway_strips(CatalogVerticalDatum::OrthometricMslEgm96));
    assert_eq!(surface.extra_runway_len(), 4);
    let runway = egll.primary_runway().unwrap();
    let threshold = runway.ends[0].threshold_geodetic(CatalogVerticalDatum::OrthometricMslEgm96);
    let sample = surface.sample_surface(&threshold).unwrap().unwrap();
    assert_eq!(sample.source, SurfaceSampleSource::RunwaySurface);
    assert!((sample.orthometric_msl_m.0 - f64::from(runway.ends[0].elevation_msl_m)).abs() < 1e-3);
    assert!((sample.ellipsoidal_height_m.0 - threshold.height_m).abs() < 1e-3);
}
