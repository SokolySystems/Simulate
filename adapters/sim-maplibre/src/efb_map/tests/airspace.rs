use flightdeck_map::{
    airspace::style::{AirspaceStyle, airspace_geojson_layers, inspected_airspace_layers},
    navdata::{AirspaceSymbologyStyle, MapStylePresetId},
};
use maplibre::style::{
    Style,
    expression::{self, EvaluationContext},
    filter::{FeatureContext, Filter, GeometryType, properties_from_json},
};
use serde_json::{Value, json};

fn tiled(cap_enabled: bool) -> Vec<Value> {
    AirspaceStyle {
        chart: AirspaceSymbologyStyle::for_preset(MapStylePresetId::Vfr),
        paper: false,
        class_g: false,
        transition: true,
        restricted: true,
        military: true,
        cap_enabled,
    }
    .layers("airspace")
}

fn selected<'a>(layers: &'a [Value], properties: &Value, kind: &str) -> Vec<&'a Value> {
    let properties = properties_from_json(Some(properties));
    let feature = FeatureContext {
        properties: &properties,
        zoom: 10.0,
        geometry_type: GeometryType::Polygon,
        id: None,
    };
    layers
        .iter()
        .filter(|layer| {
            layer["type"] == kind && Filter::parse(&layer["filter"]).unwrap().evaluate(&feature)
        })
        .collect()
}

fn property(expr: &Value, properties: &Value) -> Value {
    let tags = properties_from_json(Some(properties));
    let context = EvaluationContext::for_feature(10.0, &tags);
    expression::parse(expr)
        .unwrap()
        .evaluate(&context)
        .unwrap()
        .to_json()
}

#[test]
fn placement_evaluates_the_same_slab_on_all_hosts() {
    for layers in [
        tiled(false),
        inspected_airspace_layers("pick"),
        airspace_geojson_layers("inline"),
    ] {
        for (reference, expected) in [("fl", 18_288.), ("msl", 18_288.), ("unl", 100_000.)] {
            let p = json!({"class":"R","part":"full","lower_m":0,"lower_datum":"agl","upper_ft":60000,
                "upper_datum":"msl","source_upper_datum":reference,"display_upper_m":5486.4,
                "display_upper_datum":"msl","boundary_role":"ceiling"});
            let faces = selected(&layers, &p, "fill-extrusion");
            assert_eq!(faces.len(), 1, "{reference}");
            let paint = &faces[0]["paint"];
            assert_eq!(
                property(&paint["fill-extrusion-height"], &p).as_f64(),
                Some(expected)
            );
            assert_eq!(
                property(&paint["fill-extrusion-part"], &p),
                if reference == "unl" { "walls" } else { "full" }
            );
            let rims = selected(&layers, &p, "line");
            let ceiling = rims
                .iter()
                .find(|layer| layer["id"].as_str().unwrap().contains("ceiling"));
            assert_eq!(ceiling.is_some(), reference != "unl");
            if let Some(rim) = ceiling {
                assert_eq!(
                    property(&rim["paint"]["line-elevation"], &p).as_f64(),
                    Some(expected)
                );
            }
        }
        let p = json!({"class":"E","part":"full","lower_m":213.36,"source_lower_datum":"agl","upper_m":5486.4,
            "source_upper_datum":"msl","display_upper_m":365.76,"display_upper_datum":"agl"});
        let face = &selected(&layers, &p, "fill-extrusion")[0]["paint"];
        assert_eq!(property(&face["fill-extrusion-height"], &p), json!(365.76));
        assert_eq!(property(&face["fill-extrusion-height-datum"], &p), "agl");
    }
}

#[test]
fn chart_labels_preserve_original_references_and_floor_exclusivity() {
    let layers = tiled(false);
    let _:Style=serde_json::from_value(json!({"version":8,"sources":{"airspace":{"type":"vector","tiles":["file:///test/{z}/{x}/{y}"]}},"layers":layers})).unwrap();
    let p = json!({"class":"B","part":"floor","source_lower_datum":"msl","lower_exclusive":true,
        "lower_ft":1100,"upper_ft":1200,"sector_upper_ft":7000,"sector_upper_datum":"msl"});
    let icon = &selected(&layers, &p, "symbol")[0]["layout"]["icon-image"];
    assert_eq!(property(icon, &p), "airspace_tag:B|dark|70|+11");
    let ceiling = &selected(&layers, &p, "fill-extrusion")[0]["paint"]["fill-extrusion-height"];
    assert_eq!(property(ceiling, &p), json!(365.76));
    for (reference, expected) in [("msl", "60000' MSL"), ("fl", "FL600"), ("unl", "UNL")] {
        let p = json!({"ident":"TEST","class":"W","lower_ft":0,"source_lower_datum":"sfc",
            "upper_ft":60000,"source_upper_datum":reference});
        let text = &selected(&layers, &p, "symbol")[0]["layout"]["text-field"];
        assert_eq!(property(text, &p), format!("TEST\nSFC–{expected}"));
    }
}

