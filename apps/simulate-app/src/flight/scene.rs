//! A desktop ground scene promotes one parked aircraft to free flight.
//! The others use the normal NPC cache, surface and traffic renderer.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::Deserialize;
use sim_geo::{Geodetic, ecef_to_geodetic, egm96_undulation_m};
use sim_scenario::OperatorViewportMode;
use tracing::info;

use super::Flight;
use super::manual::heading_rad;
use super::mode::FreeSpawn;
use crate::error::AppSimError;
use crate::npc_fleet::{NpcFleet, NpcModeSpec, NpcSpawnSpec};
use crate::vehicles::FreeFlightVehicle;

#[cfg(test)]
mod tests;

/// Parsed native scene request. With no scene flags the usual startup path is unchanged.
#[derive(Debug)]
pub(crate) struct SceneRequest {
    path: PathBuf,
    player: Option<String>,
    /// Resolve the flight and traffic, then exit before creating a window.
    pub(crate) check: bool,
}

impl SceneRequest {
    /// Handles both separated and equals forms. A dangling selector must never launch the default flight.
    pub(crate) fn parse(
        args: impl IntoIterator<Item = String>,
    ) -> Result<Option<Self>, AppSimError> {
        let mut args = args.into_iter();
        let mut path = None;
        let mut player = None;
        let mut check = false;
        let mut demo = false;
        while let Some(arg) = args.next() {
            let (flag, inline) = arg
                .split_once('=')
                .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
            let target = match flag {
                "--scene" => &mut path,
                "--player" => &mut player,
                "--check-scene" if inline.is_none() => {
                    check = true;
                    continue;
                }
                "--check-scene" => return Err(invalid("--check-scene takes no value")),
                "--demo" => {
                    demo = true;
                    continue;
                }
                _ => continue,
            };
            let value = inline
                .map(str::to_owned)
                .or_else(|| args.next())
                .filter(|v| !v.trim().is_empty() && !v.starts_with("--"))
                .ok_or_else(|| invalid(format!("missing value for {flag}")))?;
            if target.replace(value).is_some() {
                return Err(invalid(format!("duplicate {flag}")));
            }
        }
        match path {
            None if player.is_some() || check => {
                Err(invalid("--player and --check-scene require --scene FILE"))
            }
            None => Ok(None),
            Some(_) if demo => Err(invalid("--demo and --scene specify conflicting starts")),
            Some(path) => Ok(Some(Self {
                path: path.into(),
                player,
                check,
            })),
        }
    }

    /// Read and validate the whole fleet before exposing an interactive flight.
    pub(crate) fn load_into(
        &self,
        flight: Flight,
    ) -> Result<(Flight, OperatorViewportMode), AppSimError> {
        let bytes = std::fs::read(&self.path).map_err(|source| AppSimError::SceneRead {
            path: self.path.clone(),
            source,
        })?;
        info!(file=%self.path.display(), "loading ground scene");
        let scene = Scene::parse(&bytes, self.player.as_deref())?;
        let id = scene.player_id.clone();
        let (flight, view) = scene.start(flight)?;
        if self.check {
            write_check(id.as_deref(), &flight, view)?;
        }
        Ok((flight, view))
    }
}

fn write_check(
    player: Option<&str>,
    flight: &Flight,
    view: OperatorViewportMode,
) -> Result<(), AppSimError> {
    use serde_json::json;
    use std::io::Write;
    let state = flight.vehicle_state();
    let pos = ecef_to_geodetic(state.position_ecef);
    let aircraft = flight
        .free_vehicle()
        .and_then(|vehicle| flight.vehicle_aircraft_id(vehicle));
    let livery = aircraft.and_then(|id| flight.liveries().active_livery_id(id));
    let count = flight
        .active_ownship_livery_override()
        .map(|(_, model)| model.triangle_count());
    let npcs = flight.evaluate_npcs(Geodetic::from_degrees(pos.lat_deg(), pos.lon_deg(), 0.));
    let traffic = flight
        .npc_fleet
        .spawn_ids()
        .zip(&npcs)
        .map(|(id, npc)| {
            json!({
                "id": id,
                "aircraft_id": npc.model_key.0,
                "livery_id": npc.model_key.1,
                "lat_deg": npc.placement.position.latitude,
                "lon_deg": npc.placement.position.longitude,
                "heading_deg": npc.heading_rad.to_degrees(),
                "triangles": npc.asset.triangle_count()
            })
        })
        .collect::<Vec<_>>();
    let output = json!({
        "player_id": player,
        "aircraft_id": aircraft,
        "livery_id": livery,
        "lat_deg": pos.lat_deg(),
        "lon_deg": pos.lon_deg(),
        "heading_deg": heading_rad(&state).to_degrees().rem_euclid(360.),
        "ground": flight.spawned_on_ground(),
        "override_triangles": count,
        "view": format!("{view:?}"),
        "traffic": traffic
    });
    writeln!(std::io::stdout().lock(), "{output}").map_err(AppSimError::SceneOutput)
}

