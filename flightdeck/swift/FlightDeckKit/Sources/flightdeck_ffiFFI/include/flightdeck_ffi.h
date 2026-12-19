#ifndef FLIGHTDECK_FFI_H
#define FLIGHTDECK_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct FlightDeckSession FlightDeckSession;

typedef struct FlightDeckByteBuffer {
    uint8_t *ptr;
    size_t len;
    size_t cap;
} FlightDeckByteBuffer;

typedef struct FlightDeckBodyInfo {
    uint8_t body_code;
    double render_radius_m;
    double highest_ground_m;
    double lowest_ground_m;
    double semi_major_m;
    double semi_minor_m;
    double surface_gravity_mps2;
    bool has_atmosphere;
    bool is_earth_wgs84;
} FlightDeckBodyInfo;

typedef struct FlightDeckSkyState {
    bool has_sun;
    double sun_fixed_x;
    double sun_fixed_y;
    double sun_fixed_z;
    double sun_angular_radius_deg;
    bool has_moon;
    double moon_fixed_x;
    double moon_fixed_y;
    double moon_fixed_z;
    double moon_angular_radius_deg;
    float night_brightness;
    bool atmosphere;
    bool stars_updated;
    uint32_t star_count;
} FlightDeckSkyState;

typedef struct FlightDeckKmlStatus {
    bool has_track;
    bool paused;
    float speed_multiplier;
    double elapsed_s;
    double duration_s;
    uint32_t point_count;
} FlightDeckKmlStatus;

typedef struct FlightDeckSpriteImage {
    uint32_t width;
    uint32_t height;
    float pixel_ratio;
    float anchor_x;
    float anchor_y;
    FlightDeckByteBuffer buffer;
} FlightDeckSpriteImage;

FlightDeckSession *flightdeck_session_new_on(uint8_t body_code);
void flightdeck_session_free(FlightDeckSession *session);

bool flightdeck_session_set_body(FlightDeckSession *session, uint8_t body_code, uint64_t now_ms);
FlightDeckBodyInfo flightdeck_session_body_info(const FlightDeckSession *session);

bool flightdeck_session_set_source_mode(FlightDeckSession *session, uint8_t mode_code);
void flightdeck_session_set_crown_turn(FlightDeckSession *session, float turn);
void flightdeck_session_set_head_pose(
    FlightDeckSession *session,
    float yaw_rad,
    float pitch_rad,
    float roll_rad
);
void flightdeck_session_set_hud_fov(FlightDeckSession *session, float vertical_fov_rad);
void flightdeck_session_set_camera_view(
    FlightDeckSession *session,
    bool active,
    double latitude_deg,
    double longitude_deg,
    double altitude_datum_m,
    double true_heading_deg,
    double pitch_deg,
    double roll_deg,
    bool has_dem,
    double dem_datum_m
);
void flightdeck_session_set_fpv_look_offset(
    FlightDeckSession *session,
    bool active,
    double yaw_deg,
    double pitch_deg
);
uint32_t flightdeck_glance_hold_ms(void);
FlightDeckByteBuffer flightdeck_session_emit_hud(FlightDeckSession *session, float width, float height);
FlightDeckByteBuffer flightdeck_session_runways_geojson(
    const FlightDeckSession *session,
    double center_lat_deg,
    double center_lon_deg,
    double radius_km
);
void flightdeck_session_set_flight_plan_route(
    FlightDeckSession *session,
    const uint8_t *route_utf8,
    size_t route_len
);
FlightDeckByteBuffer flightdeck_session_lookup_airport_json(
    const FlightDeckSession *session,
    const uint8_t *code_utf8,
    size_t code_len
);
void flightdeck_session_set_designated_track(
    FlightDeckSession *session,
    bool has_track,
    uint64_t track_id
);

FlightDeckSkyState flightdeck_session_evaluate_sky(
    FlightDeckSession *session,
    double utc_unix_s,
    double fallback_lat_deg,
    double fallback_lon_deg,
    double fallback_alt_datum_m
);
const float *flightdeck_session_stars_f32(const FlightDeckSession *session, uint32_t *out_star_count);

FlightDeckByteBuffer flightdeck_session_ingest_connext(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    uint64_t now_ms
);
FlightDeckByteBuffer flightdeck_session_tick_connext(FlightDeckSession *session, uint64_t now_ms);

