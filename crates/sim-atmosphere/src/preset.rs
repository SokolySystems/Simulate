//! Weather presets, wind conditions, and cloud field contracts shared between
//! flight dynamics (`JSBSim` / atmosphere models) and volumetric sky rendering.

use glam::DVec3;
use sim_geo::{Geodetic, UtcTime};

use crate::{CloudField, CloudKind, CloudSample};

/// High-level weather presets selectable in the Flight Hub or scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WeatherPreset {
    /// Crisp clear sky with light natural horizon haze.
    Clear,
    /// Fair-weather cumulus clouds at ~1,500–2,400 m with bright sunlight.
    #[default]
    FairCumulus,
    /// Scattered multi-level cumulus and high cirrus wisps.
    Scattered,
    /// Broken dramatic cloud deck with rich sun shafts.
    Broken,
    /// Thick stratus overcast with muted sky and light mist.
    Overcast,
    /// Active thunderstorm: dark cumulonimbus, rain, gusting wind, and lightning.
    Storm,
    /// Golden misty dawn/valley fog with low stratus and high humidity haze.
    MistyDawn,
}

impl WeatherPreset {
    /// All weather presets in UI cycling order.
    pub const ALL: [Self; 7] = [
        Self::Clear,
        Self::FairCumulus,
        Self::Scattered,
        Self::Broken,
        Self::Overcast,
        Self::Storm,
        Self::MistyDawn,
    ];

    /// Short uppercase label for Flight Hub chips and HUD readouts.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Clear => "CLEAR SKY",
            Self::FairCumulus => "FAIR CUMULUS",
            Self::Scattered => "SCATTERED",
            Self::Broken => "BROKEN DECK",
            Self::Overcast => "OVERCAST",
            Self::Storm => "THUNDERSTORM",
            Self::MistyDawn => "MISTY VALLEY",
        }
    }

    /// Next preset in UI cycling order.
    #[must_use]
    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL
            .get(idx.wrapping_add(1) % Self::ALL.len())
            .copied()
            .unwrap_or(self)
    }

    /// Previous preset in UI cycling order.
    #[must_use]
    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        let prev = idx.wrapping_add(Self::ALL.len().saturating_sub(1)) % Self::ALL.len();
        Self::ALL.get(prev).copied().unwrap_or(self)
    }

    /// Physical cloud, visibility, and precipitation defaults for this preset.
    #[must_use]
    pub const fn default_conditions(self, wind: WindPreset, exposure_ev: f32) -> WeatherConditions {
        let (ws, gust) = wind.speed_and_gust_m_s();
        let (cover, base, top, kind, cirrus, vis, haze, precip, lightning, dir) =
            self.preset_defaults();
        let wind_speed_m_s = if matches!(self, Self::Storm) && ws < 12.0 {
            12.0
        } else {
            ws
        };
        let gust_m_s = if matches!(self, Self::Storm) && gust < 5.5 {
            5.5
        } else {
            gust
        };
        WeatherConditions {
            preset: self,
            cloud_cover: cover,
            cloud_base_m: base,
            cloud_top_m: top,
            cloud_kind: kind,
            cirrus_cover: cirrus,
            visibility_m: vis,
            haze_density: haze,
            precipitation: precip,
            precip_is_snow: false,
            lightning_intensity: lightning,
            wind_speed_m_s,
            wind_from_deg: dir,
            gust_m_s,
            exposure_ev,
        }
    }

    const fn preset_defaults(self) -> (f32, f32, f32, CloudKind, f32, f32, f32, f32, f32, f32) {
        let (kind, [cover, base, top, cirrus, vis, haze, precip, lightning, dir]) = match self {
            Self::Clear => (
                CloudKind::Cumuliform,
                [0.0, 1_800.0, 2_800.0, 0.06, 65_000.0, 0.10, 0.0, 0.0, 225.0],
            ),
            Self::FairCumulus => (
                CloudKind::Cumuliform,
                [
                    0.38, 1_550.0, 3_250.0, 0.30, 48_000.0, 0.18, 0.0, 0.0, 225.0,
                ],
            ),
            Self::Scattered => (
                CloudKind::Cumuliform,
                [
                    0.52, 1_400.0, 3_600.0, 0.42, 34_000.0, 0.28, 0.0, 0.0, 240.0,
                ],
            ),
            Self::Broken => (
                CloudKind::Cumuliform,
                [
                    0.72, 1_200.0, 3_600.0, 0.38, 22_000.0, 0.36, 0.08, 0.0, 250.0,
                ],
            ),
            Self::Overcast => (
                CloudKind::Stratiform,
                [0.96, 680.0, 2_450.0, 0.12, 7_500.0, 0.62, 0.08, 0.0, 260.0],
            ),
            Self::Storm => (
                CloudKind::Convective,
                [0.98, 520.0, 6_800.0, 0.25, 2_800.0, 0.88, 0.90, 0.85, 265.0],
            ),
            Self::MistyDawn => (
                CloudKind::Stratiform,
                [0.44, 900.0, 1_950.0, 0.50, 4_200.0, 0.92, 0.0, 0.0, 205.0],
            ),
        };
        (
            cover, base, top, kind, cirrus, vis, haze, precip, lightning, dir,
        )
    }
}

