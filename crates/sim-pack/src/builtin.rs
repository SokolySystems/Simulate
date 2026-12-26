//! Built-in verified aircraft packages embedded in the binary (zlib-compressed at build time)
//! or resolved lazily from the runtime `.simpack` store under `web-lazy-hangar`.

use std::sync::OnceLock;

use crate::{
    AIRSPEED_ENVELOPE_ASSET, CALIBRATION_SUITE_ASSET, CAMERA_VIEWS_ASSET, LIVERY_CATALOG_ASSET,
    LoadedSyspack, MemoryPackageSource, PITOT_STATIC_CALIBRATION_ASSET, PackError,
    STRUCTURAL_LANDMARKS_ASSET,
};

pub mod codec;
#[cfg(test)]
mod tests;
pub mod usd_layers;

const C172S_MANIFEST: &[u8] = include_bytes!("../../../vehicles/c172s/syspack.json");
const P38_MANIFEST: &[u8] = include_bytes!("../../../vehicles/p38g/syspack.json");

fn c172s_assets() -> &'static [(&'static str, &'static [u8])] {
    static ASSETS: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    ASSETS.get_or_init(|| {
        vec![
            (
                LIVERY_CATALOG_ASSET,
                include_bytes!("../../../vehicles/c172s/Liveries/catalog.json"),
            ),
            (
                "Models/Liveries/n172sp.xml",
                include_bytes!("../../../vehicles/c172s/Models/Liveries/n172sp.xml"),
            ),
            (
                "Models/Liveries/n642sp.xml",
                include_bytes!("../../../vehicles/c172s/Models/Liveries/n642sp.xml"),
            ),
            (
                "c172s-set.xml",
                include_bytes!("../../../vehicles/c172s/c172s-set.xml"),
            ),
            ("fdm/c172s.xml", usd_layers::c172s_fdm_xml()),
            (
                STRUCTURAL_LANDMARKS_ASSET,
                include_bytes!("../../../vehicles/c172s/geometry/landmarks.json"),
            ),
            (
                AIRSPEED_ENVELOPE_ASSET,
                include_bytes!("../../../vehicles/c172s/performance/airspeed_envelope.json"),
            ),
            (
                PITOT_STATIC_CALIBRATION_ASSET,
                include_bytes!("../../../vehicles/c172s/performance/pitot_static_calibration.json"),
            ),
            (
                CALIBRATION_SUITE_ASSET,
                include_bytes!("../../../vehicles/c172s/performance/poh_benchmarks.json"),
            ),
            ("usd/c172.usdc", usd_layers::c172_usdc()),
            ("usd/c172s_airframe.usda", usd_layers::c172s_airframe_usda()),
            ("usd/c172s_detail.usdc", usd_layers::c172s_detail_usdc()),
            (
                "usd/c172s_parked.usdc",
                include_bytes!("../../../vehicles/c172s/usd/c172s_parked.usdc"),
            ),
            ("usd/c172s_skin.usdc", usd_layers::c172s_skin_usdc()),
            ("usd/n172sp.usda", usd_layers::n172sp_usda()),
            (
                "usd/n172sp_livery.json",
                include_bytes!("../../../vehicles/c172s/usd/n172sp_livery.json"),
            ),
            ("usd/n172sp_livery.usda", usd_layers::n172sp_livery_usda()),
            ("usd/n172sp_panel.usdc", usd_layers::n172sp_panel_usdc()),
            ("usd/n642sp.usda", usd_layers::n642sp_usda()),
            (
                "usd/n642sp_livery.json",
                include_bytes!("../../../vehicles/c172s/usd/n642sp_livery.json"),
            ),
            ("usd/n642sp_livery.usda", usd_layers::n642sp_livery_usda()),
            ("usd/n642sp_panel.usdc", usd_layers::n642sp_panel_usdc()),
            (
                CAMERA_VIEWS_ASSET,
                include_bytes!("../../../vehicles/c172s/views/cameras.json"),
            ),
        ]
    })
}

fn p38_assets() -> &'static [(&'static str, &'static [u8])] {
    static ASSETS: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    ASSETS.get_or_init(|| {
        vec![
            ("fdm/p38g.xml", usd_layers::p38g_fdm_xml()),
            (
                AIRSPEED_ENVELOPE_ASSET,
                include_bytes!("../../../vehicles/p38g/performance/airspeed_envelope.json"),
            ),
            (
                CALIBRATION_SUITE_ASSET,
                include_bytes!("../../../vehicles/p38g/performance/poh_benchmarks.json"),
            ),
            (
                PITOT_STATIC_CALIBRATION_ASSET,
                include_bytes!("../../../vehicles/p38g/performance/pitot_static_calibration.json"),
            ),
            (
                STRUCTURAL_LANDMARKS_ASSET,
                include_bytes!("../../../vehicles/p38g/geometry/landmarks.json"),
            ),
            (
                CAMERA_VIEWS_ASSET,
                include_bytes!("../../../vehicles/p38g/views/cameras.json"),
            ),
            (
                "p38g-set.xml",
                include_bytes!("../../../vehicles/p38g/p38g-set.xml"),
            ),
            (
                LIVERY_CATALOG_ASSET,
                include_bytes!("../../../vehicles/p38g/Liveries/catalog.json"),
            ),
            (
                "Models/Liveries/miss-virginia.xml",
                include_bytes!("../../../vehicles/p38g/Models/Liveries/miss-virginia.xml"),
            ),
            (
                "Models/Liveries/bare-metal.xml",
                include_bytes!("../../../vehicles/p38g/Models/Liveries/bare-metal.xml"),
            ),
            (
                "Models/Liveries/glacier-girl.xml",
                include_bytes!("../../../vehicles/p38g/Models/Liveries/glacier-girl.xml"),
            ),
        ]
    })
}

