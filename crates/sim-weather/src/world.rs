//! Authoritative 4D weather truth engine (`WeatherWorld`) unifying planetary
//! thermodynamics, 60-layer NWP cubes, AWC METAR/TAF/PIREP/SIGMET/WindTemp,
//! NEXRAD mosaics, convective/tropical storms, thermals, and FAA NOTAMs.

use glam::DVec3;
use sim_atmosphere::{
    AtmosphereContent, AtmosphereError, AtmosphereField, AtmosphereSample, CloudField,
    CloudLayerSample, CloudSample, FullColumnAtmosphere, MarsAtmosphere, PrecipitationKind,
    RunwaySurfaceCondition, feed_f64s, feed_kind, feed_u64,
};
use sim_geo::{Geodetic, UtcTime};

use crate::assimilation::{
    horizontal_distance_m, metar_cloud_layers, storm_cell_cloud_layers, taf_cloud_layers,
};
use crate::ingest::WeatherFeedBundle;
use crate::ingest::notam::NotamRecord;
use crate::planet::PlanetaryAtmosphereSpec;
use crate::storms::{WeatherPhenomenon, phenomenon_cloud_layers};
use crate::synoptic::{SynopticConfig, synoptic_cloud_layers};
use crate::thermals::ThermalConfig;

mod sample;

const WEATHER_FADE_START_M: f64 = 32_000.0;
const WEATHER_FADE_END_M: f64 = 50_000.0;

/// Uniform user-controlled surface & layer weather overrides (e.g. Custom preset).
#[derive(Debug, Clone, PartialEq)]
pub struct UniformWeatherOverrides {
    /// Target QNH / sea-level pressure, pascals (`None` = follow synoptic/feed).
    pub sea_level_pressure_pa: Option<f64>,
    /// Temperature offset from standard/synoptic, kelvin.
    pub temp_offset_k: f64,
    /// Relative humidity override (`0..=1`).
    pub relative_humidity: Option<f64>,
    /// Mean wind override (NED, m/s).
    pub wind_ned_m_s: Option<DVec3>,
    /// Peak gust speed along wind vector, m/s.
    pub gust_m_s: f64,
    /// Additional turbulence EDR (`m^(2/3)/s`).
    pub turbulence_edr: f64,
    /// Minimum meteorological visibility, metres.
    pub visibility_m: Option<f64>,
    /// Cloud decks imposed globally or regionally.
    pub cloud_layers: Vec<CloudLayerSample>,
    /// Precipitation kind override.
    pub precip_kind: PrecipitationKind,
    /// Precipitation rate override, `mm/h`.
    pub precip_rate_mm_h: f64,
    /// Snowpack depth, metres.
    pub snow_depth_m: f64,
    /// Runway surface contamination override.
    pub runway_condition: RunwaySurfaceCondition,
    /// Aerosol optical depth floor.
    pub aerosol_optical_depth: f64,
    /// Extra supercooled/cloud LWC inside clouds, `kg/m³`.
    pub cloud_lwc_kg_m3: f64,
    /// Droplet median volumetric diameter, micrometres.
    pub droplet_mvd_um: f64,
}

impl Default for UniformWeatherOverrides {
    fn default() -> Self {
        Self::NONE
    }
}

impl UniformWeatherOverrides {
    /// No overrides; pure synoptic/gateway state.
    pub const NONE: Self = Self {
        sea_level_pressure_pa: None,
        temp_offset_k: 0.0,
        relative_humidity: None,
        wind_ned_m_s: None,
        gust_m_s: 0.0,
        turbulence_edr: 0.0,
        visibility_m: None,
        cloud_layers: Vec::new(),
        precip_kind: PrecipitationKind::None,
        precip_rate_mm_h: 0.0,
        snow_depth_m: 0.0,
        runway_condition: RunwaySurfaceCondition::Dry,
        aerosol_optical_depth: 0.0,
        cloud_lwc_kg_m3: 0.0,
        droplet_mvd_um: 20.0,
    };
}

/// Complete 4D atmospheric & meteorological truth model for a simulation run.
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherWorld {
    /// Planetary constants (`Earth` in Phase 1; `Mars`/`Titan`/`Venus` extensible).
    pub planet: PlanetaryAtmosphereSpec,
    /// Global baroclinic & jet-stream background.
    pub synoptic: SynopticConfig,
    /// Optional external/synthetic gateway feed bundle.
    pub feed: Option<WeatherFeedBundle>,
    /// Active convective, cyclone, microburst, squall, and dust phenomena.
    pub phenomena: Vec<WeatherPhenomenon>,
    /// Solar thermal & convective boundary layer settings.
    pub thermals: ThermalConfig,
    /// Optional uniform operator weather controls.
    pub overrides: UniformWeatherOverrides,
    /// When `Some(t)`, weather advection & lifecycle freeze at `t` regardless of query `utc`.
    pub frozen_utc: Option<UtcTime>,
    /// Current Sun direction in body-fixed axes for solar thermal heating.
    pub sun_direction_fixed: Option<DVec3>,
    /// Whether this instance represents exact clear ICAO standard air with zero perturbations.
    pub is_clear_isa: bool,
    revision: u64,
}