#[test]
fn cap_compares_only_msl_floors_and_leaves_open_areas_uncapped() {
    let mut style: Style = serde_json::from_value(json!({
        "version":8, "sources":{"airspace":{"type":"vector","tiles":["file:///test/{z}/{x}/{y}"]}},
        "layers": tiled(true)
    }))
    .unwrap();
    let mut resolved = |value: Value| {
        style.set_global_state("airspace-cap-msl-ft", value);
        style
            .layers
            .iter()
            .map(|l| serde_json::to_value(l).unwrap())
            .collect::<Vec<_>>()
    };
    let filtered = resolved(json!(1299));
    let crossing = resolved(json!(1300));
    let lost = resolved(Value::Null);
    for (class, datum, visible) in [
        ("B", "msl", false),
        ("B", "agl", true),
        ("B", "fl", true),
        ("R", "msl", true),
    ] {
        let p = json!({"class":class,"part":"floor","source_lower_datum":datum,"lower_ft":1300,"upper_m":1000});
        assert_eq!(
            selected(&filtered, &p, "fill-extrusion").len(),
            usize::from(visible)
        );
        for stack in [&crossing, &lost] {
            assert_eq!(selected(stack, &p, "fill-extrusion").len(), 1);
        }
    }
    for layers in [
        inspected_airspace_layers("pick"),
        airspace_geojson_layers("inline"),
    ] {
        let no_height = json!({"class":"ADIZ"});
        assert!(selected(&layers, &no_height, "fill-extrusion").is_empty());
        let p = json!({"class":"R","source_lower_datum":"agl","lower_ft":500,"source_upper_datum":"unl"});
        assert_eq!(selected(&layers, &p, "fill-extrusion").len(), 2);
    }
}

