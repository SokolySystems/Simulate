//! Aeronautical navigation symbology, SDF sprites, runway GeoJSON/markings, 3D airspace
//! extrusion, terrain overlays, and map-hold route editing.

pub mod airspace;
pub mod navdata;
pub mod route_editor;
pub mod terrain;

pub use airspace::{
    AirspaceAlert, AirspaceAlertLevel, AirspaceClassStyle, AirspaceCoordinator,
    AirspaceRenderVolume,
};
pub use navdata::{
    DisplayMetrics, MapSymbologyScale, NavdataCycleWindow, NavdataStore, RenderedAeroSprite,
    compute_map_symbology_scale, render_aero_sprite_rgba,
};
pub use route_editor::{
    OptimalInsertDisposition, RouteLegHit, RoutePointCoord, format_coordinate_ident,
    great_circle_distance_m, nearest_route_leg_hit, optimal_insertion_index, sanitize_route_ident,
};
pub use terrain::{RunwayOverlay3D, TerrainMesh};
