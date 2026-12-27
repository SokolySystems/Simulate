//! Hangar livery selection, external livery/variant pack import, and 3D turntable livery sync.

use sim_core::ControlInputs;
use tracing::{info, warn};

use super::super::FlightApp;
use crate::esc_menu::catalog::HangarModel;
use crate::esc_menu::view::HangarStatus;

impl FlightApp {
    /// The liveries of the airframe highlighted in the Hangar tab, and the avionics of all.
    pub(super) fn hangar_status(&self) -> HangarStatus {
        let avionics_of = |aircraft_id: &str| self.flight.avionics_name(aircraft_id);
        let avionics = self.catalog.vehicles.iter().map(|vehicle| {
            let name = vehicle.aircraft_id.as_deref().and_then(avionics_of);
            name.map(str::to_owned)
        });
        let everywhere = HangarStatus {
            avionics: avionics.collect(),
            missing: self.desk.missing_aircraft().to_vec(),
            ..HangarStatus::default()
        };
        let Some(aircraft_id) = self
            .catalog
            .vehicles
            .get(self.esc_menu.vehicle())
            .and_then(|v| v.aircraft_id.as_deref())
        else {
            return everywhere;
        };
        let session = self.flight.liveries();
        let chips: Vec<(String, String)> = session
            .liveries_for(aircraft_id)
            .into_iter()
            .map(|l| (l.tail_code, l.name))
            .collect();
        let active = session.active_livery(aircraft_id);
        let active_idx = active.map(|(idx, _)| idx);
        #[cfg_attr(not(target_arch = "wasm32"), allow(unused_mut))]
        let mut active_name = active.map(|(_, liv)| format!("{} ({})", liv.tail_code, liv.name));
        #[cfg(target_arch = "wasm32")]
        if let Some(model) = self
            .catalog
            .vehicles
            .get(self.esc_menu.vehicle())
            .map(|v| v.model)
            && let Some(pack_id) = crate::platform::WebHangarLoader::pack_for_model(model)
            && !sim_pack::is_runtime_pack_installed(pack_id)
        {
            active_name = Some(format!("Downloading {pack_id}.simpack..."));
        }
        HangarStatus {
            liveries: chips,
            livery_index: active_idx,
            livery_name: active_name,
            ..everywhere
        }
    }

    /// Hydrates any newly downloaded `.simpack` archives and completes deferred launches.
    #[cfg(target_arch = "wasm32")]
    pub(in crate::app) fn poll_web_hangar(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
    ) {
        let ready = self.web_hangar.drain_ready();
        if ready.is_empty() {
            return;
        }
        for pack_id in ready {
            if matches!(pack_id.as_str(), "c172p" | "x500" | "longitude")
                && let Err(err) = self.flight.liveries_mut().hydrate_runtime_pack(&pack_id)
            {
                warn!(pack_id = %pack_id, error = %err, "hydrating lazy hangar pack failed");
            }
        }
        if let Some(pending_idx) = self.web_hangar.take_pending_launch() {
            let _ = self.apply_vehicle(event_loop, pending_idx, None);
        }
    }

