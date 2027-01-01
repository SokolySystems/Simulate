//! Rain on exterior paint. The film is independent of wiper and canopy effects.
use super::{AircraftInstance, PackedDraw, PartRole};
use crate::{UsdAircraftAsset, UsdMeshPart};

/// A visual proxy for water remaining on slow or parked aircraft. Precipitation
/// codes follow WeatherRenderFrame. Freezing precipitation uses separate optics.
pub(crate) fn retained(weather: &sim_render::WeatherRenderFrame) -> f32 {
    let rate = weather.precip_rate_mm_h;
    let speed = weather.airspeed_m_s;
    if !matches!(weather.precip_kind, 1 | 5)
        || !rate.is_finite()
        || !speed.is_finite()
        || rate <= 0.05
    {
        return 0.;
    }
    let shear = (1. - speed.abs() / 32.).clamp(0., 1.);
    (rate / 8.).min(1.).sqrt() * shear
}

pub(super) struct Coat {
    sheet: f32,
    rotating: f32,
}

impl Coat {
    pub(super) fn new(_asset: &UsdAircraftAsset, flight: &AircraftInstance, wet: f32) -> Self {
        #[cfg(feature = "survey-light")]
        let wet = _asset.survey_water.unwrap_or(wet);
        let sheet = if flight.ownship && wet.is_finite() {
            wet.clamp(0., 1.)
        } else {
            0.
        };
        let rpm = flight.articulation.propeller_rpm.abs() as f32;
        Self {
            sheet,
            rotating: sheet * (1. - rpm / 275.).clamp(0., 1.),
        }
    }

    pub(super) fn apply(&self, draw: &mut PackedDraw, part: &UsdMeshPart) {
        if self.sheet <= 0. || draw.translucent {
            return;
        }
        let Some(path) = part.prim_path.strip_prefix("/C172/") else {
            return;
        };
        let fraction = match part.role {
            PartRole::PropellerBlades | PartRole::PropellerSpinner => self.rotating,
            PartRole::NoseCowling => {
                // A shared role covers the visible engine behind the apertures.
                // Keep the ducts, wiring, fins, belt and exhaust dry.
                if path.starts_with("Airframe/NoseBowl/")
                    && !matches!(
                        path.rsplit('/').next(),
                        Some("WhitePaint" | "ChinButtons" | "Lip" | "Enamel")
                    )
                {
                    return;
                }
                if path.starts_with("Airframe/CowlHardware/") && !path.ends_with("ServiceDoor") {
                    return;
                }
                self.sheet
            }
            PartRole::CabinExterior
            | PartRole::WingStructure
            | PartRole::WingStrut
            | PartRole::FlapLeft
            | PartRole::FlapRight
            | PartRole::AileronLeft
            | PartRole::AileronRight
            | PartRole::Elevator
            | PartRole::Rudder => self.sheet,
            _ => return,
        };
        let [_, water, _, lamp] = &mut draw.uniform.lamp;
        if *lamp < 0. && fraction.is_finite() {
            *water = fraction;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_render::WeatherRenderFrame;

    #[test]
    fn only_liquid_rain_accumulates_on_slow_paint() {
        let mut weather = WeatherRenderFrame {
            precip_rate_mm_h: 8.,
            windshield_wetness: 1.,
            ..WeatherRenderFrame::CLEAR
        };
        for kind in 0..=6 {
            weather.precip_kind = kind;
            assert_eq!(
                retained(&weather),
                if matches!(kind, 1 | 5) { 1. } else { 0. }
            );
        }
        weather.precip_kind = 1;
        weather.airspeed_m_s = 16.;
        assert_eq!(retained(&weather), 0.5);
        weather.airspeed_m_s = 32.;
        assert_eq!(retained(&weather), 0.);
        weather.precip_rate_mm_h = f32::NAN;
        assert_eq!(retained(&weather), 0.);
    }

    fn uniform_probe(
        asset: UsdAircraftAsset,
        own: bool,
        rpm: f64,
        rain: f32,
    ) -> Result<(), String> {
        use super::super::tests::{aircraft_at, library, slot, stamp_looking_north_at};
        use super::super::{AircraftSlotView, pack_slot_draws};
        use crate::SlotCameraRole;
        use glam::DVec3;
        let target = sim_geo::Geodetic::from_degrees(40.69, -74.17, 300.);
        let stamp = stamp_looking_north_at(&target);
        let view = AircraftSlotView {
            stamp: &stamp,
            sun_enu: DVec3::Z,
            daylight: 1.,
            ownship_role: SlotCameraRole::External,
            slot: slot(0),
            shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
            hide_cockpit_controls: false,
            wipers_on_glass: false,
            rain,
        };
        let mut airplane = aircraft_at(&target, own);
        airplane.articulation.propeller_rpm = rpm;
        let amount = if own { rain } else { 0. };
        let flash = if cfg!(feature = "survey-light") && own {
            -2.
        } else {
            -1.
        };
        let lib = library(asset);
        let draws = pack_slot_draws(&lib, &[airplane], None, &view);
        let mut coverage = [false; 4];
        let [paint, engine, prop, cabin] = &mut coverage;
        for draw in draws {
            let part = lib
                .get(draw.asset)
                .and_then(|a| a.parts().get(draw.part_index))
                .ok_or_else(|| "invalid part".to_owned())?;
            let (checked, level) = match part.prim_path.as_str() {
                "/C172/Airframe/NoseBowl/WhitePaint" => (&mut *paint, amount),
                "/C172/Airframe/NoseBowl/CoolingFins" => (&mut *engine, 0.),
                "/C172/Powerplant/PropellerHub/Spinner" => {
                    (&mut *prop, if rpm >= 275. { 0. } else { amount })
                }
                "/C172/Cabin/Controls/Trim/HardRubber" => (&mut *cabin, 0.),
                _ => continue,
            };
            *checked = true;
            let [_, water, _, mode] = draw.uniform.lamp;
            assert_eq!((water, mode), (level, flash), "{}", part.prim_path);
        }
        assert!(coverage.into_iter().all(|v| v), "{coverage:?}");
        Ok(())
    }

    #[test]
    fn droplets_are_local_to_exposed_finish_and_shed_by_the_running_hub() -> Result<(), String> {
        for (own, rpm, rain) in [
            (true, 0., 0.),
            (true, 0., 0.9),
            (true, 750., 0.9),
            (false, 0., 0.9),
        ] {
            let asset = UsdAircraftAsset::embedded_n642sp().map_err(|e| e.to_string())?;
            #[cfg(feature = "survey-light")]
            let asset = {
                let mut asset = asset;
                asset.set_survey_flash_range_m(0.63);
                asset
            };
            uniform_probe(asset, own, rpm, rain)?;
        }
        Ok(())
    }
}
