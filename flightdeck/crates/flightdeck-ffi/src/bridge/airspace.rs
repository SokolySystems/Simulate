//! Inputs from the iPad chart controls. Layer construction lives in FlightDeck Map.

use super::FlightDeckByteBuffer;
use flightdeck_map::airspace::style::{
    AirspaceStyle, briefing_volume_layers, inspected_airspace_layers,
};
use flightdeck_map::navdata::AirspaceSymbologyStyle;

/// Host chart options for an airspace layer set.
#[repr(C)]
pub struct FlightDeckAirspaceStyle {
    /// The background is a raster chart.
    pub paper: bool,
    /// Use a subdued IFR overlay.
    pub ifr: bool,
    /// Limit the overlay to high altitude hazards.
    pub high: bool,
    /// Include controlled altitude callouts.
    pub labels: bool,
    /// Include Class G.
    pub class_g: bool,
    /// Include Class E transitions.
    pub transition: bool,
    /// Include prohibited, restricted and warning areas.
    pub restricted: bool,
    /// Include MOAs and alert areas.
    pub military: bool,
    /// Filter published MSL floors using the live altitude cap.
    pub cap_enabled: bool,
}

/// Builds Flightbag vector layers including volumes, boundaries and sector callouts.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_airspace_style_layers_json(
    input: FlightDeckAirspaceStyle,
) -> FlightDeckByteBuffer {
    let chart = AirspaceSymbologyStyle {
        show_controlled_altitude_labels: input.labels,
        ifr_deemphasis: input.ifr,
        high_altitude_sua_only: input.high,
    };
    let style = AirspaceStyle {
        chart,
        paper: input.paper,
        class_g: input.class_g,
        transition: input.transition,
        restricted: input.restricted,
        military: input.military,
        cap_enabled: input.cap_enabled,
    };
    layers_buffer(style.layers("airspace"))
}

/// Builds the overlay for a selected airspace from the point or catalog inspector.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_inspected_airspace_layers_json() -> FlightDeckByteBuffer {
    layers_buffer(inspected_airspace_layers("inspected_airspace_highlight"))
}

/// Builds the synthetic-vision shell for selected and unselected briefing hazards.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_briefing_volume_layers_json() -> FlightDeckByteBuffer {
    layers_buffer(briefing_volume_layers("briefing_hazards"))
}

fn layers_buffer(layers: Vec<serde_json::Value>) -> FlightDeckByteBuffer {
    FlightDeckByteBuffer::from_vec(serde_json::Value::Array(layers).to_string().into_bytes())
}
