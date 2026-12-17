use super::*;
use crate::navdata::MapStylePresetId;
use std::collections::HashSet;

fn layers(preset: MapStylePresetId, cap_enabled: bool) -> Vec<Value> {
    AirspaceStyle {
        chart: AirspaceSymbologyStyle::for_preset(preset),
        paper: false,
        class_g: false,
        transition: true,
        restricted: true,
        military: true,
        cap_enabled,
    }
    .layers("volumes")
}

fn layer<'a>(layers: &'a [Value], id: &str) -> &'a Value {
    layers.iter().find(|layer| layer["id"] == id).unwrap()
}

#[test]
fn airspace_passes_share_placement_and_only_open_walls_fade() {
    let tiled = layers(MapStylePresetId::Vfr, true);
    let selected = inspected_airspace_layers("pick");
    let inline = airspace_geojson_layers("overlay");
    let passes = [
        (&tiled, "airspace-volumes-vfr-tier1"),
        (&selected, "inspected-airspace-volume"),
        (&inline, "efb-airspace-volume"),
    ];
    let original = &layer(&tiled, passes[0].1)["paint"];
    for (layers, id) in passes {
        let walls = &layer(layers, &format!("{id}-open"))["paint"];
        assert_eq!(walls["fill-extrusion-height"], 100_000.0);
        assert_eq!(walls["fill-extrusion-part"], "walls");
        assert_eq!(walls["fill-extrusion-translucent-profile"], "fade-top");
        assert_eq!(
            layer(layers, &format!("{id}-open-floor"))["paint"]["fill-extrusion-part"],
            "floor"
        );
        let shelves = &layer(layers, &format!("{id}-shelves"))["paint"];
        assert_eq!(
            shelves["fill-extrusion-translucent-profile"],
            "underside-grid"
        );
        for key in [
            "fill-extrusion-base",
            "fill-extrusion-height",
            "fill-extrusion-base-datum",
            "fill-extrusion-height-datum",
        ] {
            assert_eq!(layer(layers, id)["paint"][key], original[key]);
            assert_eq!(shelves[key], original[key]);
        }
    }
}

#[test]
fn presets_keep_distinct_layers_and_controlled_callouts() {
    for preset in [
        MapStylePresetId::Vfr,
        MapStylePresetId::Briefing,
        MapStylePresetId::IfrLow,
        MapStylePresetId::IfrHigh,
    ] {
        let layers = layers(preset, false);
        let ids: HashSet<_> = layers
            .iter()
            .filter_map(|item| item["id"].as_str())
            .collect();
        assert_eq!(ids.len(), layers.len());
        assert_eq!(
            ids.contains("airspace-label-class-b"),
            matches!(preset, MapStylePresetId::Vfr | MapStylePresetId::Briefing)
        );
        assert!(ids.contains("airspace-label-sua"));
        assert!(layers.iter().all(|item| item["source"] == "volumes"));
    }
}
