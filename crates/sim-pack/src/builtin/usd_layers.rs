//! Shared embedded OpenUSD layers used by the built-in Cessna packages, X500, and renderer.
//!
//! Layers are zlib-compressed at compile time in `build.rs` and inflated lazily once per
//! process. Under the `web-lazy-hangar` feature, non-default heavy layers (`c172p` and
//! `x500`) are omitted from the WASM binary and supplied at runtime via `.simpack` archives.

use std::sync::OnceLock;

use super::codec::inflate_cached;

/// Returns the generic BSD-3-Clause Cessna 172 airframe (`usd/c172.usdc`).
#[must_use]
pub fn c172_usdc() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172.usdc.zlib")),
    )
}

/// Returns the Cessna 172S equipment and bare-gear airframe layer (`usd/c172s_airframe.usda`).
#[must_use]
pub fn c172s_airframe_usda() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172s_airframe.usda.zlib")),
    )
}

/// Returns generated S-variant fittings, cockpit, engine bowl, propeller and bare gear.
#[must_use]
pub fn c172s_detail_usdc() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172s_detail.usdc.zlib")),
    )
}

/// Returns the generated 172S exterior and moving flight surfaces.
#[must_use]
pub fn c172s_skin_usdc() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172s_skin.usdc.zlib")),
    )
}

/// Returns the `N642SP` root layer (`usd/n642sp.usda`).
#[must_use]
pub fn n642sp_usda() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n642sp.usda.zlib")),
    )
}

/// Returns the `N642SP` livery layer (`usd/n642sp_livery.usda`).
#[must_use]
pub fn n642sp_livery_usda() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n642sp_livery.usda.zlib")),
    )
}

/// Returns the generated instrument panel for `N642SP`.
#[must_use]
pub fn n642sp_panel_usdc() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n642sp_panel.usdc.zlib")),
    )
}

/// Returns the `N172SP` root layer (`usd/n172sp.usda`).
#[must_use]
pub fn n172sp_usda() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n172sp.usda.zlib")),
    )
}

/// Returns the `N172SP` livery layer (`usd/n172sp_livery.usda`).
#[must_use]
pub fn n172sp_livery_usda() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n172sp_livery.usda.zlib")),
    )
}

/// Returns the generated instrument panel for `N172SP`.
#[must_use]
pub fn n172sp_panel_usdc() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n172sp_panel.usdc.zlib")),
    )
}

/// Returns the Cessna 172P airframe layer (`usd/c172p_airframe.usda`).
pub fn c172p_airframe_usda() -> Result<Vec<u8>, crate::PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(c172p_airframe_usda_static().to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_pack_entry("c172p", "usd/c172p_airframe.usda")
    }
}

/// Static inflated bytes for `usd/c172p_airframe.usda` in non-lazy builds.
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn c172p_airframe_usda_static() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172p_airframe.usda.zlib")),
    )
}

/// Returns generated 172P detail geometry (`usd/c172p_detail.usdc`).
pub fn c172p_detail_usdc() -> Result<Vec<u8>, crate::PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(c172p_detail_usdc_static().to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_pack_entry("c172p", "usd/c172p_detail.usdc")
    }
}

/// Static inflated bytes for `usd/c172p_detail.usdc` in non-lazy builds.
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn c172p_detail_usdc_static() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172p_detail.usdc.zlib")),
    )
}

/// Returns the `D-ECJB` root layer (`usd/d_ecjb.usda`).
pub fn d_ecjb_usda() -> Result<Vec<u8>, crate::PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(d_ecjb_usda_static().to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_pack_entry("c172p", "usd/d_ecjb.usda")
    }
}

/// Static inflated bytes for `usd/d_ecjb.usda` in non-lazy builds.
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn d_ecjb_usda_static() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/d_ecjb.usda.zlib")),
    )
}

/// Returns the `D-ECJB` livery layer (`usd/d_ecjb_livery.usda`).
pub fn d_ecjb_livery_usda() -> Result<Vec<u8>, crate::PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(d_ecjb_livery_usda_static().to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_pack_entry("c172p", "usd/d_ecjb_livery.usda")
    }
}

/// Static inflated bytes for `usd/d_ecjb_livery.usda` in non-lazy builds.
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn d_ecjb_livery_usda_static() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/d_ecjb_livery.usda.zlib")),
    )
}

/// Returns the `N53295` root layer (`usd/n53295.usda`).
pub fn n53295_usda() -> Result<Vec<u8>, crate::PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(n53295_usda_static().to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_pack_entry("c172p", "usd/n53295.usda")
    }
}

/// Static inflated bytes for `usd/n53295.usda` in non-lazy builds.
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn n53295_usda_static() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n53295.usda.zlib")),
    )
}

/// Returns the `N53295` livery layer (`usd/n53295_livery.usda`).
pub fn n53295_livery_usda() -> Result<Vec<u8>, crate::PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(n53295_livery_usda_static().to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_pack_entry("c172p", "usd/n53295_livery.usda")
    }
}

/// Static inflated bytes for `usd/n53295_livery.usda` in non-lazy builds.
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn n53295_livery_usda_static() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/n53295_livery.usda.zlib")),
    )
}

/// Returns the Holybro X500 V2 OpenUSD stage (`assets/x500.usda`).
pub fn x500_usda() -> Result<Vec<u8>, crate::PackError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(x500_usda_static().to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        crate::runtime_pack_entry("x500", "assets/x500.usda")
    }
}

/// Static inflated bytes for `assets/x500.usda` in non-lazy builds.
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn x500_usda_static() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/x500.usda.zlib")),
    )
}

/// Returns the compressed `c172s` FDM XML bytes inflated once.
pub(crate) fn c172s_fdm_xml() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172s.xml.zlib")),
    )
}

/// Returns the compressed `p38g` FDM XML bytes inflated once.
pub(crate) fn p38g_fdm_xml() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/p38g.xml.zlib")),
    )
}

/// Returns the compressed `c172p` FDM XML bytes inflated once (non-lazy builds only).
#[cfg(not(feature = "web-lazy-hangar"))]
pub(crate) fn c172p_fdm_xml() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    inflate_cached(
        &BYTES,
        include_bytes!(concat!(env!("OUT_DIR"), "/c172p.xml.zlib")),
    )
}
