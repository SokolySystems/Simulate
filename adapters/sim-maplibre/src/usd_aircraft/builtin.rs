//! The airframes embedded in the binary: their OpenUSD layers, the ambient occlusion baked
//! for them ahead of time, and the one composed copy of each that a process shares.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use openusd::ar::AssetBuffer;
// The Cessna layers are the packages' own bytes, so the binary carries each once.
use sim_pack::builtin_usd_layers as layer;

use super::{EmbeddedUsdResolver, UsdAircraftAsset, cabin_light, loader};
use crate::MapAdapterError;

#[cfg(test)]
mod tests;

/// The generic Cessna 172 airframe layer, under the name this module's users compose it by.
pub(super) use sim_pack::builtin_usd_layers::c172_usdc as embedded_c172_usdc;

/// Ambient occlusion of [`BuiltinAirframe::C172`], one value per vertex in bake order.
const C172_OCCLUSION: &[u8] = include_bytes!("builtin/data/c172.ao");
/// Ambient occlusion of [`BuiltinAirframe::N642sp`], laid out like [`C172_OCCLUSION`].
const N642SP_OCCLUSION: &[u8] = include_bytes!("builtin/data/n642sp.ao");
/// Ambient occlusion of [`BuiltinAirframe::DEcjb`], laid out like [`C172_OCCLUSION`].
#[cfg(not(feature = "web-lazy-hangar"))]
const D_ECJB_OCCLUSION: &[u8] = include_bytes!("builtin/data/d_ecjb.ao");
/// Daylight through the cabin windows of [`BuiltinAirframe::N642sp`].
const N642SP_CABIN_LIGHT: &[u8] = include_bytes!("builtin/data/n642sp.light");
/// Daylight through the cabin windows of [`BuiltinAirframe::DEcjb`].
#[cfg(not(feature = "web-lazy-hangar"))]
const D_ECJB_CABIN_LIGHT: &[u8] = include_bytes!("builtin/data/d_ecjb.light");

/// An airframe the app draws straight from the OpenUSD stage embedded in the binary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltinAirframe {
    /// The generic BSD-3-Clause Cessna 172 (`c172.usdc`) every traffic aircraft draws.
    C172,
    /// `N642SP`, the default Cessna 172S Skyhawk SP ownship tail.
    N642sp,
    /// The analogue 172S demonstrator with its own cockpit and light tables.
    N172sp,
    /// `D-ECJB`, Mathias Rust's 1987 Reims F172P, the default Cessna 172P ownship tail.
    DEcjb,
    /// The `Raketa` single-stage test rocket (`retro_rocket_v4.usd`).
    Raketa,
}

/// One built-in airframe as the process shares it.
struct Shared {
    asset: Option<Arc<UsdAircraftAsset>>,
    /// Times the stage was composed; more than one means the sharing is broken.
    compositions: u32,
}

/// A composed built-in is a pure function of the embedded layers, and composing one holds
/// a browser's only thread, so every consumer in the process (ownship, traffic, the
/// structural fit, a parked NPC) draws from one copy.
static SHARED: [Mutex<Shared>; BuiltinAirframe::ALL.len()] = [const {
    Mutex::new(Shared {
        asset: None,
        compositions: 0,
    })
}; BuiltinAirframe::ALL.len()];

type BuiltinStageLayers = (&'static str, Vec<(&'static str, Vec<u8>)>);

impl BuiltinAirframe {
    /// Every built-in airframe, in declaration order.
    pub const ALL: [Self; 5] = [
        Self::C172,
        Self::N642sp,
        Self::N172sp,
        Self::DEcjb,
        Self::Raketa,
    ];