impl Default for WeatherWorld {
    fn default() -> Self {
        Self::clear_earth()
    }
}

impl WeatherWorld {
    /// Calm, dry, ICAO standard Earth atmosphere (`WeatherPreset::ClearIsa`).
    #[must_use]
    pub fn clear_earth() -> Self {
        Self {
            planet: PlanetaryAtmosphereSpec::EARTH,
            synoptic: SynopticConfig::CALM_STANDARD,
            feed: None,
            phenomena: Vec::new(),
            thermals: ThermalConfig::NONE,
            overrides: UniformWeatherOverrides::NONE,
            frozen_utc: None,
            sun_direction_fixed: None,
            is_clear_isa: true,
            revision: 1,
        }
    }

    /// Planetary baseline for Mars (`MARS_IAU`) with optional dust-storm phenomena.
    #[must_use]
    pub fn mars_baseline() -> Self {
        Self {
            planet: PlanetaryAtmosphereSpec::MARS,
            synoptic: SynopticConfig {
                slp_amplitude_pa: 18.0,
                jet_core_m_s: 28.0,
                base_humidity: 0.0,
                base_aerosol_od: 0.35,
                qnh_bias_pa: 0.0,
                temp_bias_k: 0.0,
                wave_drift_deg_per_h: 0.6,
                reference_utc_s: 0.0,
            },
            feed: None,
            phenomena: Vec::new(),
            thermals: ThermalConfig::NONE,
            overrides: UniformWeatherOverrides::NONE,
            frozen_utc: None,
            sun_direction_fixed: None,
            is_clear_isa: false,
            revision: 1,
        }
    }

    /// Planetary baseline for Titan (`N2 + CH4` cryogenic weather).
    #[must_use]
    pub fn titan_baseline() -> Self {
        Self {
            planet: PlanetaryAtmosphereSpec::TITAN,
            synoptic: SynopticConfig {
                slp_amplitude_pa: 450.0,
                jet_core_m_s: 32.0,
                base_humidity: 0.55,
                base_aerosol_od: 0.45,
                qnh_bias_pa: 0.0,
                temp_bias_k: 0.0,
                wave_drift_deg_per_h: 0.2,
                reference_utc_s: 0.0,
            },
            feed: None,
            phenomena: Vec::new(),
            thermals: ThermalConfig::NONE,
            overrides: UniformWeatherOverrides::NONE,
            frozen_utc: None,
            sun_direction_fixed: None,
            is_clear_isa: false,
            revision: 1,
        }
    }