    /// Renders the Hangar turntable with any selected or imported per-tail OpenUSD livery.
    pub(super) fn render_hangar_preview(
        &mut self,
        hangar_model: Option<([u32; 2], HangarModel)>,
        live: ControlInputs,
        elapsed_s: f64,
    ) {
        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        #[cfg(target_arch = "wasm32")]
        if let Some((_, model)) = hangar_model
            && let Some(pack_id) = crate::platform::WebHangarLoader::pack_for_model(model)
            && self.web_hangar.ensure_pack(pack_id) != crate::platform::PackFetchState::Ready
        {
            if let Some(hangar) = self.hangar.as_mut() {
                hangar.hide();
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(id) = self
            .catalog
            .vehicles
            .get(self.esc_menu.vehicle())
            .and_then(|v| v.aircraft_id.as_deref())
            .map(str::to_owned)
            && self
                .flight
                .liveries_mut()
                .ensure_external_loaded(&id)
                .unwrap_or(false)
        {
            self.catalog
                .sync_external_vehicles(self.flight.liveries().externals());
        }
        let aircraft_id = self
            .catalog
            .vehicles
            .get(self.esc_menu.vehicle())
            .and_then(|v| v.aircraft_id.as_deref());
        let custom = aircraft_id
            .and_then(|id| self.flight.liveries().active_usd_override(id))
            .map(|((_, liv_id, generation), asset)| ((liv_id, generation), asset));
        if hangar_model.is_none() {
            if self.handheld {
                self.hangar = None;
            } else if let Some(hangar) = self.hangar.as_mut() {
                hangar.hide();
            }
            return;
        }
        if self.hangar.is_none() {
            self.hangar = crate::hangar::HangarRig::new(renderer.device())
                .inspect_err(|err| warn!(error = %err, "hangar preview unavailable"))
                .ok();
        }
        if let (Some(hangar), Some((size, model))) = (self.hangar.as_mut(), hangar_model) {
            hangar.hide();
            if let Err(err) = hangar.render_with_livery(
                renderer.device(),
                renderer.queue(),
                model,
                custom,
                size,
                live,
                elapsed_s,
            ) {
                warn!(error = %err, "hangar preview unavailable");
            }
        }
    }

    /// Selects livery `index` on the currently highlighted Hangar airframe.
    pub(super) fn select_hangar_livery(&mut self, index: usize) {
        let Some(aircraft_id) = self
            .catalog
            .vehicles
            .get(self.esc_menu.vehicle())
            .and_then(|v| v.aircraft_id.as_deref())
        else {
            return;
        };
        match self
            .flight
            .liveries_mut()
            .select_livery_index(aircraft_id, index)
        {
            Ok(liv) => info!(
                aircraft_id,
                tail = %liv.tail_code,
                name = %liv.name,
                "selected aircraft livery"
            ),
            Err(err) => warn!(aircraft_id, index, error = %err, "selecting livery failed"),
        }
    }

    /// Imports an external livery or variant pack configured in the environment (native) or
    /// pasted via a JSON prompt (`wasm32`).
    pub(super) fn import_hangar_livery(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let before = self.flight.liveries().revision();
            self.flight.liveries_mut().apply_environment_imports();
            self.catalog
                .sync_external_vehicles(self.flight.liveries().externals());
            if self.flight.liveries().revision() == before {
                info!(
                    livery_env = crate::livery_session::ENV_IMPORT_LIVERY,
                    variant_env = crate::livery_session::ENV_IMPORT_VARIANT,
                    "set SIMULATE_IMPORT_LIVERY or SIMULATE_IMPORT_VARIANT to import external packs"
                );
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let aircraft_id = self
                .catalog
                .vehicles
                .get(self.esc_menu.vehicle())
                .and_then(|v| v.aircraft_id.as_deref());
            let Some(json) = web_sys::window()
                .and_then(|w| {
                    w.prompt_with_message("Paste external LiverySpec or NpcFleet JSON:")
                        .ok()
                        .flatten()
                })
                .filter(|s| !s.trim().is_empty())
            else {
                return;
            };
            if json.contains("\"spawns\"") || json.contains("\"npcs\"") {
                match self.flight.load_npc_script_bytes(json.as_bytes()) {
                    Ok(count) => info!(count, "loaded browser NPC fleet script"),
                    Err(err) => warn!(error = %err, "browser NPC script import failed"),
                }
                return;
            }
            match self
                .flight
                .liveries_mut()
                .import_livery_bytes(aircraft_id, json.as_bytes(), None)
            {
                Ok((id, liv)) => info!(
                    aircraft_id = %id,
                    tail = %liv.tail_code,
                    "imported external browser livery"
                ),
                Err(err) => warn!(error = %err, "browser livery import failed"),
            }
        }
    }

    /// Spawns the currently previewed Hangar airframe onto an apron stand as a ground NPC.
    pub(super) fn spawn_selected_ground_npc(&mut self) {
        let Some(vehicle) = self.catalog.vehicles.get(self.esc_menu.vehicle()) else {
            return;
        };
        let fallback_id = match vehicle.model {
            HangarModel::C172 => "c172s",
            HangarModel::C172p => "c172p",
            HangarModel::P38g => "p38g",
            HangarModel::Wp3d => "wp3d",
            HangarModel::Longitude => "longitude",
            HangarModel::X500 => "x500",
            HangarModel::LunarLander => "lunar_lander",
            HangarModel::Raketa => "raketa",
            HangarModel::FixedWingUav => "fixed_wing_uav",
            HangarModel::External(_) => "",
        };
        let aircraft_id = vehicle
            .aircraft_id
            .as_deref()
            .unwrap_or(fallback_id)
            .to_owned();
        if aircraft_id.is_empty() {
            return;
        }
        let livery_id = self
            .flight
            .liveries()
            .active_livery(&aircraft_id)
            .map(|(_, liv)| liv.id.clone());
        match self
            .flight
            .spawn_ground_npc(&aircraft_id, livery_id.as_deref())
        {
            Ok(true) => info!(
                aircraft_id,
                ?livery_id,
                count = self.flight.npc_count(),
                "spawned ground NPC on apron"
            ),
            Ok(false) => warn!(
                aircraft_id,
                "no OpenUSD model available to spawn ground NPC"
            ),
            Err(err) => warn!(aircraft_id, error = %err, "spawning ground NPC failed"),
        }
    }

    /// Clears all non-player aircraft spawned via the Hangar UI or scripts.
    pub(super) fn clear_hangar_npcs(&mut self) {
        self.flight.clear_npcs();
        info!("cleared all spawned NPCs");
    }
}
