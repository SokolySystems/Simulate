use super::query_fir_uir_adiz;

#[test]
fn artcc_structures_and_dc_sfra_resolve_with_valid_geojson() {
    let ny = query_fir_uir_adiz(40.525, -74.273, None);
    for tier in ["LOW", "HIGH"] {
        let hit = ny
            .iter()
            .find(|h| h.name == "NEW YORK ARTCC" && h.altitude_summary == tier)
            .unwrap();
        assert_eq!(hit.class_code, "ARTCC");
        assert_eq!(hit.local_type, format!("ARTCC_{tier}"));
        assert_eq!(hit.lower_datum, "unspecified");
        assert_eq!(hit.upper_datum, "unspecified");
        assert!(
            hit.cruise_table
                .as_ref()
                .is_some_and(|t| t.bands.len() >= 2)
        );
        let outline: serde_json::Value = serde_json::from_str(&hit.outline_geojson).unwrap();
        let props = &outline["features"][0]["properties"];
        assert_eq!(props["altitude_structure"], tier);
        assert!(props.get("lower_m").is_none() && props.get("upper_m").is_none());
    }
    assert!(!ny.iter().any(|h| h.class_code == "ADIZ"));

    let dc_inner = query_fir_uir_adiz(38.85, -77.04, None);
    assert!(
        dc_inner
            .iter()
            .any(|h| h.name == "WASHINGTON DC SFRA" && h.class_code == "SFRA")
    );
    assert!(
        dc_inner
            .iter()
            .any(|h| h.name == "WASHINGTON DC FRZ" && h.class_code == "FRZ")
    );
    assert!(
        dc_inner
            .iter()
            .any(|h| h.name == "WASHINGTON ARTCC" && h.altitude_summary == "LOW")
    );
    assert!(
        dc_inner
            .iter()
            .any(|h| h.name == "WASHINGTON ARTCC" && h.altitude_summary == "HIGH")
    );

    let dc_outer = query_fir_uir_adiz(39.15, -77.25, None);
    assert!(
        dc_outer
            .iter()
            .any(|h| h.name == "WASHINGTON DC SFRA" && h.class_code == "SFRA")
    );
    assert!(!dc_outer.iter().any(|h| h.class_code == "FRZ"));

    for h in ny.iter().chain(dc_inner.iter()).chain(dc_outer.iter()) {
        assert!(
            serde_json::from_str::<serde_json::Value>(&h.outline_geojson).is_ok(),
            "invalid ARTCC/FIR/SFRA GeoJSON for {}",
            h.name
        );
    }
}

#[test]
fn adiz_polygons_match_part99_coastal_and_island_annulus_bounds() {
    // Inland NJ and Sandy Hook must NOT trigger the offshore Contiguous U.S. ADIZ.
    assert!(
        !query_fir_uir_adiz(39.2, -74.8, None)
            .iter()
            .any(|h| h.class_code == "ADIZ")
    );
    assert!(
        !query_fir_uir_adiz(40.4, -73.9, None)
            .iter()
            .any(|h| h.class_code == "ADIZ")
    );

    // Atlantic offshore inside 14 CFR § 99.43 and Pacific offshore must resolve ADIZ as SFC - UNL.
    let offshore_atl = query_fir_uir_adiz(38.5, -73.5, None);
    assert!(offshore_atl.iter().any(|h| {
        h.name == "CONTIGUOUS U.S. ADIZ"
            && h.class_code == "ADIZ"
            && h.altitude_summary == "SFC - UNL"
    }));
    let offshore_pac = query_fir_uir_adiz(35.0, -123.0, None);
    assert!(
        offshore_pac
            .iter()
            .any(|h| h.name == "CONTIGUOUS U.S. ADIZ" && h.class_code == "ADIZ")
    );

    // Hawaii ADIZ is an annulus between inner (14 CFR § 99.49(b)) and outer (§ 99.49(a)) boundaries.
    assert!(
        !query_fir_uir_adiz(21.31, -157.86, None)
            .iter()
            .any(|h| h.class_code == "ADIZ")
    );
    let hi_annulus = query_fir_uir_adiz(24.5, -158.0, None);
    assert!(
        hi_annulus
            .iter()
            .any(|h| h.name == "HAWAII ADIZ" && h.class_code == "ADIZ")
    );

    // Alaska ADIZ (14 CFR § 99.45).
    let ak = query_fir_uir_adiz(62.0, -169.0, None);
    assert!(
        ak.iter()
            .any(|h| h.name == "ALASKA ADIZ" && h.class_code == "ADIZ")
    );

    for h in offshore_atl
        .iter()
        .chain(offshore_pac.iter())
        .chain(hi_annulus.iter())
        .chain(ak.iter())
    {
        assert!(
            serde_json::from_str::<serde_json::Value>(&h.outline_geojson).is_ok(),
            "invalid ADIZ GeoJSON for {}",
            h.name
        );
    }
}

#[test]
fn oceanic_boundary_categories_do_not_extrude_a_surface_or_an_open_wall() {
    let hits = super::search_fir_uir_adiz("KZWY", None, None, 8);
    let hit = hits.first().unwrap();
    assert_eq!(hit.altitude_summary, "UNLIMITED");
    assert_eq!(hit.class_code, "FIR");
    let outline: serde_json::Value = serde_json::from_str(&hit.outline_geojson).unwrap();
    let props = &outline["features"][0]["properties"];
    assert_eq!(props["altitude_structure"], "UNLIMITED");
    assert!(props.get("source_upper_datum").is_none());
    assert!(props.get("lower_m").is_none() && props.get("upper_m").is_none());
}