#[test]
fn staged_efb_uses_ipad_layers_and_keeps_inspection_on_its_own_source() {
    use super::super::style::{AIRSPACE_SOURCE, airspace_layers, efb_style, source_layers};

    let mut endpoints = crate::SceneryEndpoints::catalog(10, 10);
    let empty = json!({"type":"FeatureCollection","features":[]});
    let bare = efb_style(&endpoints, empty.clone()).unwrap();
    assert!(source_layers(&bare, "airspace").is_empty());
    assert!(!source_layers(&bare, AIRSPACE_SOURCE).is_empty());
    endpoints.nasr_airspace = Some(json!({
        "type":"vector","tiles":["pmtiles://https://example.com/airspace.pmtiles/{z}/{x}/{y}"],
        "minzoom":2, "maxzoom":10,"bounds":[-180.,-14.,180.,82.]
    }));
    let style = efb_style(&endpoints, empty).unwrap();
    let expected = |layers: Vec<Value>| {
        layers
            .into_iter()
            .map(|layer| layer["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let tiled = expected(AirspaceStyle::default().layers("airspace"));
    let overlay = expected(inspected_airspace_layers(AIRSPACE_SOURCE));
    assert!(tiled.iter().any(|id| id == "airspace-label-class-b"));
    assert_eq!(source_layers(&style, "airspace"), tiled);
    assert_eq!(source_layers(&style, AIRSPACE_SOURCE), overlay);
    assert_eq!(airspace_layers(&style), [tiled, overlay].concat());
}

#[test]
fn offline_altitude_tags_keep_signs_bar_and_class_d_corner_gaps() {
    use super::super::airspace_tag::render;
    let blue = render("B|dark|70|+11", 1.).unwrap();
    let sample = |s: &flightdeck_map::navdata::RenderedAeroSprite, x: u32, y: u32| {
        s.rgba
            .as_chunks::<4>()
            .0
            .get((x + y * s.width) as usize)
            .copied()
    };
    assert_eq!(blue.pixel_ratio, 2.);
    assert_eq!(
        sample(&blue, blue.width / 2, blue.height / 2),
        Some([42, 130, 214, 255])
    );
    assert_eq!(sample(&blue, 0, 0), Some([0; 4]));
    assert_ne!(blue.rgba, render("B|dark|70|-11", 1.).unwrap().rgba);
    let magenta = render("C|paper|40|SFC", 4.).unwrap();
    assert_eq!(magenta.pixel_ratio, 3.);
    assert_eq!(
        sample(&magenta, magenta.width / 2, magenta.height / 2),
        Some([158, 42, 124, 255])
    );
    let delta = render("D|paper|-18|", 2.).unwrap();
    assert_eq!(sample(&delta, 5, 5), Some([22, 107, 181, 255]));
    assert_eq!(sample(&delta, delta.width / 2, 5), Some([0; 4]));
    for key in [
        "",
        "B|dark||",
        "C|dark|0123456789|SFC",
        "D|dark|30||",
        "Z|dark|10|00",
    ] {
        assert!(render(key, 2.).is_none());
    }
}

#[test]
fn an_and_above_or_unknown_top_has_no_nominal_ceiling_or_rim() {
    for layers in [
        tiled(false),
        inspected_airspace_layers("pick"),
        airspace_geojson_layers("inline"),
    ] {
        for descriptor in ["AA", "aa", "unspecified"] {
            let mut p = json!({"class":"E", "local_type":"CLASS_E2", "part":"full",
                "source_lower_datum":"agl", "lower_ft":300, "upper_ft":18000,
                "source_upper_datum":descriptor,"boundary_role":"ceiling"});
            if descriptor == "AA" {
                p["sector_upper_descriptor"] = json!("AA");
                p["source_upper_datum"] = json!("msl");
            }
            let faces = selected(&layers, &p, "fill-extrusion");
            assert_eq!(faces.len(), 1);
            let part = &faces[0]["paint"]["fill-extrusion-part"];
            assert_eq!(property(part, &p), "floor");
            assert!(
                !selected(&layers, &p, "line")
                    .iter()
                    .any(|l| l["id"].as_str().unwrap().contains("ceiling"))
            );
            p["display_upper_m"] = json!(365.76);
            p["display_upper_datum"] = json!("agl");
            assert_eq!(
                property(part, &p),
                if descriptor == "unspecified" {
                    "floor"
                } else {
                    "full"
                }
            );
        }
    }
}

#[test]
fn msl_and_agl_limits_reach_terrain_paint_for_tiles_and_selections() {
    for layers in [
        tiled(false),
        inspected_airspace_layers("pick"),
        airspace_geojson_layers("inline"),
    ] {
        for (key, plane, role, absent) in [
            ("lower_min_agl_ft", "base", "floor", "height"),
            ("upper_min_agl_ft", "height", "ceiling", "base"),
        ] {
            let mut p = json!({"class":"MOA","part":"full","lower_ft":11000,"lower_datum":"msl",
                "upper_ft":16000,"upper_datum":"msl", "boundary_role":role,"rim_m":3352.8,"rim_datum":"msl"});
            p[key] = json!(3000);
            let shell = &selected(&layers, &p, "fill-extrusion")[0]["paint"];
            let rims = selected(&layers, &p, "line");
            let rim = rims
                .iter()
                .find(|r| r["id"].as_str().unwrap().contains(role))
                .unwrap();
            for expression in [
                &shell[format!("fill-extrusion-{plane}-min-agl")],
                &rim["paint"]["line-elevation-min-agl"],
            ] {
                assert!((property(expression, &p).as_f64().unwrap() - 914.4).abs() < 1e-5);
            }
            assert_eq!(
                property(&shell[format!("fill-extrusion-{absent}-min-agl")], &p).as_f64(),
                Some(-1.)
            );
        }
    }
    let layers = tiled(false);
    let p = json!({"ident":"JACKAL","class":"MOA","lower_ft":11000,"source_lower_datum":"msl","lower_min_agl_ft":3000,
            "upper_ft":18000,"source_upper_datum":"fl","upper_exclusive":true});
    let label = &selected(&layers, &p, "symbol")[0]["layout"]["text-field"];
    assert_eq!(
        property(label, &p),
        "JACKAL\nMAX(11000' MSL, 3000' AGL)–<FL180"
    );
}

#[test]
fn selected_briefing_volumes_share_the_open_top_and_keep_surface_placement() {
    let layers = flightdeck_map::airspace::style::briefing_volume_layers("briefing_hazards");
    for active in [true, false] {
        let p = json!({"volume":true,"severity":"warning","selected":active,"source_lower_datum":"sfc",
            "lower_m":0.0,"source_upper_datum":"unl"});
        let faces = selected(&layers, &p, "fill-extrusion");
        assert_eq!(faces.len(), 1);
        let paint = &faces[0]["paint"];
        assert_eq!(paint["fill-extrusion-translucent-profile"], "fade-top");
        assert_eq!(paint["fill-extrusion-height"], 100000.);
        assert_eq!(property(&paint["fill-extrusion-base-datum"], &p), "agl");
        assert_eq!(
            property(&paint["fill-extrusion-color"], &p),
            if active { "#00ffff" } else { "#ff453a" }
        );
    }
    let missing = json!({"lower_m":0.,"source_lower_datum":"sfc"});
    assert!(selected(&layers, &missing, "fill-extrusion").is_empty());
}