#[cfg(not(feature = "web-lazy-hangar"))]
const C172P_MANIFEST: &[u8] = include_bytes!("../../../vehicles/c172p/syspack.json");

#[cfg(not(feature = "web-lazy-hangar"))]
fn c172p_assets() -> &'static [(&'static str, &'static [u8])] {
    static ASSETS: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    ASSETS.get_or_init(|| {
        vec![
            (
                LIVERY_CATALOG_ASSET,
                include_bytes!("../../../vehicles/c172p/Liveries/catalog.json"),
            ),
            (
                "Models/Liveries/d-ecjb.xml",
                include_bytes!("../../../vehicles/c172p/Models/Liveries/d-ecjb.xml"),
            ),
            (
                "Models/Liveries/n53295.xml",
                include_bytes!("../../../vehicles/c172p/Models/Liveries/n53295.xml"),
            ),
            (
                "c172p-set.xml",
                include_bytes!("../../../vehicles/c172p/c172p-set.xml"),
            ),
            ("fdm/c172p.xml", usd_layers::c172p_fdm_xml()),
            (
                STRUCTURAL_LANDMARKS_ASSET,
                include_bytes!("../../../vehicles/c172p/geometry/landmarks.json"),
            ),
            (
                AIRSPEED_ENVELOPE_ASSET,
                include_bytes!("../../../vehicles/c172p/performance/airspeed_envelope.json"),
            ),
            (
                PITOT_STATIC_CALIBRATION_ASSET,
                include_bytes!("../../../vehicles/c172p/performance/pitot_static_calibration.json"),
            ),
            (
                CALIBRATION_SUITE_ASSET,
                include_bytes!("../../../vehicles/c172p/performance/poh_benchmarks.json"),
            ),
            ("usd/c172.usdc", usd_layers::c172_usdc()),
            (
                "usd/c172p_airframe.usda",
                usd_layers::c172p_airframe_usda_static(),
            ),
            (
                "usd/c172p_detail.usdc",
                usd_layers::c172p_detail_usdc_static(),
            ),
            ("usd/d_ecjb.usda", usd_layers::d_ecjb_usda_static()),
            (
                "usd/d_ecjb_livery.json",
                include_bytes!("../../../vehicles/c172p/usd/d_ecjb_livery.json"),
            ),
            (
                "usd/d_ecjb_livery.usda",
                usd_layers::d_ecjb_livery_usda_static(),
            ),
            ("usd/n53295.usda", usd_layers::n53295_usda_static()),
            (
                "usd/n53295_livery.json",
                include_bytes!("../../../vehicles/c172p/usd/n53295_livery.json"),
            ),
            (
                "usd/n53295_livery.usda",
                usd_layers::n53295_livery_usda_static(),
            ),
            (
                CAMERA_VIEWS_ASSET,
                include_bytes!("../../../vehicles/c172p/views/cameras.json"),
            ),
        ]
    })
}

#[cfg(not(feature = "web-lazy-hangar"))]
const X500_MANIFEST: &[u8] = include_bytes!("../../../vehicles/x500/syspack.json");

#[cfg(not(feature = "web-lazy-hangar"))]
fn x500_assets() -> &'static [(&'static str, &'static [u8])] {
    static ASSETS: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    ASSETS.get_or_init(|| {
        vec![
            ("assets/x500.usda", usd_layers::x500_usda_static()),
            (
                "design/holybro_x500_v2.json",
                include_bytes!("../../../vehicles/x500/design/holybro_x500_v2.json"),
            ),
            (
                CAMERA_VIEWS_ASSET,
                include_bytes!("../../../vehicles/x500/views/cameras.json"),
            ),
        ]
    })
}