void flightdeck_session_ingest_gdl90(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    uint64_t now_ms
);
void flightdeck_session_reset_connext(FlightDeckSession *session);
void flightdeck_session_configure_connext_auth(
    FlightDeckSession *session,
    uint32_t key_slot,
    const uint8_t *seed_ptr,
    size_t seed_len,
    const uint8_t *blob_ptr,
    size_t blob_len
);
FlightDeckByteBuffer flightdeck_session_request_panel_fpl(const FlightDeckSession *session);
FlightDeckByteBuffer flightdeck_session_write_panel_fpl_json(
    FlightDeckSession *session,
    const uint8_t *json_utf8,
    size_t json_len
);
uint32_t flightdeck_session_ingest_internet_adsb_json(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    uint64_t now_ms
);
void flightdeck_session_set_ownship_filter(
    FlightDeckSession *session,
    bool omit_ownship,
    const uint8_t *query_utf8,
    size_t query_len
);
FlightDeckByteBuffer flightdeck_session_panel_surveillance_json(const FlightDeckSession *session);
uint16_t flightdeck_discovery_beacon_port(void);
bool flightdeck_session_ingest_discovery_beacon(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    const uint8_t *sender_utf8,
    size_t sender_len,
    uint64_t now_ms
);
FlightDeckByteBuffer flightdeck_session_discovered_panels_json(
    FlightDeckSession *session,
    uint64_t now_ms
);
void flightdeck_session_clear_discovered_panels(FlightDeckSession *session);
uint16_t flightdeck_xplane_udp_port(void);
uint32_t flightdeck_session_ingest_xplane_udp(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    uint64_t now_ms
);
size_t flightdeck_route_optimal_insertion_index(
    const double *lats_ptr,
    const double *lons_ptr,
    size_t count,
    size_t active_index,
    double new_lat_deg,
    double new_lon_deg,
    bool is_airport,
    double planet_radius_m
);

void flightdeck_session_set_attitude_fusion_mode(FlightDeckSession *session, uint8_t mode_code);
void flightdeck_session_set_allow_device_gnss(FlightDeckSession *session, bool allow);
void flightdeck_session_ingest_device_imu(
    FlightDeckSession *session,
    double gx_rps,
    double gy_rps,
    double gz_rps,
    double fx_g,
    double fy_g,
    double fz_g,
    bool has_mag_hdg,
    double mag_hdg_deg,
    uint64_t now_ms
);
/* alt_msl_m is NaN for a horizontal-only GNSS fix. */
void flightdeck_session_ingest_device_gnss(
    FlightDeckSession *session,
    double lat_deg,
    double lon_deg,
    double alt_msl_m,
    bool has_pa_ft,
    double pa_ft,
    bool has_gs_kt,
    double gs_kt,
    bool has_trk_deg,
    double trk_deg,
    bool has_vsi_fpm,
    double vsi_fpm,
    uint64_t now_ms
);
bool flightdeck_session_cage_attitude_zero(FlightDeckSession *session);
void flightdeck_session_reset_attitude_cage(FlightDeckSession *session);

bool flightdeck_session_load_kml(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    uint64_t now_ms
);
void flightdeck_session_clear_kml(FlightDeckSession *session);
void flightdeck_session_set_kml_playback(
    FlightDeckSession *session,
    bool paused,
    float speed_multiplier,
    uint64_t now_ms
);
void flightdeck_session_seek_kml(
    FlightDeckSession *session,
    double fraction,
    uint64_t now_ms
);
FlightDeckKmlStatus flightdeck_session_kml_status(const FlightDeckSession *session);
FlightDeckByteBuffer flightdeck_session_kml_track_json(const FlightDeckSession *session);

FlightDeckByteBuffer flightdeck_session_render_frame(FlightDeckSession *session, uint64_t now_ms);
FlightDeckByteBuffer flightdeck_session_render_pad_frame(FlightDeckSession *session, uint64_t now_ms);
FlightDeckByteBuffer flightdeck_verified_glyph_pack(void);
void flightdeck_byte_buffer_free(FlightDeckByteBuffer buf);

