//! Multi-source surveillance aggregation (`Internet ADS-B` + `GDL-90` + `Garmin Panel`), ownship
//! ADS-B shadow omission, CXP authentication configuration, and bidirectional `FPN/RP` / `FPN/RI`
//! flight-plan sync on [`super::FlightDeckSession`].

use super::FlightDeckSession;
use flightdeck_link::connext::auth::ConnextAuthConfig;
use flightdeck_link::connext::plan::{json_escape, parse_raw_fpn_body_json, parse_waypoints_json};
use flightdeck_link::error::FlightDeckError;
use flightdeck_link::internet_adsb::parse_internet_adsb_observations;
use flightdeck_link::telemetry::{ActiveRoute, OwnshipIdentity};
use flightdeck_link::traffic::ownship_icao::resolve_ownship_query;

impl FlightDeckSession {
    /// Resets per-connection Connext handshake, framing, and route state while keeping
    /// configured authorization credentials intact (must be called on `EASession`/TCP close or reopen).
    pub fn reset_connext(&mut self) {
        self.connext.reset();
        self.panel_route = ActiveRoute::default();
        self.panel_ownship = None;
    }

    /// Configures Garmin Connext (`com.garmin.connext`) challenge-response authorization material.
    /// Passing an empty `digest_seed` clears private authorization and leaves the session in observer mode.
    pub fn configure_connext_auth(
        &mut self,
        key_slot: u32,
        digest_seed: &[u8],
        authorization_blob: &[u8],
    ) {
        let Ok(seed48) = <[u8; 48]>::try_from(digest_seed) else {
            self.connext.set_auth_config(None);
            return;
        };
        self.connext.set_auth_config(Some(ConnextAuthConfig {
            key_slot,
            digest_seed: seed48,
            authorization_blob: authorization_blob.to_vec(),
        }));
    }

    /// Immediately emits the 26-byte control poll pair requesting the active route (`0x5002`) and
    /// active leg (`0x5010`) from a connected Garmin panel.
    #[must_use]
    pub fn request_panel_flight_plan(&self) -> Vec<Vec<u8>> {
        vec![self.connext.request_flight_plan()]
    }