const WP3D_MANIFEST: &[u8] = include_bytes!("../../../vehicles/wp3d/syspack.json");
const WP3D_ASSETS: &[(&str, &[u8])] = &[
    (
        "fdm/wp3d.xml",
        include_bytes!("../../../vehicles/wp3d/fdm/wp3d.xml"),
    ),
    (
        AIRSPEED_ENVELOPE_ASSET,
        include_bytes!("../../../vehicles/wp3d/performance/airspeed_envelope.json"),
    ),
    (
        CALIBRATION_SUITE_ASSET,
        include_bytes!("../../../vehicles/wp3d/performance/poh_benchmarks.json"),
    ),
    (
        PITOT_STATIC_CALIBRATION_ASSET,
        include_bytes!("../../../vehicles/wp3d/performance/pitot_static_calibration.json"),
    ),
    (
        STRUCTURAL_LANDMARKS_ASSET,
        include_bytes!("../../../vehicles/wp3d/geometry/landmarks.json"),
    ),
    (
        CAMERA_VIEWS_ASSET,
        include_bytes!("../../../vehicles/wp3d/views/cameras.json"),
    ),
    (
        "wp3d-set.xml",
        include_bytes!("../../../vehicles/wp3d/wp3d-set.xml"),
    ),
    (
        LIVERY_CATALOG_ASSET,
        include_bytes!("../../../vehicles/wp3d/Liveries/catalog.json"),
    ),
    (
        "Models/Liveries/n43rf.xml",
        include_bytes!("../../../vehicles/wp3d/Models/Liveries/n43rf.xml"),
    ),
    (
        "Models/Liveries/n42rf.xml",
        include_bytes!("../../../vehicles/wp3d/Models/Liveries/n42rf.xml"),
    ),
];

/// The Cessna 172S Skyhawk SP (`c172s`, `N642SP` default) package files, embedded in the binary.
#[must_use]
pub fn builtin_c172s_source() -> MemoryPackageSource {
    MemoryPackageSource::from_embedded(C172S_MANIFEST, c172s_assets())
}

/// The built-in Cessna 172S Skyhawk SP (`c172s`), loaded and SHA-256-verified.
pub fn builtin_c172s_package() -> Result<LoadedSyspack, PackError> {
    LoadedSyspack::load(&builtin_c172s_source())
}

/// The Cessna 172P Skyhawk II (`c172p`, `D-ECJB` default) package files.
#[cfg(not(feature = "web-lazy-hangar"))]
#[must_use]
pub fn builtin_c172p_source() -> MemoryPackageSource {
    MemoryPackageSource::from_embedded(C172P_MANIFEST, c172p_assets())
}

/// The Cessna 172P Skyhawk II (`c172p`, `D-ECJB` default) package files loaded from runtime store.
#[cfg(feature = "web-lazy-hangar")]
#[must_use]
pub fn builtin_c172p_source() -> MemoryPackageSource {
    MemoryPackageSource::new(Vec::new(), std::collections::BTreeMap::new())
}

/// The built-in Cessna 172P Skyhawk II (`c172p`), loaded and SHA-256-verified.
pub fn builtin_c172p_package() -> Result<LoadedSyspack, PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        LoadedSyspack::load(&builtin_c172p_source())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_loaded_package("c172p")
    }
}

/// Compatibility alias for [`builtin_c172s_source`] (`"c172"` -> `"c172s"`).
#[must_use]
pub fn builtin_c172_source() -> MemoryPackageSource {
    builtin_c172s_source()
}

/// Compatibility alias for [`builtin_c172s_package`] (`"c172"` -> `"c172s"`).
pub fn builtin_c172_package() -> Result<LoadedSyspack, PackError> {
    builtin_c172s_package()
}

/// The Lockheed P-38G Lightning's package files, embedded in the binary.
#[must_use]
pub fn builtin_p38g_source() -> MemoryPackageSource {
    MemoryPackageSource::from_embedded(P38_MANIFEST, p38_assets())
}

/// The built-in Lockheed P-38G Lightning twin-boom fighter, loaded and verified
/// like any other package.
pub fn builtin_p38g_package() -> Result<LoadedSyspack, PackError> {
    LoadedSyspack::load(&builtin_p38g_source())
}

/// The Holybro X500 V2 quadrotor's package files.
#[cfg(not(feature = "web-lazy-hangar"))]
#[must_use]
pub fn builtin_x500_source() -> MemoryPackageSource {
    MemoryPackageSource::from_embedded(X500_MANIFEST, x500_assets())
}

/// The Holybro X500 V2 quadrotor's package files loaded from runtime store.
#[cfg(feature = "web-lazy-hangar")]
#[must_use]
pub fn builtin_x500_source() -> MemoryPackageSource {
    MemoryPackageSource::new(Vec::new(), std::collections::BTreeMap::new())
}

/// The built-in Holybro X500 V2 quadrotor, loaded and SHA-256-verified.
pub fn builtin_x500_package() -> Result<LoadedSyspack, PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        LoadedSyspack::load(&builtin_x500_source())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_loaded_package("x500")
    }
}

/// The NOAA Lockheed WP-3D Orion (`wp3d`) package files, embedded in the binary.
#[must_use]
pub fn builtin_wp3d_source() -> MemoryPackageSource {
    MemoryPackageSource::from_embedded(WP3D_MANIFEST, WP3D_ASSETS)
}

/// The built-in NOAA Lockheed WP-3D Orion Hurricane Hunter, loaded and SHA-256-verified.
pub fn builtin_wp3d_package() -> Result<LoadedSyspack, PackError> {
    LoadedSyspack::load(&builtin_wp3d_source())
}
