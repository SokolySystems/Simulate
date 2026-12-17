//! Centralized map symbology style presets (`VFR`, `IFR Low`, `IFR High`, `Briefing`) and bounded overrides.

use serde::{Deserialize, Serialize};

use super::symbology::{AeroChartStyle, RWY_CROSSOVER_ZOOMS};

/// Primary view style preset controlling airport, airspace, and navdata portrayal rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapStylePresetId {
    /// FAA VFR Sectional / TAC chart portrayal.
    #[default]
    Vfr,
    /// IFR Enroute Low Altitude (`< 18,000 ft MSL`) chart portrayal.
    #[serde(alias = "ifr")]
    IfrLow,
    /// IFR Enroute High Altitude (`FL180+`) chart portrayal with FAA IAC 4 airport filtering.
    IfrHigh,
    /// Active Briefing / hazard review mode de-emphasizing background runway chrome.
    Briefing,
}

impl MapStylePresetId {
    /// Decodes a wire `u8` preset code (`0 = Vfr`, `1 = IfrLow`, `2 = IfrHigh`, `3 = Briefing`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::IfrLow,
            2 => Self::IfrHigh,
            3 => Self::Briefing,
            _ => Self::Vfr,
        }
    }

    /// Encodes this preset to a compact C-ABI wire byte.
    #[must_use]
    pub const fn as_code(self) -> u8 {
        match self {
            Self::Vfr => 0,
            Self::IfrLow => 1,
            Self::IfrHigh => 2,
            Self::Briefing => 3,
        }
    }

    /// Resolves a wire/config preset identifier (`"vfr"`, `"ifr"`, `"ifr_low"`, `"ifr_high"`, `"briefing"`).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim() {
            "vfr" => Some(Self::Vfr),
            "ifr" | "ifr_low" | "ifrLow" => Some(Self::IfrLow),
            "ifr_high" | "ifrHigh" => Some(Self::IfrHigh),
            "briefing" => Some(Self::Briefing),
            _ => None,
        }
    }

    /// Maps an active [`AeroChartStyle`] overlay to its canonical default preset.
    #[must_use]
    pub const fn from_chart_style(style: AeroChartStyle) -> Self {
        match style {
            AeroChartStyle::Base | AeroChartStyle::VfrPaper => Self::Vfr,
            AeroChartStyle::IfrLow => Self::IfrLow,
            AeroChartStyle::IfrHigh => Self::IfrHigh,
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
    /// Constant screen stroke width (`pt`) for category-colored centerline bar (`8.5..10.0`).
    pub casing_centerline_width_pt: f64,
    /// Constant screen stroke width (`pt`) for dark contrast hairline behind centerline casing.
    pub casing_halo_width_pt: f64,
    /// Peak screen stroke width (`pt`) matching VFR TAC runway silhouette around `z = 11.4`.
    pub casing_tac_peak_width_pt: f64,
    /// Peak dark contrast halo width (`pt`) around `z = 11.4`.
    pub casing_tac_peak_halo_width_pt: f64,
    /// Constant screen stroke width (`pt`) for true-width runway side/end edges (`>= 11.8`).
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
                casing_centerline_width_pt: 7.4,
                casing_halo_width_pt: 8.6,
                casing_tac_peak_width_pt: 17.5,
                casing_tac_peak_halo_width_pt: 19.0,
                casing_edge_width_pt: 4.6,
                casing_edge_halo_width_pt: 5.8,
                inner_white_width_pt: 2.0,
                casing_opacity: 1.0,
                symbol_opacity_paper: 0.88,
                symbol_opacity_dark: 0.98,
                show_detail_arp_circle: true,
            },
            MapStylePresetId::IfrLow | MapStylePresetId::IfrHigh => Self {
                crossover_zooms: RWY_CROSSOVER_ZOOMS,
                terminal_circle_fade_start: 12.2,
                terminal_circle_fade_end: 12.8,
                casing_fade_start: 13.2,
                casing_fade_end: 13.8,
                casing_centerline_width_pt: 5.8,
                casing_halo_width_pt: 7.0,
                casing_tac_peak_width_pt: 10.5,
                casing_tac_peak_halo_width_pt: 11.8,
                casing_edge_width_pt: 3.6,
                casing_edge_halo_width_pt: 4.8,
                inner_white_width_pt: 1.8,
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
                casing_centerline_width_pt: 5.2,
                casing_halo_width_pt: 6.4,
                casing_tac_peak_width_pt: 9.0,
                casing_tac_peak_halo_width_pt: 10.2,
                casing_edge_width_pt: 3.2,
                casing_edge_halo_width_pt: 4.4,
                inner_white_width_pt: 1.6,
                casing_opacity: 0.58,
                symbol_opacity_paper: 0.68,
                symbol_opacity_dark: 0.76,
                show_detail_arp_circle: true,
            },
        }
    }
}

