//! Host-side native virtual panel TCP/UDP bridge connecting [`crate::flight::Flight`],
//! [`crate::cockpit_rig::CockpitRig`], and [`crate::efb_plan::EfbWorkspace`] to LAN EFB clients.

use std::net::SocketAddr;
use std::time::Instant;

use glam::DVec3;
use sim_flightdeck::connext::device::DeviceAuthMode;
use sim_flightdeck::gdl90::Gdl90ParticipantReport;
use sim_flightdeck::panel_bridge::{
    PanelBridgeConfig, PanelBridgeServer, PanelTelemetryFrame, decode_hex_seed_48,
    earth_mag_var_east_deg, participant_reports_from_surveillance,
};
use sim_geo::{BodyEllipsoid, Geodetic, LocalFrame, ecef_to_geodetic};
use sim_indicate::pressure_altitude_m;
use tracing::{info, warn};
use world::surveillance::{AddressNamespace, EmitterCategory};

use crate::cockpit_rig::CockpitRig;
use crate::efb_plan::EfbWorkspace;
use crate::esc_menu::catalog::HubCatalog;
use crate::flight::Flight;
use crate::vehicles::FreeFlightVehicle;

const KNOTS_PER_M_S: f64 = 1.943_844_492_440_6;
const FPM_PER_M_S: f64 = 60.0 / 0.3048;
const FEET_PER_M: f64 = 1.0 / 0.3048;
const SEED_ENV_VAR: &str = "SIMULATE_PANEL_AUTH_SEED_HEX";
const ENABLE_ENV_VAR: &str = "SIMULATE_PANEL_BRIDGE";
const FIXED_CHALLENGE: [u8; 16] = *b"SIMULATEPANELCXP";

#[derive(Clone, Debug)]
struct PanelCliOptions {
    config: PanelBridgeConfig,
    auto_engage_ap: bool,
}

impl PanelCliOptions {
    fn from_env_and_args() -> Option<Self> {
        let mut enabled = std::env::var(ENABLE_ENV_VAR)
            .ok()
            .is_none_or(|v| v.trim() != "0" && !v.trim().eq_ignore_ascii_case("false"));
        let mut config = PanelBridgeConfig::lan_default();
        let mut custom_gdl90 = Vec::new();
        let mut key_slot: u32 = 9;
        let mut seed_hex = std::env::var(SEED_ENV_VAR).ok();
        let mut auto_engage_ap = false;

        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--no-panel-bridge" => enabled = false,
                "--panel-bridge" => enabled = true,
                "--panel-tcp" => {
                    if let Some(raw) = args.next() {
                        match raw.parse::<SocketAddr>() {
                            Ok(addr) => {
                                enabled = true;
                                config.tcp_bind = Some(addr);
                                config.fallback_ephemeral_tcp = false;
                            }
                            Err(err) => warn!(raw, error = %err, "ignoring invalid --panel-tcp"),
                        }
                    }
                }
                "--gdl90-target" => {
                    if let Some(raw) = args.next() {
                        match raw.parse::<SocketAddr>() {
                            Ok(addr) => {
                                enabled = true;
                                custom_gdl90.push(addr);
                            }
                            Err(err) => warn!(raw, error = %err, "ignoring invalid --gdl90-target"),
                        }
                    }
                }
                "--panel-auth-seed-hex" => seed_hex = args.next(),
                "--panel-key-slot" => {
                    if let Some(raw) = args.next()
                        && let Ok(slot) = raw.parse::<u32>()
                    {
                        key_slot = slot;
                    }
                }
                "--panel-auto-ap" => auto_engage_ap = true,
                _ => {}
            }
        }

        if !enabled {
            return None;
        }
        if !custom_gdl90.is_empty() {
            config.gdl90_targets = custom_gdl90;
        }
        config.auth_mode = seed_hex.as_deref().and_then(decode_hex_seed_48).map_or(
            DeviceAuthMode::OpenSimulator,
            |seed| DeviceAuthMode::SharedSeed {
                key_slot,
                digest_seed: seed,
                challenge: FIXED_CHALLENGE,
            },
        );
        Some(Self {
            config,
            auto_engage_ap,
        })
    }
}

/// Manages the zero-setup LAN virtual panel bridge alongside [`super::FlightApp`].
pub(super) struct AppPanelBridge {
    server: PanelBridgeServer,
    auto_engage_ap: bool,
    started_at: Instant,
    last_client_count: usize,
}

