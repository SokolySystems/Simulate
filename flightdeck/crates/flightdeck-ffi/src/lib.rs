//! C-ABI staticlib bridge exposing [`flightdeck_core`] to Swift, iPadOS, and Apple Vision Pro (`visionOS`).

#![deny(missing_docs)]

/// C-ABI functions and owned byte-buffer types exported to `FlightDeckKit`.
pub mod bridge;

pub use bridge::airspace::*;
pub use bridge::altimetry::*;
pub use bridge::cifp::*;
pub use bridge::cockpit_feed::*;
pub use bridge::doc_sync::*;
pub use bridge::flight_plan::*;
pub use bridge::flight_report::*;
pub use bridge::fpl::*;
pub use bridge::georef::*;
pub use bridge::leg_geometry::*;
pub use bridge::map_controls::*;
pub use bridge::nav_tools::*;
pub use bridge::notices::*;
pub use bridge::offline::*;
pub use bridge::planning::*;
pub use bridge::route_words::*;
pub use bridge::sensors::{
    flightdeck_session_device_accuracy, flightdeck_session_device_view_changed,
    flightdeck_session_pad_presentation,
};
pub use bridge::ssi::*;
pub use bridge::terrain::*;
pub use bridge::user_store::*;
pub use bridge::{
    FlightDeckBodyInfo, FlightDeckByteBuffer, FlightDeckKmlStatus, FlightDeckMapSymbologyScale,
    FlightDeckSkyState, FlightDeckSpriteImage, flightdeck_aero_points, flightdeck_aero_points_free,
    flightdeck_aero_points_geojson, flightdeck_aero_style_layers_json,
    flightdeck_aero_symbol_layers_for_preset_json, flightdeck_airac_code_at_unix,
    flightdeck_aircraft_classify_json, flightdeck_aircraft_parse_lookup_json,
    flightdeck_airmass_advisories_geojson, flightdeck_airmass_geojson,
    flightdeck_airmass_ingest_awc_json, flightdeck_airmass_ingest_briefing_json,
    flightdeck_airmass_stations_geojson, flightdeck_airmass_summary_json,
    flightdeck_briefing_airport_badges_json, flightdeck_briefing_airport_key,
    flightdeck_briefing_build_geojson_json, flightdeck_briefing_build_panel_summary_json,
    flightdeck_briefing_execute_tool_json, flightdeck_briefing_fallback_qa_json,
    flightdeck_briefing_geometry_polygon_ring_json, flightdeck_briefing_item_filter_json,
    flightdeck_briefing_parse_ngb_json, flightdeck_briefing_parse_runway_closures_json,
    flightdeck_briefing_plan_tour_bundle_json, flightdeck_briefing_runway_closure_line_on_json,
    flightdeck_briefing_runway_closure_lines_json, flightdeck_briefing_same_airport,
    flightdeck_briefing_same_runway_end, flightdeck_briefing_summarize_deterministic_json,
    flightdeck_briefing_validate_tour_json, flightdeck_byte_buffer_free,
    flightdeck_chart_56day_cycle_json, flightdeck_choose_pack_json,
    flightdeck_compute_map_symbology_scale, flightdeck_decode_aviation_text_json,
    flightdeck_discovery_beacon_port, flightdeck_flight_bind_briefing,
    flightdeck_flight_upsert_json, flightdeck_flights_json, flightdeck_flights_restore_json,
    flightdeck_get_layers_json, flightdeck_metar_flight_category,
    flightdeck_render_aero_sprite_rgba, flightdeck_resolve_style_config_json,
    flightdeck_route_optimal_insertion_index, flightdeck_session_body_info,
    flightdeck_session_cage_attitude_zero, flightdeck_session_clear_discovered_panels,
    flightdeck_session_clear_kml, flightdeck_session_clear_navdata,
    flightdeck_session_configure_connext_auth, flightdeck_session_discovered_panels_json,
    flightdeck_session_emit_hud, flightdeck_session_evaluate_sky, flightdeck_session_free,
    flightdeck_session_ingest_connext, flightdeck_session_ingest_device_gnss,
    flightdeck_session_ingest_device_imu, flightdeck_session_ingest_device_pressure,
    flightdeck_session_ingest_discovery_beacon, flightdeck_session_ingest_gdl90,
    flightdeck_session_ingest_gdl90_at, flightdeck_session_ingest_internet_adsb_json,
    flightdeck_session_ingest_xplane_udp, flightdeck_session_kml_status,
    flightdeck_session_kml_track_json, flightdeck_session_load_kml,
    flightdeck_session_load_navdata_simwpt, flightdeck_session_lookup_airport_json,
    flightdeck_session_new_on, flightdeck_session_panel_surveillance_json,
    flightdeck_session_panel_surveillance_json_at, flightdeck_session_panel_sync_json,
    flightdeck_session_pick_nav_point_json, flightdeck_session_probes_allowed,
    flightdeck_session_render_frame, flightdeck_session_render_pad_frame,
    flightdeck_session_request_panel_fpl, flightdeck_session_reset_attitude_cage,
    flightdeck_session_reset_connext, flightdeck_session_runways_geojson,
    flightdeck_session_search_nav_points_json, flightdeck_session_seek_kml,
    flightdeck_session_set_allow_device_gnss, flightdeck_session_set_attitude_fusion_mode,
    flightdeck_session_set_body, flightdeck_session_set_camera_view,
    flightdeck_session_set_crown_turn, flightdeck_session_set_designated_track,
    flightdeck_session_set_flight_plan_route, flightdeck_session_set_head_pose,
    flightdeck_session_set_hud_fov, flightdeck_session_set_kml_playback,
    flightdeck_session_set_navdata_clock, flightdeck_session_set_ownship_filter,
    flightdeck_session_set_source_mode, flightdeck_session_stars_f32,
    flightdeck_session_tick_connext, flightdeck_session_write_panel_fpl_json,
    flightdeck_set_layers_json, flightdeck_set_map_viewport, flightdeck_verified_glyph_pack,
    flightdeck_xplane_udp_port,
};

/// Duration of a released touch glance on flat displays, in milliseconds.
// SAFETY: FlightDeck owns this unique C symbol. It takes no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_glance_hold_ms() -> u32 {
    flightdeck_core::GLANCE_HOLD_MS
}

/// Returns `true` only when the Rust staticlib was compiled with `--features staging-env`.
// SAFETY: FlightDeck owns this unique C symbol. It takes no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_build_is_staging() -> bool {
    flightdeck_notam::is_staging_build()
}