/// Airspace portrayal & altitude callout rules derived from the active chart preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirspaceSymbologyStyle {
    /// Whether Class B/C/D altitude box/fraction tags are shown (hidden on IFR charts by default).
    pub show_controlled_altitude_labels: bool,
    /// Whether Class B/C boundaries are visually de-emphasized and Class D/E hidden (`IFR` mode).
    pub ifr_deemphasis: bool,
    /// Whether only high-altitude hazardous SUA (`P/R/W`) volumes & labels are shown (`IFR High`).
    pub high_altitude_sua_only: bool,
}

impl AirspaceSymbologyStyle {
    /// Returns canonical FAA airspace portrayal defaults for `preset`.
    #[must_use]
    pub const fn for_preset(preset: MapStylePresetId) -> Self {
        match preset {
            MapStylePresetId::Vfr | MapStylePresetId::Briefing => Self {
                show_controlled_altitude_labels: true,
                ifr_deemphasis: false,
                high_altitude_sua_only: false,
            },
            MapStylePresetId::IfrLow => Self {
                show_controlled_altitude_labels: false,
                ifr_deemphasis: true,
                high_altitude_sua_only: false,
            },
            MapStylePresetId::IfrHigh => Self {
                show_controlled_altitude_labels: false,
                ifr_deemphasis: true,
                high_altitude_sua_only: true,
            },
        }
    }
}

/// Aeronautical feature admission & airway defaults aligned with FAA IAC 2 / IAC 4 chart rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavdataFilterStyle {
    /// Minimum longest runway length in feet (`5_000` on IFR High per FAA IAC 4, `0` otherwise).
    pub min_airport_runway_ft: u32,
    /// Require hard-surfaced (`>= 1,500 ft`) runways for admitted airports (`IFR High`).
    pub hard_surface_airports_only: bool,
    /// Suppress private landing facilities, heliports, and seaplane bases (`IFR Low` / `IFR High`).
    pub hide_private_and_heliports: bool,
    /// Show charted VFR reporting checkpoints (`VP...`) on the aeronautical overlay.
    pub show_vfr_waypoints: bool,
    /// Enable low-altitude Victor / T-route airways by default (`Auto`).
    pub default_airways_low: bool,
    /// Enable high-altitude Jet / Q-route airways by default (`Auto`).
    pub default_airways_high: bool,
}

impl NavdataFilterStyle {
    /// Returns canonical FAA chart navdata filtering rules for `preset`.
    #[must_use]
    pub const fn for_preset(preset: MapStylePresetId) -> Self {
        match preset {
            MapStylePresetId::Vfr | MapStylePresetId::Briefing => Self {
                min_airport_runway_ft: 0,
                hard_surface_airports_only: false,
                hide_private_and_heliports: false,
                show_vfr_waypoints: true,
                default_airways_low: false,
                default_airways_high: false,
            },
            MapStylePresetId::IfrLow => Self {
                min_airport_runway_ft: 0,
                hard_surface_airports_only: false,
                hide_private_and_heliports: true,
                show_vfr_waypoints: false,
                default_airways_low: true,
                default_airways_high: false,
            },
            MapStylePresetId::IfrHigh => Self {
                min_airport_runway_ft: 5_000,
                hard_surface_airports_only: true,
                hide_private_and_heliports: true,
                show_vfr_waypoints: false,
                default_airways_low: false,
                default_airways_high: true,
            },
        }
    }

    /// Returns canonical FAA chart navdata filtering rules for `style`.
    #[must_use]
    pub const fn for_chart_style(style: AeroChartStyle) -> Self {
        Self::for_preset(MapStylePresetId::from_chart_style(style))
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
    /// Explicit override for displaying Class B/C/D altitude labels.
    pub show_controlled_airspace_labels: Option<bool>,
    /// Explicit override for minimum longest runway length in feet (`0..=15_000`).
    pub min_airport_runway_ft: Option<u32>,
    /// Explicit override for showing VFR checkpoints & waypoints.
    pub show_vfr_waypoints: Option<bool>,
    /// Explicit override for hiding private strips, heliports, and seaplane bases.
    pub hide_private_and_heliports: Option<bool>,
}

/// Complete resolved style configuration serialized across Rust <-> Swift FFI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedMapStyleConfig {
    /// Active base preset (`vfr`, `ifr_low`, `ifr_high`, or `briefing`).
    pub preset: MapStylePresetId,
    /// Final resolved airport symbology & runway casing styling parameters.
    pub airport: AirportSymbologyStyle,
    /// Final resolved airspace portrayal & altitude callout visibility flags.
    pub airspace: AirspaceSymbologyStyle,
    /// Final resolved aeronautical navdata admission & airway rules.
    pub navdata: NavdataFilterStyle,
}