bool flightdeck_session_load_navdata_simwpt(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    const uint8_t *airac_utf8,
    size_t airac_len,
    const uint8_t *eff_date_utf8,
    size_t eff_date_len,
    double effective_from_utc_s,
    double effective_until_utc_s
);
uint32_t flightdeck_session_supplement_navdata_simwpt2(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len
);
void flightdeck_session_clear_navdata(FlightDeckSession *session);
void flightdeck_session_set_navdata_clock(
    FlightDeckSession *session,
    bool has_override,
    double utc_s
);
FlightDeckByteBuffer flightdeck_session_aero_points_geojson(
    const FlightDeckSession *session,
    double min_lat_deg,
    double min_lon_deg,
    double max_lat_deg,
    double max_lon_deg,
    double zoom,
    uint32_t category_mask,
    uint8_t chart_style_code,
    bool opaque_paper_chart,
    double now_utc_s
);
FlightDeckByteBuffer flightdeck_session_pick_nav_point_json(
    const FlightDeckSession *session,
    double lat_deg,
    double lon_deg,
    double max_radius_m,
    double zoom,
    uint32_t category_mask,
    double now_utc_s
);
FlightDeckByteBuffer flightdeck_session_search_nav_points_json(
    const FlightDeckSession *session,
    const uint8_t *query_utf8,
    size_t query_len,
    bool has_near,
    double near_lat_deg,
    double near_lon_deg,
    uint32_t limit,
    double now_utc_s
);
FlightDeckByteBuffer flightdeck_session_search_nav_points_viewport_json(
    const FlightDeckSession *session,
    const uint8_t *query_utf8,
    size_t query_len,
    bool has_near,
    double near_lat_deg,
    double near_lon_deg,
    bool has_viewport,
    double min_lat_deg,
    double min_lon_deg,
    double max_lat_deg,
    double max_lon_deg,
    uint32_t limit,
    double now_utc_s
);
bool flightdeck_session_set_airspace_pmtiles_path(
    const FlightDeckSession *session,
    const uint8_t *path_utf8,
    size_t path_len
);
FlightDeckByteBuffer flightdeck_session_airspaces_at_point_json(
    const FlightDeckSession *session,
    double lat_deg,
    double lon_deg
);
FlightDeckByteBuffer flightdeck_session_search_airspaces_json(
    const FlightDeckSession *session,
    const uint8_t *query_utf8,
    size_t query_len,
    bool has_near,
    double near_lat_deg,
    double near_lon_deg,
    uint32_t limit
);
typedef struct {
    float adaptive_scale;
    float ownship_icon_scale;
    float traffic_icon_z4;
    float traffic_icon_z8;
    float traffic_icon_z12;
    float traffic_label_scale;
    float traffic_label_offset_above;
    float traffic_label_offset_below;
    float aero_icon_z4;
    float aero_icon_z7;
    float aero_icon_z10;
    float aero_icon_z13;
    float aero_label_scale;
    float aero_label_offset_y;
    float route_core_width;
    float route_casing_width;
    float declutter_cell_scale;
} FlightDeckMapSymbologyScale;

FlightDeckMapSymbologyScale flightdeck_compute_map_symbology_scale(
    float viewport_width_pt,
    float viewport_height_pt,
    float pixels_per_inch,
    float backing_scale,
    float viewing_distance_mm,
    float user_scale
);

FlightDeckSpriteImage flightdeck_render_aero_sprite_rgba(
    const uint8_t *spec_utf8,
    size_t spec_len,
    float pixel_ratio
);

typedef struct FlightDeckAirspaceStyle {
    bool paper, ifr, high, labels;
    bool class_g, transition, restricted, military;
    bool cap_enabled;
} FlightDeckAirspaceStyle;

FlightDeckByteBuffer flightdeck_airspace_style_layers_json(FlightDeckAirspaceStyle input);
FlightDeckByteBuffer flightdeck_inspected_airspace_layers_json(void);
FlightDeckByteBuffer flightdeck_briefing_volume_layers_json(void);
FlightDeckByteBuffer flightdeck_graphic_tfr_layers_json(void);
FlightDeckByteBuffer flightdeck_airspace_pattern_names_json(void);
FlightDeckSpriteImage flightdeck_render_airspace_pattern_rgba(
    const uint8_t *name_utf8,
    size_t name_len,
    bool *out_sdf
);
FlightDeckByteBuffer flightdeck_graphic_tfr_json(
    const char *cache, const char *index, const char *details,
    int64_t checked_at, int64_t reference_utc, bool stale);
