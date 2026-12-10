//! Hub preview quad assembly and turntable/globe view selection.

use sim_render::{OverlayQuad, ViewportRect};

use crate::esc_menu::{HubTab, MenuOverlay};
use crate::hangar::HangarRig;

/// Appends the tab's live 3D preview (the hangar's sRGB panel or the globe's linear map
/// texture) underneath the hub vector overlay's transparent preview cutout, so crisp UI
/// controls placed inside the map's corners draw cleanly over the live globe.
pub fn hub_quads<'a>(
    overlay: Option<&'a MenuOverlay>,
    preview: Option<ViewportRect>,
    preview_view: Option<HubPreviewView<'a>>,
    quads: &mut Vec<OverlayQuad<'a>>,
) {
    match (preview, preview_view) {
        (Some(rect), Some(HubPreviewView::Hangar(view))) => {
            quads.push(OverlayQuad::panel(rect, view, true, false));
        }
        (Some(rect), Some(HubPreviewView::Globe(view))) => {
            quads.push(OverlayQuad::inset_map(rect, view, false));
        }
        _ => {}
    }
    if let Some(menu) = overlay.and_then(MenuOverlay::view) {
        quads.push(OverlayQuad::vector_overlay(ViewportRect::FULL, menu));
    }
}

/// The live 3D view drawn over the hub's preview card.
#[derive(Debug, Clone, Copy)]
pub enum HubPreviewView<'a> {
    /// The hangar's turntable (an `Indicate`-style sRGB panel).
    Hangar(&'a wgpu::TextureView),
    /// The airport globe (a `maplibre` map texture).
    Globe(&'a wgpu::TextureView),
}

/// The preview view of `tab`: the hangar's or the globe's last frame.
#[must_use]
pub fn hub_preview_view<'a>(
    tab: HubTab,
    hangar: Option<&'a HangarRig>,
    maps: Option<&'a crate::map_rig::MapLibreRig>,
) -> Option<HubPreviewView<'a>> {
    match tab {
        HubTab::World => maps
            .and_then(crate::map_rig::MapLibreRig::globe_view)
            .map(HubPreviewView::Globe),
        _ => hangar.and_then(HangarRig::view).map(HubPreviewView::Hangar),
    }
}
