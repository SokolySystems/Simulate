//! Author physical readings alongside the flight model's surface angles.
use super::{AirframeArticulation, MapAdapterError, set_custom_double};

pub(super) fn readings(
    prim: &openusd::usd::Prim,
    art: &AirframeArticulation,
) -> Result<(), MapAdapterError> {
    set_custom_double(prim, "sim:flapDeg", art.flap_deg)?;
    if let Some([left, right]) = art.flap_panel_deg {
        set_custom_double(prim, "sim:flapLeftDeg", left)?;
        set_custom_double(prim, "sim:flapRightDeg", right)?;
    }
    if let Some(pointer) = art.flap_indicator_deg {
        set_custom_double(prim, "sim:flapIndicatorDeg", pointer)?;
    }
    if let Some(angle) = art.pitch_trim_wheel_rad {
        set_custom_double(prim, "sim:pitchTrimWheelRad", angle)?;
    }
    if let Some(index) = art.pitch_trim_indicator_norm {
        set_custom_double(prim, "sim:pitchTrimIndicatorNorm", index)?;
    }
    let [_, tab, _] = art.trim_tab_rad;
    set_custom_double(prim, "sim:pitchTrimTabDeg", tab.to_degrees())?;
    Ok(())
}
