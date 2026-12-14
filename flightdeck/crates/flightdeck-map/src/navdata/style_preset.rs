//! Centralized map symbology style presets (`VFR`, `IFR`, `Briefing`) and bounded user overrides.

use serde::{Deserialize, Serialize};

use super::symbology::RWY_CROSSOVER_ZOOMS;

/// Primary view style preset controlling airport casing weights, opacities, and detail cadence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapStylePresetId {
    /// FAA VFR Sectional / TAC chart portrayal.
    #[default]
    Vfr,
    /// IFR Enroute Low / High chart portrayal with subdued surface casing.
    Ifr,
    /// Active Briefing / hazard review mode de-emphasizing background runway chrome.
    Briefing,
}

impl MapStylePresetId {
    /// Decodes a wire `u8` preset code (`0 = Vfr`, `1 = Ifr`, `2 = Briefing`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Ifr,
            2 => Self::Briefing,
            _ => Self::Vfr,
        }
    }

    /// Encodes this preset to a compact C-ABI wire byte.
    #[must_use]
    pub const fn as_code(self) -> u8 {
        match self {
            Self::Vfr => 0,
            Self::Ifr => 1,
            Self::Briefing => 2,
        }
    }
}

/// Resolved airport symbology stroke widths, opacities, and zoom transition thresholds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AirportSymbologyStyle {
    /// Zoom thresholds per runway length tier `[0..=4]` switching circular icon -> IAC runway.
    pub crossover_zooms: [f64; 5],
    /// Zoom where circular ARP airport symbol begins fading in alongside airport terminals.
    pub terminal_circle_fade_start: f64,
    /// Zoom where circular ARP airport symbol reaches full `icon_alpha`.
    pub terminal_circle_fade_end: f64,
    /// Zoom where Sectional/TAC category-colored runway casing begins fading out into asphalt.
    pub casing_fade_start: f64,
    /// Zoom where Sectional/TAC runway casing completes fading out (`0.0`).
    pub casing_fade_end: f64,
    /// Constant screen stroke width (`pt`) for category-colored centerline bar (`8.5..13.8`).
    pub casing_centerline_width_pt: f64,
    /// Constant screen stroke width (`pt`) for dark contrast hairline behind centerline casing.
    pub casing_halo_width_pt: f64,
    /// Constant screen stroke width (`pt`) for true-width runway side/end edges (`>= 11.2`).
    pub casing_edge_width_pt: f64,
    /// Constant screen stroke width (`pt`) for dark contrast hairline behind side/end edge casing.
    pub casing_edge_halo_width_pt: f64,
    /// Constant screen width (`pt`) of crisp white runway interior floor line.
    pub inner_white_width_pt: f64,
    /// Opacity multiplier of Sectional/TAC category-colored runway casing before detail fadeout.
    pub casing_opacity: f64,
    /// Symbol opacity when overlaid on raster paper charts.
    pub symbol_opacity_paper: f64,
    /// Symbol opacity on dark/vector/satellite basemaps.
    pub symbol_opacity_dark: f64,
    /// Whether circular ARP reference icons reappear when terminals and ground detail zoom in.
    pub show_detail_arp_circle: bool,
}

impl AirportSymbologyStyle {
    /// Returns canonical defaults for `preset`.
    #[must_use]
    pub const fn for_preset(preset: MapStylePresetId) -> Self {
        match preset {
            MapStylePresetId::Vfr => Self {
                crossover_zooms: RWY_CROSSOVER_ZOOMS,
                terminal_circle_fade_start: 12.2,
                terminal_circle_fade_end: 12.8,
                casing_fade_start: 13.2,
                casing_fade_end: 13.8,
                casing_centerline_width_pt: 4.6,
                casing_halo_width_pt: 5.8,
                casing_edge_width_pt: 3.4,
                casing_edge_halo_width_pt: 4.6,
                inner_white_width_pt: 1.5,
                casing_opacity: 1.0,
                symbol_opacity_paper: 0.88,
                symbol_opacity_dark: 0.98,
                show_detail_arp_circle: true,
            },
            MapStylePresetId::Ifr => Self {
                crossover_zooms: RWY_CROSSOVER_ZOOMS,
                terminal_circle_fade_start: 12.2,
                terminal_circle_fade_end: 12.8,
                casing_fade_start: 13.2,
                casing_fade_end: 13.8,
                casing_centerline_width_pt: 4.2,
                casing_halo_width_pt: 5.4,
                casing_edge_width_pt: 3.0,
                casing_edge_halo_width_pt: 4.2,
                inner_white_width_pt: 1.5,
                casing_opacity: 0.86,
                symbol_opacity_paper: 0.84,
                symbol_opacity_dark: 0.94,
                show_detail_arp_circle: true,
            },
            MapStylePresetId::Briefing => Self {
                crossover_zooms: RWY_CROSSOVER_ZOOMS,
                terminal_circle_fade_start: 12.2,
                terminal_circle_fade_end: 12.8,
                casing_fade_start: 13.2,
                casing_fade_end: 13.8,
                casing_centerline_width_pt: 4.0,
                casing_halo_width_pt: 5.0,
                casing_edge_width_pt: 2.8,
                casing_edge_halo_width_pt: 3.8,
                inner_white_width_pt: 1.5,
                casing_opacity: 0.58,
                symbol_opacity_paper: 0.68,
                symbol_opacity_dark: 0.76,
                show_detail_arp_circle: true,
            },
        }
    }
}