fn invalid(detail: impl Into<String>) -> AppSimError {
    AppSimError::NpcScript {
        detail: detail.into(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    schema_version: u32,
    #[serde(default)]
    player_id: Option<String>,
    #[serde(default)]
    view: StartView,
    spawns: Vec<Aircraft>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum StartView {
    #[default]
    Chase,
    Cockpit,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Aircraft {
    id: String,
    aircraft_id: String,
    livery_id: Option<String>,
    mode: Stand,
    callsign: Option<String>,
    #[serde(default)]
    transponder: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stand {
    kind: String,
    lat_deg: f64,
    lon_deg: f64,
    heading_deg: f64,
    #[serde(default)]
    props_idle: bool,
}

impl Scene {
    fn parse(bytes: &[u8], player: Option<&str>) -> Result<Self, AppSimError> {
        let mut scene: Self = serde_json::from_slice(bytes).map_err(AppSimError::SceneJson)?;
        if scene.schema_version != 1 {
            return Err(invalid("ground scene requires schema_version 1"));
        }
        let mut ids = HashSet::new();
        for a in &scene.spawns {
            let m = &a.mode;
            if a.id.trim().is_empty() || !ids.insert(a.id.as_str()) {
                return Err(invalid(format!("empty or duplicate scene id {:?}", a.id)));
            }
            if m.kind != "parked_geodetic"
                || !(-90.0..=90.0).contains(&m.lat_deg)
                || !(-180.0..=180.0).contains(&m.lon_deg)
                || !(0.0..360.0).contains(&m.heading_deg)
            {
                return Err(invalid(format!(
                    "invalid parked_geodetic location or heading for {:?}",
                    a.id
                )));
            }
        }
        if let Some(id) = player {
            scene.player_id = Some(id.to_owned());
        }
        let id = scene
            .player_id
            .as_deref()
            .ok_or_else(|| invalid("set player_id or pass --player ID"))?;
        if !ids.contains(id) {
            return Err(invalid(format!("unknown player id {id:?}")));
        }
        Ok(scene)
    }

    fn start(self, mut flight: Flight) -> Result<(Flight, OperatorViewportMode), AppSimError> {
        let mut aircraft = self.spawns;
        let index = aircraft
            .iter()
            .position(|a| Some(&a.id) == self.player_id.as_ref())
            .ok_or_else(|| invalid("missing player"))?;
        let mut player = aircraft.remove(index);
        player.resolve_livery(&flight)?;
        let anchor = Geodetic::from_degrees(player.mode.lat_deg, player.mode.lon_deg, 0.);
        let mut fleet = NpcFleet::at_stand(anchor);
        for mut a in aircraft {
            a.resolve_livery(&flight)?;
            fleet.add_parked(flight.liveries_mut(), a.traffic())?;
        }
        player.take_control(&mut flight)?;
        flight.npc_fleet = fleet;
        let pos = ecef_to_geodetic(flight.vehicle_state().position_ecef);
        let heading = heading_rad(&flight.vehicle_state())
            .to_degrees()
            .rem_euclid(360.0);
        let npcs = flight.evaluate_npcs(Geodetic::from_degrees(pos.lat_deg(), pos.lon_deg(), 0.0));
        if npcs.len() != flight.npc_count() {
            return Err(invalid("ground scene traffic failed to resolve"));
        }
        info!(player=%player.id, aircraft=%player.aircraft_id, livery=?player.livery_id,
            lat_deg=pos.lat_deg(), lon_deg=pos.lon_deg(), heading_deg=heading, npcs=npcs.len(), "scene ready");
        for npc in npcs {
            info!(model=?npc.model_key, position=?npc.placement.position,
                heading_deg=npc.heading_rad.to_degrees(), "scene traffic");
        }
        let view = match self.view {
            StartView::Cockpit => OperatorViewportMode::Cockpit,
            StartView::Chase => OperatorViewportMode::Chase,
        };
        Ok((flight, view))
    }
}

impl Aircraft {
    fn resolve_livery(&mut self, flight: &Flight) -> Result<(), AppSimError> {
        let variant = flight
            .liveries()
            .variant(&self.aircraft_id)
            .ok_or_else(|| {
                invalid(format!(
                    "{}: unknown aircraft {:?}",
                    self.id, self.aircraft_id
                ))
            })?;
        let id = self
            .livery_id
            .as_deref()
            .or_else(|| variant.default_livery_id());
        let livery = id
            .and_then(|i| variant.livery_catalog()?.livery(i))
            .ok_or_else(|| {
                invalid(format!(
                    "{}: unknown livery {id:?} for {}",
                    self.id, self.aircraft_id
                ))
            })?;
        self.aircraft_id.clone_from(&variant.id);
        self.livery_id = Some(livery.id.clone());
        Ok(())
    }

    fn take_control(&self, flight: &mut Flight) -> Result<(), AppSimError> {
        flight.preferred_vehicle = match self.aircraft_id.as_str() {
            "c172s" => FreeFlightVehicle::JsbsimC172,
            "c172p" => FreeFlightVehicle::JsbsimC172p,
            "p38g" => FreeFlightVehicle::JsbsimP38g,
            id => flight
                .liveries()
                .external_slot_by_id(id)
                .map(FreeFlightVehicle::External)
                .ok_or_else(|| invalid(format!("no interactive aircraft for {id:?}")))?,
        };
        if let Some(id) = &self.livery_id {
            flight.liveries_mut().select_livery(&self.aircraft_id, id)?;
        }
        let m = &self.mode;
        let mut spawn = Geodetic::from_degrees(m.lat_deg, m.lon_deg, 0.0);
        spawn.height_m = flight
            .surface
            .ellipsoidal_ground_m(&spawn)
            .unwrap_or_else(|| egm96_undulation_m(m.lat_deg.to_radians(), m.lon_deg.to_radians()));
        flight.respawn_free(FreeSpawn::Ground {
            spawn,
            heading_rad: m.heading_deg.to_radians(),
            cold: !m.props_idle,
        })
    }

    fn traffic(self) -> NpcSpawnSpec {
        NpcSpawnSpec {
            id: self.id,
            aircraft_id: self.aircraft_id,
            livery_id: self.livery_id,
            callsign: self.callsign,
            transponder: self.transponder,
            mode: NpcModeSpec::ParkedGeodetic {
                lat_deg: self.mode.lat_deg,
                lon_deg: self.mode.lon_deg,
                heading_deg: self.mode.heading_deg,
                props_idle: self.mode.props_idle,
            },
        }
    }
}