impl AppPanelBridge {
    /// Initializes the LAN panel bridge unless disabled via `--no-panel-bridge` or
    /// `SIMULATE_PANEL_BRIDGE=0`.
    pub(super) fn from_cli_if_enabled() -> Option<Self> {
        let opts = PanelCliOptions::from_env_and_args()?;
        match PanelBridgeServer::bind(opts.config.clone()) {
            Ok(server) => {
                info!(
                    tcp = ?server.local_tcp_addr(),
                    gdl90_targets = ?opts.config.gdl90_targets,
                    discovery_targets = ?opts.config.discovery_targets,
                    auto_ap = opts.auto_engage_ap,
                    "virtual avionics panel bridge listening"
                );
                Some(Self {
                    server,
                    auto_engage_ap: opts.auto_engage_ap,
                    started_at: Instant::now(),
                    last_client_count: 0,
                })
            }
            Err(err) => {
                warn!(error = %err, "failed to bind virtual avionics panel bridge");
                None
            }
        }
    }

    /// Publishes current simulation telemetry + unified surveillance traffic and ingests any
    /// inbound `FPN/RI` flight-plan updates from connected EFBs into `workspace`.
    pub(super) fn sync_frame(
        &mut self,
        flight: &Flight,
        cockpit_rig: Option<&CockpitRig>,
        workspace: &mut EfbWorkspace,
        catalog: &HubCatalog,
    ) -> bool {
        if flight.world().body() != BodyEllipsoid::WGS84 {
            return false;
        }
        self.server
            .set_vehicle_label(vehicle_beacon_label(flight.preferred_vehicle()));
        let frame = build_telemetry_frame(flight, cockpit_rig, workspace);
        let now_ms = self.started_at.elapsed().as_millis() as u64;
        let adopted = self.server.step(now_ms, &frame);
        let count = self.server.client_count();
        if count != self.last_client_count {
            self.last_client_count = count;
            workspace.status_banner = if count > 0 {
                format!("EFB PANEL CONNECTED ({count} CLIENT(S))")
            } else {
                "EFB PANEL LISTENING ON LAN".to_owned()
            };
        }
        let Some(waypoints) = adopted else {
            return false;
        };
        workspace.apply_panel_route(&waypoints, catalog, self.auto_engage_ap)
    }
}

fn vehicle_beacon_label(vehicle: FreeFlightVehicle) -> &'static str {
    match vehicle {
        FreeFlightVehicle::JsbsimC172 => "C-172S",
        FreeFlightVehicle::JsbsimC172p => "C-172P",
        FreeFlightVehicle::JsbsimP38g => "P-38G",
        FreeFlightVehicle::AviateX500Direct => "X500",
        FreeFlightVehicle::AviateFixedWingDirect | FreeFlightVehicle::C172Mission => "C-172S Chain",
        FreeFlightVehicle::Kinematic => "Kinematic",
        FreeFlightVehicle::External(_) => "Plugin",
    }
}