    /// Monotonic revision bumped whenever weather configuration or feed changes.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Replaces the active gateway feed bundle and bumps [`Self::revision`].
    pub fn set_feed_bundle(&mut self, bundle: Option<WeatherFeedBundle>) {
        self.feed = bundle;
        self.is_clear_isa = false;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Appends a phenomenon and bumps [`Self::revision`].
    pub fn push_phenomenon(&mut self, phenomenon: WeatherPhenomenon) {
        self.phenomena.push(phenomenon);
        self.is_clear_isa = false;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Updates Sun direction used by solar thermal calculations.
    pub fn set_sun_direction(&mut self, sun_fixed: Option<DVec3>) {
        self.sun_direction_fixed = sun_fixed;
    }

    /// Effective evaluation timestamp (honors [`Self::frozen_utc`]).
    #[must_use]
    pub fn effective_utc(&self, utc: UtcTime) -> UtcTime {
        self.frozen_utc.unwrap_or(utc)
    }

    /// Unambiguous inherent atmospheric sampler delegating to [`AtmosphereField::sample`].
    pub fn sample_air(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        AtmosphereField::sample(self, position, utc)
    }

    /// Unambiguous inherent cloud sampler delegating to [`CloudField::sample`].
    #[must_use]
    pub fn sample_cloud(&self, position: &Geodetic, utc: UtcTime) -> Option<CloudSample> {
        CloudField::sample(self, position, utc)
    }

    /// Samples a vertical column at `levels_m` MSL over `(lat_rad, lon_rad)`.
    pub fn sample_column_profile(
        &self,
        lat_rad: f64,
        lon_rad: f64,
        utc: UtcTime,
        levels_m: &[f64],
    ) -> Result<Vec<(f64, AtmosphereSample)>, AtmosphereError> {
        let mut out = Vec::with_capacity(levels_m.len());
        for &h in levels_m {
            let pos = Geodetic {
                lat_rad,
                lon_rad,
                height_m: h,
            };
            out.push((h, self.sample_air(&pos, utc)?));
        }
        Ok(out)
    }

    /// Instantaneous storm lightning flash intensity (`0..=1`) at `(pos, utc)`.
    #[must_use]
    pub fn lightning_flash_intensity(&self, pos: &Geodetic, utc: UtcTime) -> f32 {
        let Ok(sample) = self.sample_air(pos, utc) else {
            return 0.0;
        };
        let rate = sample.weather.lightning_flash_rate_per_min;
        if rate <= 0.1 {
            return 0.0;
        }
        let period_s = (60.0_f64 / rate).max(1.5);
        let phase = (utc.unix_seconds() / period_s).fract();
        if phase < 0.08 {
            libm::sin(std::f64::consts::PI * (phase / 0.08)) as f32
        } else {
            0.0
        }
    }

    /// Active NOTAMs within `radius_m` of `pos` at `utc`.
    #[must_use]
    pub fn active_notams_near(
        &self,
        pos: &Geodetic,
        radius_m: f64,
        utc: UtcTime,
    ) -> Vec<NotamRecord> {
        let Some(feed) = &self.feed else {
            return Vec::new();
        };
        let t_s = self.effective_utc(utc).unix_seconds().round() as i64;
        feed.notams
            .iter()
            .filter(|n| {
                t_s >= n.start_time
                    && n.end_time.is_none_or(|e| t_s <= e)
                    && horizontal_distance_m(pos, n.lat, n.lon) <= radius_m + n.radius_m
            })
            .cloned()
            .collect()
    }
}

impl AtmosphereField for WeatherWorld {
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        if self.is_clear_isa && self.planet.body == sim_geo::BodyEllipsoid::WGS84 {
            return FullColumnAtmosphere::new().sample(position, utc);
        }
        if self.planet.body == sim_geo::BodyEllipsoid::MARS_IAU && position.height_m >= 95_000.0 {
            return MarsAtmosphere::new().sample(position, utc);
        }
        if self.planet.body == sim_geo::BodyEllipsoid::WGS84
            && position.height_m >= WEATHER_FADE_END_M
        {
            return FullColumnAtmosphere::new().sample(position, utc);
        }
        let mut s = self.sample_planetary_troposphere(position, utc)?;
        if self.planet.body == sim_geo::BodyEllipsoid::WGS84
            && position.height_m > WEATHER_FADE_START_M
        {
            let upper = FullColumnAtmosphere::new().sample(position, utc)?;
            let t = ((position.height_m - WEATHER_FADE_START_M)
                / (WEATHER_FADE_END_M - WEATHER_FADE_START_M))
                .clamp(0.0, 1.0);
            s = sample::blend_to_upper(s, upper, t * t * (3.0 - 2.0 * t));
        }
        Ok(s)
    }
}

impl CloudField for WeatherWorld {
    fn sample(&self, position: &Geodetic, utc: UtcTime) -> Option<CloudSample> {
        self.sample_layers(position, utc)
            .into_iter()
            .max_by(|a, b| a.layer.coverage.total_cmp(&b.layer.coverage))
            .map(|l| l.layer)
    }

    fn sample_layers(&self, position: &Geodetic, utc: UtcTime) -> Vec<CloudLayerSample> {
        if self.is_clear_isa {
            return Vec::new();
        }
        let eff_utc = self.effective_utc(utc);
        let mut out = Vec::new();
        out.extend(self.overrides.cloud_layers.iter().copied());
        out.extend(synoptic_cloud_layers(
            &self.planet,
            &self.synoptic,
            position,
            eff_utc,
        ));
        if let Some(feed) = &self.feed {
            for cube in &feed.nwp_cubes {
                out.extend(cube.sample_cloud_layers(position));
            }
            out.extend(metar_cloud_layers(&feed.metars, position));
            out.extend(taf_cloud_layers(
                &feed.tafs,
                &feed.metars,
                position,
                eff_utc,
            ));
            out.extend(storm_cell_cloud_layers(
                &feed.storm_cells,
                position,
                eff_utc,
            ));
        }
        out.extend(phenomenon_cloud_layers(&self.phenomena, position, eff_utc));
        out.sort_by(|a, b| a.layer.base_m.total_cmp(&b.layer.base_m));
        out
    }
}

impl AtmosphereContent for WeatherWorld {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        feed_kind(f, "sim-weather-world-v1");
        feed_kind(f, self.planet.name);
        feed_u64(f, u64::from(self.is_clear_isa));
        feed_u64(f, self.revision);
        feed_f64s(
            f,
            &[
                self.synoptic.slp_amplitude_pa,
                self.synoptic.jet_core_m_s,
                self.synoptic.base_humidity,
                self.synoptic.qnh_bias_pa,
                self.synoptic.temp_bias_k,
                self.frozen_utc.map_or(f64::NAN, |u| u.unix_seconds()),
            ],
        );
    }
}
