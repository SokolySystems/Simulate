//! Shared-GPU `maplibre-rs` adapter for `Simulate` and `Indicate`.

mod atmosphere;
mod budget;
mod chart_assets;
mod chart_layers;
mod chart_symbology;
mod efb_map;
mod entities;
mod error;
mod geodesy;
mod globe_picker;
mod google_3dtiles;
mod hangar_preview;
mod hybrid_loader;
mod landcover;
mod landscape;
mod pose;
mod provider_policy;
mod real_styles;
mod runtime;
mod scenery_loader;
mod streaming;
mod style_policy;
mod usd_aircraft;
mod usd_pass;
mod volume_patch;
mod water;
mod weather_pass;
mod xvs_block;

#[cfg(test)]
mod tests;

pub use atmosphere::*;
pub use budget::{CockpitDeviceTier, HANDHELD_AVAILABLE_MEMORY_BYTES};
pub use chart_assets::{CHART_URL_PREFIX, ChartAssetStore, chart_url};
pub use chart_symbology::*;
pub use efb_map::*;
pub use entities::{
    DynamicEntity3D, DynamicEntityKind, build_conformal_overlay, entities_from_surveillance_belief,
    entity_depth_probes, orientation_from_ned_body_quat,
};
pub use error::MapAdapterError;
pub use globe_picker::{GlobeAirportMarker, GlobePickerSurface, GlobeRunwayEndOverlay};
pub use google_3dtiles::*;
pub use hangar_preview::{
    HANGAR_AUTO_ROTATE_RAD_PER_S, HANGAR_DEFAULT_SIZE, HangarOrbit, HangarPreviewPass,
};
pub use hybrid_loader::HybridTileLoader;
pub use maplibre::{
    coords::LatLon,
    headless::{
        AltitudeReference, Orientation3d, Placement3d, TerrainDrapeMode, TerrainPatchSnapshot,
        ViewSlotId, ViewSlotMask,
    },
    io::resource_loader::SharedLoader,
    overlay::OverlayMesh,
    projection::body::Body as RenderBody,
    render::host_gpu::HostGpu,
    style::Style as MapStyle,
};
pub use pose::*;
pub use provider_policy::{
    AnalyticsLicensed, AttributionProof, DataLicensePolicy, MeshQueryAllowed, ProviderPolicy,
    ReadbackAllowed, RestrictedDisplayOnly, SensorSimAllowed, assert_mesh_query_allowed,
    assert_readback_allowed, assert_sensor_sim_allowed, attribution_proof_for,
};
pub use real_styles::{
    AWS_TERRARIUM_DEM_URL_TEMPLATE, ESRI_WORLD_IMAGERY_URL_TEMPLATE,
    OPENFREEMAP_PLANET_TILEJSON_URL, SceneryEndpoints, belief_aviation_chart_style,
    belief_real_svs_style, style_from_json, truth_real_world_style,
};
pub use runtime::*;
pub use scenery_loader::{
    CATALOG_DEM_URL_TEMPLATE, CATALOG_ORTHO_URL_TEMPLATE, CatalogTileLoader,
    supply_catalog_dem_synchronously, supply_catalog_ortho_synchronously,
    terrarium_tile_to_rgba_image, tile_id_to_world_coords,
};
pub use streaming::{
    CompanionStreamSession, InboundInteractionResult, OutboundDisplayPacket, STREAM_HEADER_BYTES,
    decode_outbound_packet, encode_inbound_interaction_bytes,
};
pub use style_policy::{and_filter, apply_default_style_policy};
pub use usd_aircraft::*;
pub use usd_pass::{OwnshipVisualKind, StructuralDatum, TrafficModelId, USD_AIRCRAFT_PASS};
pub use volume_patch::*;
pub use water::*;
pub use weather_pass::{WEATHER_COCKPIT_PASS, WEATHER_SCENE_PASS, WEATHER_WORLD_PASS};
pub use xvs_block::{
    XVS_DEFAULT_PERIOD, XvsSvsConfig, XvsSvsInput, XvsSvsMbdBlock, XvsSvsOutput, XvsSvsSnapshot,
    xvs_svs_component_spec,
};