fn build_telemetry_frame(
    flight: &Flight,
    cockpit_rig: Option<&CockpitRig>,
    workspace: &EfbWorkspace,
) -> PanelTelemetryFrame {
    let sensed = flight.onboard_sensors();
    let state = &sensed.estimated_vehicle;
    let geo = ecef_to_geodetic(state.position_ecef);
    let local = LocalFrame::at(&geo);
    let enu_v = local.ecef_to_enu_vector(state.velocity_ecef);
    let speed_h_mps = enu_v.x.hypot(enu_v.y);
    let (track_deg, hdg_mag_deg, pitch_deg, roll_deg, mag_var_east_deg) =
        attitude_and_track(state, &local, &geo, enu_v, speed_h_mps);

    let alt_msl_m = geo.height_m
        - flight
            .world_surface()
            .geoid_undulation_m(geo.lat_rad, geo.lon_rad);
    let pressure_altitude_ft = sensed
        .air_data
        .as_ref()
        .and_then(|r| r.value.static_pressure_pa.and_then(pressure_altitude_m))
        .unwrap_or(alt_msl_m)
        * FEET_PER_M;
    let indicated_airspeed_kt = sensed
        .air_data
        .as_ref()
        .map(|r| r.value.indicated_airspeed_m_s() * KNOTS_PER_M_S);
    let true_airspeed_kt = sensed
        .air_data
        .as_ref()
        .map(|r| r.value.true_airspeed_m_s * KNOTS_PER_M_S);
    let utc_seconds = flight
        .sim_epoch()
        .utc_at(flight.now())
        .map_or(0, |utc| (utc.unix_seconds().rem_euclid(86_400.0)) as u32);
    let airborne = flight
        .display_ground_height_m()
        .map_or(speed_h_mps > 15.0, |ground_m| geo.height_m - ground_m > 3.0);

    let (exported, active_leg_index) = workspace.export_panel_route();
    let traffic = cockpit_rig.map_or_else(
        || build_npc_traffic(flight, geo),
        |rig| participant_reports_from_surveillance(rig.supervisor().belief_surveillance()),
    );

    PanelTelemetryFrame {
        latitude_deg: geo.lat_deg(),
        longitude_deg: geo.lon_deg(),
        altitude_msl_m: alt_msl_m,
        pressure_altitude_ft,
        ground_speed_kt: speed_h_mps * KNOTS_PER_M_S,
        ground_track_true_deg: track_deg,
        vertical_speed_fpm: enu_v.z * FPM_PER_M_S,
        indicated_airspeed_kt,
        true_airspeed_kt,
        heading_mag_deg: hdg_mag_deg,
        pitch_deg,
        roll_deg,
        mag_var_east_deg,
        airborne,
        utc_seconds,
        traffic,
        route: exported.waypoints,
        active_leg_index,
    }
}

fn attitude_and_track(
    state: &sim_core::VehicleState,
    local: &LocalFrame,
    geo: &Geodetic,
    enu_v: DVec3,
    speed_h_mps: f64,
) -> (f64, f64, f64, f64, f64) {
    let nose = state.attitude * DVec3::X;
    let right = state.attitude * DVec3::Y;
    let hdg_true_deg = nose
        .dot(local.east())
        .atan2(nose.dot(local.north()))
        .to_degrees()
        .rem_euclid(360.0);
    let track_deg = if speed_h_mps > 1.5 {
        enu_v.x.atan2(enu_v.y).to_degrees().rem_euclid(360.0)
    } else {
        hdg_true_deg
    };
    let pitch_deg = state
        .forward_ecef()
        .dot(local.up())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees();
    let roll_deg = (-right.dot(local.up()))
        .atan2(-state.down_ecef().dot(local.up()))
        .to_degrees();
    let mag_var_east_deg = earth_mag_var_east_deg(geo.lat_deg(), geo.lon_deg(), geo.height_m);
    let hdg_mag_deg = (hdg_true_deg - mag_var_east_deg).rem_euclid(360.0);
    (
        track_deg,
        hdg_mag_deg,
        pitch_deg,
        roll_deg,
        mag_var_east_deg,
    )
}

fn build_npc_traffic(flight: &Flight, ownship_geo: Geodetic) -> Vec<Gdl90ParticipantReport> {
    flight
        .evaluate_npcs(ownship_geo)
        .into_iter()
        .enumerate()
        .filter(|(_, npc)| npc.transponder)
        .map(|(idx, npc)| {
            let [vn, ve, vd] = npc.velocity_ned_mps;
            Gdl90ParticipantReport {
                namespace: AddressNamespace::Icao,
                address: 0x00FE_0000_u32.wrapping_add(idx as u32),
                latitude_deg: npc.placement.position.latitude,
                longitude_deg: npc.placement.position.longitude,
                pressure_altitude_ft: Some(
                    (npc.placement.altitude_meters * FEET_PER_M).round() as i32
                ),
                track_or_heading_deg: Some(npc.heading_rad.to_degrees().rem_euclid(360.0)),
                horizontal_speed_kt: Some(vn.hypot(ve) * KNOTS_PER_M_S),
                vertical_speed_fpm: Some(-vd * FPM_PER_M_S),
                airborne: npc.ground_height_msl_m.is_none(),
                nic: 9,
                nac_p: 9,
                emitter_category: Some(EmitterCategory::LightAircraft),
                callsign: (!npc.callsign.trim().is_empty()).then(|| npc.callsign.trim().to_owned()),
                traffic_alert: false,
            }
        })
        .collect()
}