    /// The stage's root layer and every layer it composes, by resolver name.
    fn layers(self) -> Result<BuiltinStageLayers, MapAdapterError> {
        let map_pack_err = |err: sim_pack::PackError| match err {
            sim_pack::PackError::AssetNotLoaded { pack_id } => {
                MapAdapterError::AssetNotLoaded { pack_id }
            }
            other => MapAdapterError::OpenUsd {
                detail: other.to_string(),
            },
        };
        Ok(match self {
            Self::C172 => (
                "c172.usdc",
                vec![("c172.usdc", embedded_c172_usdc().to_vec())],
            ),
            Self::N642sp => (
                "n642sp.usda",
                vec![
                    ("c172.usdc", embedded_c172_usdc().to_vec()),
                    ("c172s_airframe.usda", layer::c172s_airframe_usda().to_vec()),
                    ("c172s_detail.usdc", layer::c172s_detail_usdc().to_vec()),
                    ("c172s_skin.usdc", layer::c172s_skin_usdc().to_vec()),
                    ("n642sp.usda", layer::n642sp_usda().to_vec()),
                    ("n642sp_livery.usda", layer::n642sp_livery_usda().to_vec()),
                    ("n642sp_panel.usdc", layer::n642sp_panel_usdc().to_vec()),
                ],
            ),
            Self::N172sp => (
                "n172sp.usda",
                vec![
                    ("c172.usdc", embedded_c172_usdc().to_vec()),
                    ("c172s_airframe.usda", layer::c172s_airframe_usda().to_vec()),
                    ("c172s_detail.usdc", layer::c172s_detail_usdc().to_vec()),
                    ("c172s_skin.usdc", layer::c172s_skin_usdc().to_vec()),
                    ("n172sp.usda", layer::n172sp_usda().to_vec()),
                    ("n172sp_livery.usda", layer::n172sp_livery_usda().to_vec()),
                    ("n172sp_panel.usdc", layer::n172sp_panel_usdc().to_vec()),
                ],
            ),
            Self::DEcjb => (
                "d_ecjb.usda",
                vec![
                    ("c172.usdc", embedded_c172_usdc().to_vec()),
                    (
                        "c172p_airframe.usda",
                        layer::c172p_airframe_usda().map_err(map_pack_err)?,
                    ),
                    (
                        "c172p_detail.usdc",
                        layer::c172p_detail_usdc().map_err(map_pack_err)?,
                    ),
                    ("d_ecjb.usda", layer::d_ecjb_usda().map_err(map_pack_err)?),
                    (
                        "d_ecjb_livery.usda",
                        layer::d_ecjb_livery_usda().map_err(map_pack_err)?,
                    ),
                ],
            ),
            Self::Raketa => (
                "retro_rocket_v4.usd",
                vec![(
                    "retro_rocket_v4.usd",
                    super::runtime_packs::raketa_usd_bytes()?,
                )],
            ),
        })
    }

    /// The occlusion baked ahead of time, sparing a browser the bake on its only thread.
    /// The rocket bakes when chosen.
    fn baked_occlusion(self) -> Result<Option<Vec<u8>>, MapAdapterError> {
        match self {
            Self::C172 => Ok(Some(C172_OCCLUSION.to_vec())),
            Self::N642sp => Ok(Some(N642SP_OCCLUSION.to_vec())),
            Self::N172sp => Ok(Some(include_bytes!("builtin/data/n172sp.ao").to_vec())),
            Self::DEcjb => {
                #[cfg(not(feature = "web-lazy-hangar"))]
                {
                    Ok(Some(D_ECJB_OCCLUSION.to_vec()))
                }
                #[cfg(feature = "web-lazy-hangar")]
                {
                    super::runtime_packs::runtime_ao_bytes("c172p", "ao/d_ecjb.ao").map(Some)
                }
            }
            Self::Raketa => Ok(None),
        }
    }

    /// The daylight in the cabin, traced ahead of time. Only the airframes a pilot sits in
    /// have it.
    fn cabin_light(self) -> Result<Option<Cow<'static, [u8]>>, MapAdapterError> {
        match self {
            Self::N642sp => Ok(Some(N642SP_CABIN_LIGHT.into())),
            Self::N172sp => Ok(Some(Cow::Borrowed(include_bytes!(
                "builtin/data/n172sp.light"
            )))),
            Self::DEcjb => {
                #[cfg(not(feature = "web-lazy-hangar"))]
                {
                    Ok(Some(D_ECJB_CABIN_LIGHT.into()))
                }
                #[cfg(feature = "web-lazy-hangar")]
                {
                    super::runtime_packs::runtime_ao_bytes("c172p", "ao/d_ecjb.light")
                        .map(|table| Some(table.into()))
                }
            }
            Self::C172 | Self::Raketa => Ok(None),
        }
    }

    /// Composes the stage, taking its occlusion from `baked` or, without one, baking it.
    fn compose(self, baked: Option<&[u8]>) -> Result<UsdAircraftAsset, MapAdapterError> {
        let (root, layers) = self.layers()?;
        let mut resolver = EmbeddedUsdResolver::default();
        for (name, bytes) in layers {
            resolver.insert(name, AssetBuffer::from(bytes));
        }
        let package = match self {
            Self::N642sp | Self::N172sp => Some(c172s()?),
            Self::DEcjb => Some(c172p()?),
            Self::C172 | Self::Raketa => None,
        };
        let mut asset = loader::load_aircraft(root, resolver, baked, package)?;
        if let Some(table) = self.cabin_light()?
            && !cabin_light::apply(&mut asset.parts, &table)
        {
            tracing::error!("the {root} cabin-light table does not fit; the cabin is lit evenly");
        }
        let field: Option<&super::gloss::Atlas> = match self {
            Self::N642sp => Some(include_bytes!("builtin/data/n642sp.gloss")),
            Self::N172sp => Some(include_bytes!("builtin/data/n172sp.gloss")),
            _ => None,
        };
        asset.gloss = field.map(|data| super::gloss::Field::new(data, &asset.parts));
        Ok(asset)
    }

    /// Times this process composed the airframe's stage for [`UsdAircraftAsset::builtin`].
    #[cfg(test)]
    fn compositions(self) -> u32 {
        SHARED.get(self as usize).map_or(0, |shared| {
            shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .compositions
        })
    }
}