    /// Encodes a JSON array of EFB waypoints (`[{"ident":"KEWR","lat":40.6925,"lon":-74.1687},...]`)
    /// into an outbound Garmin `FPN/RI:F:...` flight-plan write packet (`svc 0x50, src 0x01, sub 0x1000`).
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::ConnextRecord`] if `waypoints_json` is empty or has invalid coords.
    pub fn write_panel_flight_plan_json(
        &mut self,
        waypoints_json: &str,
    ) -> Result<Vec<Vec<u8>>, FlightDeckError> {
        if let Some(fpn_body) = parse_raw_fpn_body_json(waypoints_json) {
            let record = self.connext.write_raw_fpn_body(&fpn_body)?;
            return Ok(vec![record]);
        }
        let wps = parse_waypoints_json(waypoints_json)?;
        let record = self.connext.write_flight_plan(&wps)?;
        Ok(vec![record])
    }

    /// Ingests a community/internet ADS-B `readsb` v2 JSON payload (`adsb.lol`, `airplanes.live`)
    /// into `world::surveillance` (`DeliveryPath::NetworkProvider`) on `WGS-84` Earth, returning the
    /// number of observations accepted.
    pub fn ingest_internet_adsb_json(&mut self, json_bytes: &[u8], now_ms: u64) -> u32 {
        if !self.planet.is_earth_wgs84() {
            return 0;
        }
        let observations =
            parse_internet_adsb_observations(json_bytes, self.internet_adsb_epoch, now_ms);
        let mut accepted = 0u32;
        for obs in observations {
            if self.traffic.ingest_observation(obs).is_ok() {
                accepted = accepted.wrapping_add(1);
                self.internet_adsb_records = self.internet_adsb_records.wrapping_add(1);
            }
        }
        accepted
    }

    /// Configures whether ownship's ADS-B shadow is omitted (`omit == true`) and sets an optional
    /// manual 6-hex ICAO24 (`"AD99B0"`) or US N-number (`"N9758H"`) override alongside automatic
    /// Garmin panel (`svc 0x30` slot 0) and GDL-90 (`0x0A`) ownship identities.
    pub fn set_ownship_adsb_filter(&mut self, omit: bool, manual_query: Option<&str>) {
        self.traffic.set_omit_ownship_adsb(omit);
        let trimmed = manual_query.unwrap_or("").trim();
        if trimmed.is_empty() {
            self.manual_ownship = None;
            return;
        }
        let (code_opt, cs_opt) = resolve_ownship_query(trimmed);
        if code_opt.is_some() || cs_opt.is_some() {
            self.manual_ownship = Some(OwnshipIdentity {
                mode_s_code: code_opt.unwrap_or(0),
                callsign: cs_opt,
            });
        } else {
            self.manual_ownship = None;
        }
    }

    /// Collects all active ownship identities in priority order (`Garmin Panel`, `GDL-90`, `Manual`).
    pub(super) fn active_ownship_identities(&self) -> Vec<OwnshipIdentity> {
        let mut out = Vec::with_capacity(3);
        if let Some(p) = &self.panel_ownship {
            out.push(p.clone());
        }
        if let Some(g) = &self.gdl90_ownship {
            out.push(g.clone());
        }
        if let Some(m) = &self.manual_ownship {
            out.push(m.clone());
        }
        out
    }

    /// Resolved primary ownship identity and its source label (`"Manual"`, `"Garmin Panel"`, `"GDL-90"`, `"Telemetry"`, `"None"`).
    #[must_use]
    pub fn resolved_ownship_identity(&self) -> (Option<OwnshipIdentity>, &'static str) {
        if let Some(m) = &self.manual_ownship {
            return (Some(m.clone()), "Manual");
        }
        if let Some(p) = &self.panel_ownship {
            return (Some(p.clone()), "Garmin Panel");
        }
        if let Some(g) = &self.gdl90_ownship {
            return (Some(g.clone()), "GDL-90");
        }
        if let Some(own) = &self.ownship.identity {
            return (Some(own.clone()), "Telemetry");
        }
        (None, "None")
    }

    /// Serializes current multi-source `world::surveillance` statistics, ownship ADS-B identity/omission
    /// state, and connected Garmin panel status + `FPN/RP` route into UTF-8 JSON for Swift UI synchronization.
    #[must_use]
    pub fn surveillance_and_panel_status_json(&self) -> String {
        let counts = self.traffic.last_counts();
        let (own_src, icao_hex, own_cs) = self.ownship_identity_fields();
        let fields = self.connext.device_fields();
        let (wps_json, active_leg_json, dep_tag_json, arr_tag_json, app_tag_json) =
            self.encode_panel_route_json();
        let fus = self.fusion.summary(self.last_render_ms);
        let stats = self.connext.stats();
        let ahrs_fmt = if stats.last_ahrs_format != 0 {
            format!("0x{:08X}", stats.last_ahrs_format)
        } else {
            String::new()
        };

        format!(
            "{{\"omit_ownship_adsb\":{},\"ownship_icao_hex\":\"{}\",\"ownship_callsign\":\"{}\",\
             \"ownship_source\":\"{}\",\"total_tracks\":{},\"visible_tracks\":{},\"ownship_phase\":\"{}\",\
             \"panel_tracks\":{},\"hardware_adsb_tracks\":{},\"internet_adsb_tracks\":{},\"simulated_tracks\":{},\
             \"omitted_ownship_tracks\":{},\"deduped_ghost_tracks\":{},\"multi_source_tracks\":{},\
             \"internet_adsb_records\":{},\"airmass_summary\":{},\
             \"panel_phase\":\"{}\",\"panel_authenticated\":{},\"panel_registration_sent\":{},\
             \"panel_connext_records\":{},\"panel_nmea_rx_count\":{},\"panel_ahrs_rx_count\":{},\
             \"panel_ahrs_format_hex\":\"{}\",\"panel_traffic_rx_count\":{},\
             \"panel_model\":\"{}\",\"panel_serial\":\"{}\",\"panel_firmware\":\"{}\",\
             \"panel_part\":\"{}\",\"panel_route_rx_count\":{},\"panel_active_leg_rx_count\":{},\
             \"panel_route_tx_count\":{},\"panel_last_fpn_raw\":\"{}\",\
             \"panel_last_tx_fpn_raw\":\"{}\",\"panel_departure_tag\":{},\"panel_arrival_tag\":{},\
             \"panel_approach_tag\":{},\"panel_waypoints\":[{}],\"panel_active_leg\":{},\
             \"nav_source\":\"{}\",\"attitude_source\":\"{}\",\"fusion_mode\":\"{}\",\
             \"mount_caged\":{},\"imu_active\":{},\"allow_device_gnss_fallback\":{},\
             \"external_sim_name\":\"{}\",\"external_sim_packets\":{}}}",
            self.traffic.omit_ownship_adsb(),
            json_escape(&icao_hex),
            json_escape(&own_cs),
            own_src,
            counts.total_tracks,
            counts.visible_tracks,
            counts.ownship_phase.as_str(),
            counts.panel_tracks,
            counts.hardware_adsb_tracks,
            counts.internet_adsb_tracks,
            counts.simulated_tracks,
            counts.omitted_ownship_tracks,
            counts.deduped_ghost_tracks,
            counts.multi_source_tracks,
            self.internet_adsb_records,
            self.airmass_summary_json(),
            self.connext.phase().as_str(),
            self.connext.authenticated(),
            self.connext.registration_sent(),
            stats.decoded_records,
            stats.nmea_rx_count,
            stats.ahrs_rx_count,
            ahrs_fmt,
            stats.traffic_rx_count,
            json_escape(fields.get(2).map_or("", String::as_str)),
            json_escape(fields.get(1).map_or("", String::as_str)),
            json_escape(fields.first().map_or("", String::as_str)),
            json_escape(fields.get(3).map_or("", String::as_str)),
            stats.route_rx_count,
            stats.active_leg_rx_count,
            stats.route_tx_count,
            json_escape(&stats.last_fpn_raw),
            json_escape(&stats.last_tx_fpn_raw),
            dep_tag_json,
            arr_tag_json,
            app_tag_json,
            wps_json,
            active_leg_json,
            fus.nav_source,
            fus.attitude_source,
            fus.mode.as_str(),
            fus.mount_caged,
            fus.imu_active,
            fus.allow_device_gnss_fallback,
            json_escape(self.external_sim_name.as_deref().unwrap_or("")),
            self.external_sim_packets
        )
    }

    fn ownship_identity_fields(&self) -> (&'static str, String, String) {
        let (own_id, own_src) = self.resolved_ownship_identity();
        let icao_hex = own_id
            .as_ref()
            .filter(|id| id.mode_s_code != 0)
            .map_or_else(String::new, |id| {
                format!("{:06X}", id.mode_s_code & 0x00FF_FFFF)
            });
        let own_cs = own_id
            .as_ref()
            .and_then(|id| id.callsign.as_deref())
            .unwrap_or("")
            .to_owned();
        (own_src, icao_hex, own_cs)
    }

    fn encode_panel_route_json(&self) -> (String, String, String, String, String) {
        let route_ref = if !self.panel_route.waypoints.is_empty()
            || self.panel_route.active_leg.is_some()
            || self.panel_route.direct_to.is_some()
        {
            &self.panel_route
        } else {
            &self.ownship.route
        };
        let mut wp_entries = Vec::with_capacity(route_ref.waypoints.len());
        for wp in &route_ref.waypoints {
            let alt_json = wp.altitude_constraint.as_deref().map_or_else(
                || "null".to_owned(),
                |alt| format!("\"{}\"", json_escape(alt)),
            );
            wp_entries.push(format!(
                "{{\"ident\":\"{}\",\"lat\":{:.6},\"lon\":{:.6},\"has_coords\":{},\"altitude_constraint\":{}}}",
                json_escape(&wp.ident),
                wp.latitude_deg,
                wp.longitude_deg,
                wp.has_coords,
                alt_json
            ));
        }
        let active_leg = if let Some((from, to)) = &route_ref.active_leg {
            format!(
                "{{\"from\":\"{}\",\"from_lat\":{:.6},\"from_lon\":{:.6},\"to\":\"{}\",\"to_lat\":{:.6},\"to_lon\":{:.6}}}",
                json_escape(&from.ident),
                from.latitude_deg,
                from.longitude_deg,
                json_escape(&to.ident),
                to.latitude_deg,
                to.longitude_deg
            )
        } else if let Some(to) = &route_ref.direct_to {
            format!(
                "{{\"from\":null,\"to\":\"{}\",\"to_lat\":{:.6},\"to_lon\":{:.6}}}",
                json_escape(&to.ident),
                to.latitude_deg,
                to.longitude_deg
            )
        } else {
            "null".to_owned()
        };
        let enc_opt = |opt: &Option<String>| -> String {
            opt.as_deref()
                .map_or_else(|| "null".to_owned(), |s| format!("\"{}\"", json_escape(s)))
        };
        (
            wp_entries.join(","),
            active_leg,
            enc_opt(&route_ref.departure_tag),
            enc_opt(&route_ref.arrival_tag),
            enc_opt(&route_ref.approach_tag),
        )
    }

    /// Ingests one UDP `:63093` simulator discovery datagram into the session's cross-platform registry.
    pub fn ingest_discovery_beacon(
        &mut self,
        datagram: &[u8],
        sender_addr: &str,
        now_ms: u64,
    ) -> bool {
        self.panel_discovery
            .ingest_beacon(datagram, sender_addr, now_ms)
            .is_some()
    }

    /// Prunes expired beacons at `now_ms` and returns all active discovered simulator endpoints.
    pub fn discovered_panels(
        &mut self,
        now_ms: u64,
    ) -> Vec<flightdeck_link::panel_discovery::DiscoveredPanelEndpoint> {
        self.panel_discovery.prune(now_ms);
        self.panel_discovery.endpoints()
    }

    /// Prunes expired beacons at `now_ms` and serializes active simulators as a compact JSON array.
    pub fn discovered_panels_json(&mut self, now_ms: u64) -> String {
        self.panel_discovery.prune(now_ms);
        self.panel_discovery.to_json()
    }

    /// Clears all discovered simulator endpoints from this session's registry.
    pub fn clear_discovered_panels(&mut self) {
        self.panel_discovery.clear();
    }
}