FlightDeckByteBuffer flightdeck_graphic_tfr_hits_json(
    const char *cache, int64_t reference_utc, bool stale, double latitude, double longitude);

FlightDeckByteBuffer flightdeck_aero_style_layers_json(
    uint8_t kind,
    const uint8_t *source_name_utf8,
    size_t source_name_len,
    const uint8_t *source_layer_utf8,
    size_t source_layer_len,
    bool on_paper_chart,
    FlightDeckMapSymbologyScale scale
);

FlightDeckByteBuffer flightdeck_get_layers_json(const FlightDeckSession *session);
int32_t flightdeck_set_layers_json(
    FlightDeckSession *session,
    const uint8_t *json_utf8,
    size_t json_len
);
int32_t flightdeck_set_map_viewport(
    FlightDeckSession *session,
    double lat_deg,
    double lon_deg,
    double span_nm,
    float zoom
);
int32_t flightdeck_airmass_ingest_awc_json(
    FlightDeckSession *session,
    const uint8_t *kind_utf8,
    size_t kind_len,
    const uint8_t *data_ptr,
    size_t data_len,
    int64_t now_utc_s,
    uint64_t now_ms
);
FlightDeckByteBuffer flightdeck_airmass_geojson(const FlightDeckSession *session);
FlightDeckByteBuffer flightdeck_airmass_summary_json(const FlightDeckSession *session);
FlightDeckByteBuffer flightdeck_flights_json(const FlightDeckSession *session);
FlightDeckByteBuffer flightdeck_flight_upsert_json(
    FlightDeckSession *session,
    const uint8_t *json_utf8,
    size_t json_len
);
int32_t flightdeck_flights_restore_json(
    FlightDeckSession *session,
    const uint8_t *json_utf8,
    size_t json_len
);
int32_t flightdeck_flight_bind_briefing(
    FlightDeckSession *session,
    const uint8_t *flight_id_utf8,
    size_t flight_id_len,
    const uint8_t *briefing_id_utf8,
    size_t briefing_id_len
);
FlightDeckByteBuffer flightdeck_profile_slice_json(
    const FlightDeckSession *session,
    int32_t cruise_alt_ft,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_resolve_style_config_json(
    uint8_t preset_code,
    const uint8_t *overrides_utf8,
    size_t overrides_len
);
FlightDeckByteBuffer flightdeck_aero_symbol_layers_for_preset_json(
    const uint8_t *source_name_utf8,
    size_t source_name_len,
    const uint8_t *source_layer_utf8,
    size_t source_layer_len,
    uint8_t on_paper,
    FlightDeckMapSymbologyScale scale,
    uint8_t preset_code,
    const uint8_t *overrides_utf8,
    size_t overrides_len
);
FlightDeckByteBuffer flightdeck_metar_flight_category(
    const uint8_t *metar_utf8,
    size_t metar_len
);
FlightDeckByteBuffer flightdeck_decode_aviation_text_json(
    const uint8_t *kind_utf8,
    size_t kind_len,
    const uint8_t *text_utf8,
    size_t text_len,
    const uint8_t *flight_category_utf8,
    size_t flight_category_len
);
int32_t flightdeck_airmass_ingest_leidos_json(
    FlightDeckSession *session,
    const uint8_t *json_utf8,
    size_t json_len,
    int64_t now_utc_s,
    uint64_t now_ms
);
FlightDeckByteBuffer flightdeck_airmass_stations_geojson(
    const FlightDeckSession *session,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_airmass_advisories_geojson(
    const FlightDeckSession *session,
    int64_t now_utc_s,
    double zoom,
    bool has_pinned_plate,
    bool all_altitudes,
    bool airborne_stage
);
void flightdeck_session_ingest_gdl90_at(
    FlightDeckSession *session,
    const uint8_t *bytes,
    size_t len,
    int64_t now_utc_s,
    uint64_t now_ms
);

FlightDeckByteBuffer flightdeck_briefing_parse_ngb_json(
    const FlightDeckSession *session,
    const uint8_t *ngb_utf8,
    size_t ngb_len,
    const uint8_t *ctx_utf8,
    size_t ctx_len
);
FlightDeckByteBuffer flightdeck_briefing_plan_tour_bundle_json(
    const FlightDeckSession *session,
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_validate_tour_json(
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_execute_tool_json(
    const FlightDeckSession *session,
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_fallback_qa_json(
    const FlightDeckSession *session,
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_build_geojson_json(
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_airport_badges_json(
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_summarize_deterministic_json(
    const uint8_t *request_utf8,
    size_t request_len
);
bool flightdeck_briefing_same_airport(
    const uint8_t *lhs_utf8,
    size_t lhs_len,
    const uint8_t *rhs_utf8,
    size_t rhs_len
);
FlightDeckByteBuffer flightdeck_briefing_airport_key(
    const uint8_t *code_utf8,
    size_t code_len
);
bool flightdeck_briefing_same_runway_end(
    const uint8_t *lhs_utf8,
    size_t lhs_len,
    const uint8_t *rhs_utf8,
    size_t rhs_len
);
FlightDeckByteBuffer flightdeck_briefing_parse_runway_closures_json(
    const uint8_t *items_utf8,
    size_t items_len
);
FlightDeckByteBuffer flightdeck_briefing_runway_closure_line_on_json(
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_runway_closure_lines_json(
    const FlightDeckSession *session,
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_build_panel_summary_json(
    const uint8_t *request_utf8,
    size_t request_len
);
FlightDeckByteBuffer flightdeck_briefing_item_filter_json(
    const uint8_t *item_utf8,
    size_t item_len
);
FlightDeckByteBuffer flightdeck_briefing_geometry_polygon_ring_json(
    const uint8_t *geom_utf8,
    size_t geom_len,
    size_t circle_segments
);
FlightDeckByteBuffer flightdeck_airac_code_at_unix(int64_t unix_secs);
FlightDeckByteBuffer flightdeck_chart_56day_cycle_json(int64_t unix_secs);

/* ICAO flight plan filing, user-bound pilot/vehicle store, ViewModels,
 * briefing request payloads, .fpl/.gpx exchange, and Connext FPN/RI.
 * All entry points return JSON in a FlightDeckByteBuffer; errors return
 * {"error":{"code","message"}}. Free with flightdeck_byte_buffer_free. */
FlightDeckByteBuffer flightdeck_fpl_validate_plan_json(const char *plan_json,
                                                      int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_draft_from_profile_json(const char *plan_id,
                                                            const char *user_id,
                                                            const char *vehicle_json,
                                                            const char *pilot_json,
                                                            int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_apply_lifecycle_json(const char *record_json,
                                                         const char *action_json,
                                                         int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_reconcile_external_json(const char *record_json,
                                                            const char *remote_plan_json,
                                                            const char *remote_meta_json,
                                                            int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_parse_alert_json(const char *alert_json,
                                                     int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_prepare_wire_request_json(const char *command_json,
                                                              const char *auth_gate_json,
                                                              int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_apply_wire_response_json(const char *record_json,
                                                             const char *command_json,
                                                             const char *response_json,
                                                             int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_pilot_editor_reduce_json(const char *state_json,
                                                             const char *action_json);
FlightDeckByteBuffer flightdeck_fpl_vehicle_editor_reduce_json(const char *state_json,
                                                               const char *action_json);
FlightDeckByteBuffer flightdeck_fpl_plan_form_reduce_json(const char *state_json,
                                                           const char *action_json,
                                                           int64_t now_unix);
FlightDeckByteBuffer flightdeck_fpl_plan_list_view_json(const char *plans_json,
                                                        int64_t now_unix);

FlightDeckByteBuffer flightdeck_fpl_store_load_pilot_json(const char *base_dir,
                                                          const char *user_id);
FlightDeckByteBuffer flightdeck_fpl_store_save_pilot_json(const char *base_dir,
                                                          const char *pilot_json);
FlightDeckByteBuffer flightdeck_fpl_store_list_vehicles_json(const char *base_dir,
                                                             const char *user_id);
FlightDeckByteBuffer flightdeck_fpl_store_upsert_vehicle_json(const char *base_dir,
                                                              const char *vehicle_json);
FlightDeckByteBuffer flightdeck_fpl_store_set_default_vehicle_json(const char *base_dir,
                                                                   const char *user_id,
                                                                   const char *vehicle_id);
FlightDeckByteBuffer flightdeck_fpl_store_delete_vehicle_json(const char *base_dir,
                                                              const char *user_id,
                                                              const char *vehicle_id);
FlightDeckByteBuffer flightdeck_fpl_store_list_plans_json(const char *base_dir,
                                                          const char *user_id);
FlightDeckByteBuffer flightdeck_fpl_store_upsert_plan_json(const char *base_dir,
                                                           const char *plan_record_json);
FlightDeckByteBuffer flightdeck_fpl_store_remove_plan_json(const char *base_dir,
                                                           const char *user_id,
                                                           const char *plan_id);

FlightDeckByteBuffer flightdeck_fpl_build_briefing_payload_json(const char *request_json);
FlightDeckByteBuffer flightdeck_fpl_exchange_import_json(const uint8_t *data_ptr,
                                                         size_t data_len);
FlightDeckByteBuffer flightdeck_fpl_exchange_export_fpl_xml(const char *waypoints_json,
                                                            const char *route_name,
                                                            const char *created_iso_utc);
FlightDeckByteBuffer flightdeck_connext_encode_fpn_json(const char *input_json);
FlightDeckByteBuffer flightdeck_connext_decode_fpn_json(const char *fpn_utf8);
FlightDeckByteBuffer flightdeck_fpl_parse_comment_metadata_json(const char *raw_utf8);

typedef struct FlightDeckRouteLegMetrics {
    double distance_meters;
    double initial_bearing_true_deg;
} FlightDeckRouteLegMetrics;

FlightDeckRouteLegMetrics flightdeck_route_leg_metrics(
    double lat1_deg,
    double lon1_deg,
    double lat2_deg,
    double lon2_deg,
    double radius_meters
);
FlightDeckByteBuffer flightdeck_route_gc_samples_json(
    double from_lat_deg,
    double from_lon_deg,
    double to_lat_deg,
    double to_lon_deg,
    double radius_meters,
    double step_nm,
    size_t min_steps,
    size_t max_steps
);
FlightDeckByteBuffer flightdeck_parse_altitude_constraint_json(const char *raw_utf8);
FlightDeckByteBuffer flightdeck_parse_altitude_constraint_feet_json(const char *tag_utf8);
FlightDeckByteBuffer flightdeck_flight_plan_reduce_json(
    const char *state_json,
    const char *action_json
);
FlightDeckByteBuffer flightdeck_flight_plan_normalize_json(const char *state_json);
FlightDeckByteBuffer flightdeck_flight_plan_geojson(const char *input_json);
FlightDeckByteBuffer flightdeck_along_track_samples_json(const char *input_json);
FlightDeckByteBuffer flightdeck_build_vertical_profile_snapshot_json(const char *input_json);

typedef struct FlightDeckCifpDb FlightDeckCifpDb;

FlightDeckCifpDb *flightdeck_cifp_open_file(const char *path_utf8);
FlightDeckCifpDb *flightdeck_cifp_open_bytes(const uint8_t *data_ptr, size_t data_len);
void flightdeck_cifp_free(FlightDeckCifpDb *handle);
FlightDeckByteBuffer flightdeck_cifp_metadata_json(const FlightDeckCifpDb *handle);
FlightDeckByteBuffer flightdeck_cifp_lookup_airway_json(
    const FlightDeckCifpDb *handle,
    const char *route_ident
);
FlightDeckByteBuffer flightdeck_cifp_expand_airway_json(
    const FlightDeckCifpDb *handle,
    const char *route_ident,
    const char *entry_ident,
    const char *exit_ident,
    bool include_entry
);
FlightDeckByteBuffer flightdeck_cifp_airways_geojson(
    const FlightDeckCifpDb *handle,
    double min_lat,
    double min_lon,
    double max_lat,
    double max_lon,
    bool include_low,
    bool include_high
);
FlightDeckByteBuffer flightdeck_cifp_procedures_json(
    const FlightDeckCifpDb *handle,
    const char *airport_code,
    bool has_kind_filter,
    uint8_t kind_code
);
FlightDeckByteBuffer flightdeck_cifp_transition_legs_json(
    const FlightDeckCifpDb *handle,
    size_t first_leg_index,
    size_t leg_count
);
FlightDeckByteBuffer flightdeck_cifp_assemble_procedure_json(
    const FlightDeckCifpDb *handle,
    const char *request_json
);
FlightDeckByteBuffer flightdeck_cifp_tokenize_route_json(const char *tokens_json);
FlightDeckByteBuffer flightdeck_cifp_splice_procedure_json(const char *request_json);
FlightDeckByteBuffer flightdeck_georef_solve_geopdf_vp_json(const char *input_json);
FlightDeckByteBuffer flightdeck_georef_solve_apd_vectors_json(const char *input_json);
FlightDeckByteBuffer flightdeck_georef_solve_apd_thresholds_json(const char *input_json);
FlightDeckByteBuffer flightdeck_georef_solve_apd_graticule_json(const char *input_json);
FlightDeckByteBuffer flightdeck_aircraft_classify_json(const char *tail_utf8);
FlightDeckByteBuffer flightdeck_aircraft_parse_lookup_json(
    const char *authority_utf8,
    const char *tail_utf8,
    const char *body_utf8
);
FlightDeckByteBuffer flightdeck_fpl_vehicle_code_catalog_json(void);

bool flightdeck_session_open_cache_store(
    FlightDeckSession *session,
    const char *path_utf8,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_export_cache_bytes(FlightDeckSession *session);
bool flightdeck_session_import_cache_bytes(
    FlightDeckSession *session,
    const uint8_t *data_ptr,
    size_t data_len,
    int64_t now_utc_s
);
bool flightdeck_session_notices_update_context_json(
    FlightDeckSession *session,
    const char *context_json
);
FlightDeckByteBuffer flightdeck_session_notices_plan_sync_json(
    FlightDeckSession *session,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_ingest_tfr_index_json(
    FlightDeckSession *session,
    const char *index_json,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_ingest_tfr_details_json(
    FlightDeckSession *session,
    const char *details_json,
    int64_t now_utc_s
);
void flightdeck_session_notices_ingest_tfr_error(
    FlightDeckSession *session,
    uint16_t status_code,
    bool has_retry_after,
    int64_t retry_after_s,
    const char *reason_utf8,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_ingest_nms_json(
    FlightDeckSession *session,
    const char *source_id,
    const char *scope_key,
    const char *envelope_json,
    const char *etag_utf8,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_ingest_nms_not_modified(
    FlightDeckSession *session,
    const char *source_id,
    const char *scope_key,
    const char *etag_utf8,
    const char *cursor_utc_utf8,
    int64_t now_utc_s
);
void flightdeck_session_notices_ingest_nms_error(
    FlightDeckSession *session,
    const char *source_id,
    const char *scope_key,
    uint16_t status_code,
    bool has_retry_after,
    int64_t retry_after_s,
    const char *reason_utf8,
    int64_t now_utc_s
);
void flightdeck_session_notices_clear_backoff(
    FlightDeckSession *session,
    const char *source_id
);
FlightDeckByteBuffer flightdeck_session_notices_ingest_briefing_json(
    FlightDeckSession *session,
    const char *entry_json,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_advance_time_json(
    FlightDeckSession *session,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_status_json(
    const FlightDeckSession *session,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_tfr_overlay_json(
    const FlightDeckSession *session,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_hazards_geojson(
    const FlightDeckSession *session,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_hits_json(
    const FlightDeckSession *session,
    int64_t now_utc_s,
    double lat_deg,
    double lon_deg
);
FlightDeckByteBuffer flightdeck_session_notices_facility_json(
    const FlightDeckSession *session,
    const char *facility_code_utf8,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_notices_briefing_badges_json(
    const FlightDeckSession *session,
    const char *briefing_id_utf8,
    int64_t now_utc_s
);

bool flightdeck_session_open_user_store(
    FlightDeckSession *session,
    const char *path_utf8
);
FlightDeckByteBuffer flightdeck_session_user_local_state_get(
    const FlightDeckSession *session,
    const char *namespace_utf8,
    const char *key_utf8
);
bool flightdeck_session_user_local_state_put(
    const FlightDeckSession *session,
    const char *namespace_utf8,
    const char *key_utf8,
    const uint8_t *data,
    size_t len
);
FlightDeckByteBuffer flightdeck_session_sync_build_push_json(
    const FlightDeckSession *session,
    const char *user_id_utf8,
    const char *doc_id_utf8
);
FlightDeckByteBuffer flightdeck_session_sync_apply_pull_json(
    const FlightDeckSession *session,
    const char *user_id_utf8,
    const char *pull_json_utf8
);

bool flightdeck_session_doc_sync_set_key(
    FlightDeckSession *session,
    const uint8_t *key_ptr,
    size_t key_len
);
void flightdeck_session_doc_sync_clear_key(FlightDeckSession *session);
void flightdeck_session_doc_sync_mark_dirty(
    FlightDeckSession *session,
    const char *doc_id_utf8,
    int64_t now_utc_s
);
void flightdeck_session_doc_sync_notify_foreground(FlightDeckSession *session);
FlightDeckByteBuffer flightdeck_session_doc_sync_plan_json(
    FlightDeckSession *session,
    const char *user_id_utf8,
    int64_t now_utc_s,
    bool auth_ok,
    bool online
);
FlightDeckByteBuffer flightdeck_session_doc_sync_build_push_json(
    const FlightDeckSession *session,
    const char *user_id_utf8,
    const char *doc_id_utf8,
    const char *mode_utf8,
    bool include_compact_snapshot
);
FlightDeckByteBuffer flightdeck_session_doc_sync_apply_response_json(
    FlightDeckSession *session,
    const char *user_id_utf8,
    const char *doc_id_utf8,
    const char *mode_utf8,
    uint16_t http_status,
    const char *body_utf8,
    const char *etag_utf8,
    int64_t retry_after_s,
    int64_t now_utc_s
);
FlightDeckByteBuffer flightdeck_session_doc_sync_status_json(
    const FlightDeckSession *session
);
bool flightdeck_doc_sync_prf_salt(
    const char *user_id_utf8,
    uint8_t *out_32_bytes
);
FlightDeckByteBuffer flightdeck_doc_sync_wrap_smk_json(
    const uint8_t *smk_ptr,
    size_t smk_len,
    const uint8_t *prf_secret_ptr,
    size_t prf_secret_len,
    const uint8_t *prf_salt_ptr,
    size_t prf_salt_len,
    const char *user_id_utf8,
    const char *credential_id_utf8
);
bool flightdeck_doc_sync_unwrap_smk(
    const char *wrapped_smk_b64_utf8,
    const uint8_t *prf_secret_ptr,
    size_t prf_secret_len,
    const char *user_id_utf8,
    const char *credential_id_utf8,
    const char *expected_key_id_utf8,
    uint8_t *out_32_bytes
);

bool flightdeck_session_cockpit_feed_configure(
    FlightDeckSession *session,
    uint64_t sender_id,
    const char *user_id_utf8,
    bool enabled
);
void flightdeck_session_cockpit_feed_set_nonce_epoch(
    FlightDeckSession *session,
    uint32_t epoch
);
bool flightdeck_session_cockpit_feed_set_key(
    FlightDeckSession *session,
    const uint8_t *key_ptr,
    size_t key_len
);
void flightdeck_session_cockpit_feed_clear_key(FlightDeckSession *session);
void flightdeck_session_cockpit_feed_note_panel_rx(
    FlightDeckSession *session,
    uint64_t now_mono_us
);
void flightdeck_session_cockpit_feed_set_render_mono_us(
    FlightDeckSession *session,
    uint64_t now_mono_us
);
size_t flightdeck_session_cockpit_feed_encode_state(
    FlightDeckSession *session,
    uint64_t now_mono_us,
    uint8_t *out_buf,
    size_t out_cap
);
FlightDeckByteBuffer flightdeck_session_cockpit_feed_encode_traffic(
    FlightDeckSession *session,
    uint64_t now_mono_us
);
uint8_t flightdeck_session_cockpit_feed_ingest_datagram(
    FlightDeckSession *session,
    const uint8_t *data_ptr,
    size_t data_len,
    uint64_t now_mono_us,
    uint64_t now_ms
);
FlightDeckByteBuffer flightdeck_session_cockpit_feed_status_json(
    const FlightDeckSession *session,
    uint64_t now_ms
);
FlightDeckByteBuffer flightdeck_cockpit_feed_uid_hash_hex(
    const char *user_id_utf8
);

bool flightdeck_build_is_staging(void);

#ifdef __cplusplus
}
#endif

#endif /* FLIGHTDECK_FFI_H */