/// Surface wind intensity presets selectable in the Flight Hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WindPreset {
    /// Calm air (`0 m/s`, `0 kt`).
    Calm,
    /// Light breeze (`4.5 m/s`, `9 kt`).
    #[default]
    Breeze,
    /// Moderate crosswind/headwind (`9.5 m/s`, `18 kt`).
    Moderate,
    /// Strong wind (`16.0 m/s`, `31 kt`) with noticeable gusts.
    Strong,
    /// Gale-force wind (`24.0 m/s`, `47 kt`) with heavy gusts and whitecaps.
    Gale,
}

impl WindPreset {
    /// All wind presets in UI cycling order.
    pub const ALL: [Self; 5] = [
        Self::Calm,
        Self::Breeze,
        Self::Moderate,
        Self::Strong,
        Self::Gale,
    ];

    /// Short uppercase label for Flight Hub display.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Calm => "CALM 0 KT",
            Self::Breeze => "BREEZE 9 KT",
            Self::Moderate => "MOD 18 KT",
            Self::Strong => "STRONG 31 KT",
            Self::Gale => "GALE 47 KT",
        }
    }

    /// Next preset in UI cycling order.
    #[must_use]
    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL
            .get(idx.wrapping_add(1) % Self::ALL.len())
            .copied()
            .unwrap_or(self)
    }

    /// Previous preset in UI cycling order.
    #[must_use]
    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        let prev = idx.wrapping_add(Self::ALL.len().saturating_sub(1)) % Self::ALL.len();
        Self::ALL.get(prev).copied().unwrap_or(self)
    }

    /// Mean surface wind speed and gust amplitude in metres per second.
    #[must_use]
    pub const fn speed_and_gust_m_s(self) -> (f32, f32) {
        match self {
            Self::Calm => (0.0, 0.0),
            Self::Breeze => (4.5, 1.0),
            Self::Moderate => (9.5, 2.5),
            Self::Strong => (16.0, 4.5),
            Self::Gale => (24.0, 7.0),
        }
    }
}

/// Complete physical and visual weather state for a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherConditions {
    /// Active weather preset label.
    pub preset: WeatherPreset,
    /// Volumetric cloud coverage `[0.0 ..= 1.0]`.
    pub cloud_cover: f32,
    /// Primary cloud layer base altitude MSL (metres).
    pub cloud_base_m: f32,
    /// Primary cloud layer top altitude MSL (metres).
    pub cloud_top_m: f32,
    /// Dominant cloud genus.
    pub cloud_kind: CloudKind,
    /// High-altitude cirrus wisp coverage `[0.0 ..= 1.0]`.
    pub cirrus_cover: f32,
    /// Horizontal meteorological visibility (metres).
    pub visibility_m: f32,
    /// Aerosol/humidity turbidity multiplier `[0.0 ..= 1.0]`.
    pub haze_density: f32,
    /// Precipitation intensity `[0.0 ..= 1.0]`.
    pub precipitation: f32,
    /// Snow vs rain particle shading toggle.
    pub precip_is_snow: bool,
    /// Storm lightning flash activity `[0.0 ..= 1.0]`.
    pub lightning_intensity: f32,
    /// Mean wind speed in metres per second (`0.0 ..= 40.0`).
    pub wind_speed_m_s: f32,
    /// Meteorological wind-from direction in degrees (`0°` = from North, `90°` = from East).
    pub wind_from_deg: f32,
    /// Peak gust deviation in metres per second.
    pub gust_m_s: f32,
    /// User exposure bias in EV (`-2.0 ..= +2.0`).
    pub exposure_ev: f32,
}

impl Default for WeatherConditions {
    fn default() -> Self {
        WeatherPreset::Clear.default_conditions(WindPreset::Breeze, 0.0)
    }
}

