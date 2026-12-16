//! Aeronautical navigation symbology, SDF sprites, runway GeoJSON/markings, 3D airspace
//! extrusion, terrain overlays, AIRAC cycle arithmetic, and map-hold route editing.

pub mod airac;
pub mod airspace;
pub mod cifp;
pub mod flight_plan;
pub mod georef;
pub mod navdata;
pub mod route_editor;
pub mod terrain;

pub use airac::{Chart56DayCycle, airac_code_at_unix, chart_56day_cycle_at_unix};
pub use georef::{
    solve_apd_from_graticule, solve_apd_from_thresholds, solve_apd_from_vector_runways,
    solve_geopdf_viewport, wgs84_meters_per_degree,
};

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