impl ResolvedMapStyleConfig {
    /// Resolves `preset` with bounded user `overrides` applied cleanly.
    #[must_use]
    pub fn resolve(preset: MapStylePresetId, overrides: &MapStyleOverrides) -> Self {
        let mut airport = AirportSymbologyStyle::for_preset(preset);
        apply_airport_overrides(&mut airport, overrides);

        let mut airspace = AirspaceSymbologyStyle::for_preset(preset);
        if let Some(show_labels) = overrides.show_controlled_airspace_labels {
            airspace.show_controlled_altitude_labels = show_labels;
        }

        let mut navdata = NavdataFilterStyle::for_preset(preset);
        if let Some(min_ft) = overrides.min_airport_runway_ft {
            navdata.min_airport_runway_ft = min_ft.min(15_000);
        }
        if let Some(show_vfr) = overrides.show_vfr_waypoints {
            navdata.show_vfr_waypoints = show_vfr;
        }
        if let Some(hide_priv) = overrides.hide_private_and_heliports {
            navdata.hide_private_and_heliports = hide_priv;
        }

        Self {
            preset,
            airport,
            airspace,
            navdata,
        }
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

fn apply_airport_overrides(airport: &mut AirportSymbologyStyle, overrides: &MapStyleOverrides) {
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
        airport.casing_tac_peak_width_pt *= clamped;
        airport.casing_tac_peak_halo_width_pt *= clamped;
        airport.casing_edge_width_pt *= clamped;
        airport.casing_edge_halo_width_pt *= clamped;
    }
    if let Some(alpha) = overrides.casing_opacity.filter(|v| v.is_finite()) {
        airport.casing_opacity = alpha.clamp(0.0, 1.0);
    }
    if let Some(show_detail) = overrides.show_detail_arp_circle {
        airport.show_detail_arp_circle = show_detail;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_clamped_overrides_resolve_deterministically() {
        let vfr =
            ResolvedMapStyleConfig::resolve(MapStylePresetId::Vfr, &MapStyleOverrides::default());
        let ifr_low = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::IfrLow,
            &MapStyleOverrides::default(),
        );
        let ifr_high = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::IfrHigh,
            &MapStyleOverrides::default(),
        );
        let briefing = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::Briefing,
            &MapStyleOverrides::default(),
        );
        assert!(vfr.airport.casing_opacity > ifr_low.airport.casing_opacity);
        assert!(ifr_low.airport.casing_opacity > briefing.airport.casing_opacity);
        assert!(
            vfr.airport.casing_centerline_width_pt > briefing.airport.casing_centerline_width_pt
        );
        assert!(vfr.airspace.show_controlled_altitude_labels);
        assert!(!ifr_low.airspace.show_controlled_altitude_labels);
        assert!(!ifr_high.airspace.show_controlled_altitude_labels);
        assert!(ifr_high.airspace.high_altitude_sua_only);
        assert_eq!(ifr_high.navdata.min_airport_runway_ft, 5_000);
        assert!(ifr_high.navdata.hard_surface_airports_only);
        assert!(ifr_low.navdata.hide_private_and_heliports);
        assert!(!ifr_low.navdata.show_vfr_waypoints);

        let custom = ResolvedMapStyleConfig::resolve(
            MapStylePresetId::IfrHigh,
            &MapStyleOverrides {
                crossover_zoom_offset: Some(9.0),
                detail_zoom_offset: Some(-9.0),
                casing_width_scale: Some(5.0),
                casing_opacity: Some(2.0),
                show_detail_arp_circle: Some(false),
                show_controlled_airspace_labels: Some(true),
                min_airport_runway_ft: Some(3_000),
                show_vfr_waypoints: Some(true),
                hide_private_and_heliports: Some(false),
            },
        );
        assert!((custom.airport.crossover_zooms[0] - 10.0).abs() < 1e-6);
        assert!((custom.airport.terminal_circle_fade_start - 10.7).abs() < 1e-6);
        assert!((custom.airport.casing_centerline_width_pt - 5.8 * 1.5).abs() < 1e-6);
        assert!((custom.airport.casing_opacity - 1.0).abs() < 1e-6);
        assert!(!custom.airport.show_detail_arp_circle);
        assert!(custom.airspace.show_controlled_altitude_labels);
        assert_eq!(custom.navdata.min_airport_runway_ft, 3_000);
        assert!(custom.navdata.show_vfr_waypoints);
        assert!(!custom.navdata.hide_private_and_heliports);
        assert_eq!(
            MapStylePresetId::from_name("ifr_high"),
            Some(MapStylePresetId::IfrHigh)
        );
        assert_eq!(
            MapStylePresetId::from_name("ifr"),
            Some(MapStylePresetId::IfrLow)
        );
    }
}