impl WeatherConditions {
    /// Clamps every field to finite, physically valid bounds.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let safe = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
        let base = safe(self.cloud_base_m, 1_500.0).clamp(200.0, 12_000.0);
        let top = safe(self.cloud_top_m, 3_000.0).clamp(base + 250.0, 16_000.0);
        Self {
            preset: self.preset,
            cloud_cover: safe(self.cloud_cover, 0.0).clamp(0.0, 1.0),
            cloud_base_m: base,
            cloud_top_m: top,
            cloud_kind: self.cloud_kind,
            cirrus_cover: safe(self.cirrus_cover, 0.0).clamp(0.0, 1.0),
            visibility_m: safe(self.visibility_m, 36_000.0).clamp(500.0, 120_000.0),
            haze_density: safe(self.haze_density, 0.15).clamp(0.0, 1.0),
            precipitation: safe(self.precipitation, 0.0).clamp(0.0, 1.0),
            precip_is_snow: self.precip_is_snow,
            lightning_intensity: safe(self.lightning_intensity, 0.0).clamp(0.0, 1.0),
            wind_speed_m_s: safe(self.wind_speed_m_s, 4.5).clamp(0.0, 40.0),
            wind_from_deg: safe(self.wind_from_deg, 225.0).rem_euclid(360.0),
            gust_m_s: safe(self.gust_m_s, 0.0).clamp(0.0, 18.0),
            exposure_ev: safe(self.exposure_ev, 0.0).clamp(-2.0, 2.0),
        }
    }

    /// Koschmieder optical extinction coefficient per metre (`3.912 / visibility_m`).
    #[must_use]
    pub fn extinction_per_m(self) -> f64 {
        let c = self.sanitized();
        3.912 / f64::from(c.visibility_m)
    }

    /// Deterministic surface/low-altitude wind vector in local North-East-Down (`m/s`),
    /// modulated smoothly by multi-frequency gusts at simulation time `time_s`.
    #[must_use]
    pub fn wind_ned_m_s(self, time_s: f64) -> DVec3 {
        let c = self.sanitized();
        let t = if time_s.is_finite() { time_s } else { 0.0 };
        let gust_wave = 0.55 * (t * 0.43).sin() + 0.30 * (t * 1.17).cos() + 0.15 * (t * 2.71).sin();
        let speed = (f64::from(c.wind_speed_m_s) + f64::from(c.gust_m_s) * gust_wave).max(0.0);
        let dir_wave = 0.08 * (t * 0.29).sin();
        // Meteorological wind-from `theta`: air blows toward `theta + 180 deg`.
        let from_rad = f64::from(c.wind_from_deg).to_radians() + dir_wave;
        DVec3::new(-speed * from_rad.cos(), -speed * from_rad.sin(), 0.0)
    }
}

impl CloudField for WeatherConditions {
    fn sample(&self, _position: &Geodetic, _utc: UtcTime) -> Option<CloudSample> {
        let c = self.sanitized();
        if c.cloud_cover <= 0.005 {
            return None;
        }
        Some(CloudSample {
            coverage: c.cloud_cover,
            base_m: c.cloud_base_m,
            top_m: c.cloud_top_m,
            kind: c.cloud_kind,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_weather_presets_sanitize_into_valid_physical_bounds() {
        for preset in WeatherPreset::ALL {
            for wind in WindPreset::ALL {
                let cond = preset.default_conditions(wind, 0.5).sanitized();
                assert!((0.0..=1.0).contains(&cond.cloud_cover));
                assert!(cond.cloud_top_m > cond.cloud_base_m);
                assert!(cond.visibility_m >= 500.0);
                assert!(cond.extinction_per_m() > 0.0);
                let sample = cond.sample(
                    &Geodetic::from_degrees(46.7, 7.9, 1000.0),
                    UtcTime::from_unix_seconds(0.0),
                );
                if preset == WeatherPreset::Clear {
                    assert!(sample.is_none());
                } else {
                    assert!(sample.is_some());
                }
            }
        }
    }

    #[test]
    fn wind_from_north_blows_southward_in_ned() {
        let mut cond = WeatherPreset::Clear.default_conditions(WindPreset::Moderate, 0.0);
        cond.wind_from_deg = 0.0;
        cond.gust_m_s = 0.0;
        let ned = cond.wind_ned_m_s(0.0);
        assert!(ned.x < -9.0, "expected southward (-N) flow, got {ned:?}");
        assert!(ned.y.abs() < 1e-6);
        assert_eq!(ned.z, 0.0);
    }

    #[test]
    fn preset_cycles_cover_all_variants() {
        let mut p = WeatherPreset::Clear;
        for _ in 0..WeatherPreset::ALL.len() {
            p = p.next();
        }
        assert_eq!(p, WeatherPreset::Clear);
        assert_eq!(p.prev().next(), p);

        let mut w = WindPreset::Calm;
        for _ in 0..WindPreset::ALL.len() {
            w = w.next();
        }
        assert_eq!(w, WindPreset::Calm);
        assert_eq!(w.prev().next(), w);
    }
}