/// Optional user overrides layered safely atop any [`MapStylePresetId`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MapStyleOverrides {
    /// Additive zoom shift (`-1.5..=1.5`) applied to IAC runway crossover cutoffs.
    pub crossover_zoom_offset: Option<f64>,
    /// Additive zoom shift (`-1.5..=1.5`) applied to terminal circle & casing fadeout cutoffs.
    pub detail_zoom_offset: Option<f64>,
    /// Multiplicative scale (`0.6..=1.5`) applied to runway casing & halo widths.
    pub casing_width_scale: Option<f64>,
    /// Explicit override opacity (`0.0..=1.0`) for Sectional/TAC runway casing.
    pub casing_opacity: Option<f64>,
    /// Explicit override for displaying circular ARP airport icon on terminal/detail zoom.
    pub show_detail_arp_circle: Option<bool>,
}

/// Complete resolved style configuration serialized across Rust <-> Swift FFI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedMapStyleConfig {
    /// Active base preset (`vfr`, `ifr`, or `briefing`).
    pub preset: MapStylePresetId,
    /// Final resolved airport symbology & runway casing styling parameters.
    pub airport: AirportSymbologyStyle,
}

impl ResolvedMapStyleConfig {
    /// Resolves `preset` with bounded user `overrides` applied cleanly.
    #[must_use]
    pub fn resolve(preset: MapStylePresetId, overrides: &MapStyleOverrides) -> Self {
        let mut airport = AirportSymbologyStyle::for_preset(preset);
        if let Some(shift) = overrides.crossover_zoom_offset.filter(|v| v.is_finite()) {
            let clamped = shift.clamp(-1.5, 1.5);
            for z in &mut airport.crossover_zooms {
                *z = (*z + clamped).clamp(5.0, 14.0);
            }
        }
        if let Some(shift) = overrides.detail_zoom_offset.filter(|v| v.is_finite()) {
            let clamped = shift.clamp(-1.5, 1.5);
            airport.terminal_circle_fade_start =
                (airport.terminal_circle_fade_start + clamped).clamp(10.0, 16.0);
            airport.terminal_circle_fade_end = (airport.terminal_circle_fade_end + clamped)
                .max(airport.terminal_circle_fade_start + 0.1);
            airport.casing_fade_start = (airport.casing_fade_start + clamped).clamp(10.5, 16.5);
            airport.casing_fade_end =
                (airport.casing_fade_end + clamped).max(airport.casing_fade_start + 0.1);
        }
        if let Some(scale) = overrides.casing_width_scale.filter(|v| v.is_finite()) {
            let clamped = scale.clamp(0.6, 1.5);
            airport.casing_centerline_width_pt *= clamped;
            airport.casing_halo_width_pt *= clamped;
            airport.casing_edge_width_pt *= clamped;
            airport.casing_edge_halo_width_pt *= clamped;
        }
        if let Some(alpha) = overrides.casing_opacity.filter(|v| v.is_finite()) {
            airport.casing_opacity = alpha.clamp(0.0, 1.0);
        }
        if let Some(show_detail) = overrides.show_detail_arp_circle {
            airport.show_detail_arp_circle = show_detail;
        }
        Self { preset, airport }
    }

    /// Parses optional JSON overrides (`{}` or partial JSON) and resolves `preset`.
    #[must_use]
    pub fn resolve_from_overrides_json(preset: MapStylePresetId, json_str: &str) -> Self {
        let overrides = if json_str.trim().is_empty() {
            MapStyleOverrides::default()
        } else {
            serde_json::from_str::<MapStyleOverrides>(json_str).unwrap_or_default()
        };
        Self::resolve(preset, &overrides)
    }

    /// Serializes this resolved config into compact JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_clamped_overrides_resolve_deterministically() {
        let vfr = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::Vfr,
            &MapStyleOverrides::default(),
        );
        let ifr = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::Ifr,
            &MapStyleOverrides::default(),
        );
        let briefing = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::Briefing,
            &MapStyleOverrides::default(),
        );
        assert!(vfr.airport.casing_opacity > ifr.airport.casing_opacity);
        assert!(ifr.airport.casing_opacity > briefing.airport.casing_opacity);
        assert!(vfr.airport.casing_centerline_width_pt > briefing.airport.casing_centerline_width_pt);

        let custom = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::Vfr,
            &MapStyleOverrides {
                crossover_zoom_offset: Some(9.0),
                detail_zoom_offset: Some(-9.0),
                casing_width_scale: Some(5.0),
                casing_opacity: Some(2.0),
                show_detail_arp_circle: Some(false),
            },
        );
        assert!((custom.airport.crossover_zooms[0] - 10.0).abs() < 1e-6);
        assert!((custom.airport.terminal_circle_fade_start - 10.7).abs() < 1e-6);
        assert!((custom.airport.casing_centerline_width_pt - 4.6 * 1.5).abs() < 1e-6);
        assert!((custom.airport.casing_opacity - 1.0).abs() < 1e-6);
        assert!(!custom.airport.show_detail_arp_circle);
    }
}