/// Verified installed 172S package shared by the default and trainer compositions.
pub(super) fn c172s() -> Result<&'static sim_pack::LoadedSyspack, MapAdapterError> {
    static PACK: OnceLock<sim_pack::LoadedSyspack> = OnceLock::new();
    if let Some(pack) = PACK.get() {
        return Ok(pack);
    }
    let loaded = sim_pack::builtin_c172s_package().map_err(|error| MapAdapterError::OpenUsd {
        detail: format!("C172S package failed verification: {error}"),
    })?;
    Ok(PACK.get_or_init(|| loaded))
}

fn c172p() -> Result<&'static sim_pack::LoadedSyspack, MapAdapterError> {
    static PACK: OnceLock<sim_pack::LoadedSyspack> = OnceLock::new();
    if let Some(pack) = PACK.get() {
        return Ok(pack);
    }
    let loaded = sim_pack::builtin_c172p_package().map_err(|error| match error {
        sim_pack::PackError::AssetNotLoaded { pack_id } => {
            MapAdapterError::AssetNotLoaded { pack_id }
        }
        other => MapAdapterError::OpenUsd {
            detail: format!("C172P package failed verification: {other}"),
        },
    })?;
    Ok(PACK.get_or_init(|| loaded))
}

impl UsdAircraftAsset {
    /// The process's one composed copy of `airframe`, composed on first use.
    pub fn builtin(airframe: BuiltinAirframe) -> Result<Arc<Self>, MapAdapterError> {
        let Some(shared) = SHARED.get(airframe as usize) else {
            let baked = airframe.baked_occlusion()?;
            return airframe.compose(baked.as_deref()).map(Arc::new);
        };
        // Held across the composition so that a second caller waits for the first one's
        // result instead of composing its own.
        let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(asset) = &shared.asset {
            return Ok(Arc::clone(asset));
        }
        let baked = airframe.baked_occlusion()?;
        let asset = Arc::new(airframe.compose(baked.as_deref())?);
        shared.compositions = shared.compositions.wrapping_add(1);
        shared.asset = Some(Arc::clone(&asset));
        Ok(asset)
    }

    /// A copy of the generic BSD-3-Clause Cessna 172 (`c172.usdc`) traffic stage.
    pub fn embedded_c172() -> Result<Self, MapAdapterError> {
        Self::builtin_copy(BuiltinAirframe::C172)
    }

    /// A copy of `N642SP`, the default Cessna 172S Skyhawk SP ownship stage.
    pub fn embedded_n642sp() -> Result<Self, MapAdapterError> {
        Self::builtin_copy(BuiltinAirframe::N642sp)
    }

    /// Composes `N172SP`, the selectable Cessna 172S Skyhawk SP factory demonstrator stage.
    pub fn embedded_c172s_n172sp() -> Result<Self, MapAdapterError> {
        Self::builtin_copy(BuiltinAirframe::N172sp)
    }

    /// A copy of `D-ECJB`, Mathias Rust's 1987 Reims F172P default Cessna 172P ownship stage.
    pub fn embedded_c172p_d_ecjb() -> Result<Self, MapAdapterError> {
        Self::builtin_copy(BuiltinAirframe::DEcjb)
    }

    /// Composes `N53295`, the selectable 1982 Cessna 172P Skyhawk II per-tail stage.
    pub fn embedded_c172p_n53295() -> Result<Self, MapAdapterError> {
        Self::from_syspack_livery(c172p()?, "n53295")
    }

    /// A copy of the embedded `Raketa` (`retro_rocket_v4.usd`) OpenUSD stage.
    pub fn embedded_raketa() -> Result<Self, MapAdapterError> {
        Self::builtin_copy(BuiltinAirframe::Raketa)
    }

    /// An owned copy of the shared `airframe`, for a caller that goes on to change it.
    fn builtin_copy(airframe: BuiltinAirframe) -> Result<Self, MapAdapterError> {
        Self::builtin(airframe).map(|shared| shared.as_ref().clone())
    }
}
