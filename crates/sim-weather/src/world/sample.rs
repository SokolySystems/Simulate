use glam::DVec3;
use sim_atmosphere::{
    AtmosphereError, AtmosphereSample, CLEAR_RADAR_DBZ, CloudField, DEFAULT_SEA_LEVEL_PRESSURE_PA,
    DEFAULT_VISIBILITY_M, IcingRegime, PrecipitationKind, RunwaySurfaceCondition, WeatherState,
};
use sim_geo::{Geodetic, UtcTime};

use crate::assimilation::{
    assimilate_hazards, assimilate_metars, assimilate_storm_cells, assimilate_tafs,
    assimilate_winds_aloft, blended_humidity, runway_condition_from_notams,
};
use crate::ingest::WeatherFeedBundle;
use crate::storms::evaluate_phenomena;
use crate::synoptic::{SynopticSample, sample_synoptic};
use crate::thermals::sample_thermal_draft;
use crate::thermo::{
    classify_icing, dewpoint_from_t_rh, moist_air_density_kg_m3, moist_speed_of_sound_m_s,
    planetary_composition, precip_rate_from_dbz, radar_dbz_from_precip,
    visibility_from_hydrometeors_m,
};
use crate::world::WeatherWorld;

struct ColumnAccum {
    temp_k: f64,
    pressure_pa: f64,
    slp_pa: f64,
    rh: f64,
    wind: DVec3,
    edr: f64,
    lwc: f64,
    iwc: f64,
    precip_kind: PrecipitationKind,
    precip_rate: f64,
    snow_depth_m: f64,
    aod: f64,
    cape: f64,
    metar_vis: Option<f64>,
    gust_speed: f64,
    feed_dbz: f64,
    feed_flash_rate: f64,
}

impl WeatherWorld {
    pub(super) fn sample_planetary_troposphere(
        &self,
        pos: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let eff_utc = self.effective_utc(utc);
        let syn = sample_synoptic(&self.planet, &self.synoptic, pos, eff_utc);
        let mut acc = self.init_accum(&syn);
        if let Some(feed) = &self.feed {
            apply_feed_layers(feed, pos, eff_utc, &mut acc);
        }
        let storm = evaluate_phenomena(&self.phenomena, pos, eff_utc, acc.temp_k);
        apply_storm_and_clouds(self, pos, utc, eff_utc, &storm, &mut acc);
        Ok(self.finalize_sample(pos, eff_utc, &storm, &acc))
    }

    fn init_accum(&self, syn: &SynopticSample) -> ColumnAccum {
        let slp_pa = self
            .overrides
            .sea_level_pressure_pa
            .unwrap_or(syn.sea_level_pressure_pa);
        let pressure_pa = syn.pressure_pa * (slp_pa / syn.sea_level_pressure_pa.max(1.0));
        ColumnAccum {
            temp_k: syn.temperature_k + self.overrides.temp_offset_k,
            pressure_pa,
            slp_pa,
            rh: self
                .overrides
                .relative_humidity
                .unwrap_or(syn.relative_humidity),
            wind: self.overrides.wind_ned_m_s.unwrap_or(syn.wind_ned_m_s),
            edr: syn.turbulence_edr.max(self.overrides.turbulence_edr),
            lwc: 0.0,
            iwc: 0.0,
            precip_kind: syn.precip_kind,
            precip_rate: syn.precip_rate_mm_h,
            snow_depth_m: self.overrides.snow_depth_m,
            aod: syn
                .aerosol_optical_depth
                .max(self.overrides.aerosol_optical_depth),
            cape: 0.0,
            metar_vis: None,
            gust_speed: self.overrides.gust_m_s,
            feed_dbz: CLEAR_RADAR_DBZ,
            feed_flash_rate: 0.0,
        }
    }

    fn finalize_sample(
        &self,
        pos: &Geodetic,
        eff_utc: UtcTime,
        storm: &crate::storms::StormDelta,
        acc: &ColumnAccum,
    ) -> AtmosphereSample {
        let dewpoint_k = dewpoint_from_t_rh(acc.temp_k, acc.rh);
        let density_kg_m3 =
            moist_air_density_kg_m3(&self.planet, acc.pressure_pa, acc.temp_k, acc.rh);
        let speed_of_sound_m_s =
            moist_speed_of_sound_m_s(&self.planet, acc.pressure_pa, acc.temp_k, acc.rh);
        let composition = planetary_composition(&self.planet, acc.temp_k, acc.pressure_pa, acc.rh);
        let mvd_um = if acc.precip_kind.is_freezing_liquid() {
            65.0
        } else {
            self.overrides.droplet_mvd_um
        };
        let (icing_severity, icing_regime) =
            classify_icing(acc.temp_k, acc.lwc, mvd_um, acc.precip_kind);
        let phys_vis =
            visibility_from_hydrometeors_m(acc.lwc, acc.precip_kind, acc.precip_rate, acc.aod);
        let visibility_m = [Some(phys_vis), acc.metar_vis, self.overrides.visibility_m]
            .into_iter()
            .flatten()
            .fold(DEFAULT_VISIBILITY_M, f64::min);
        let radar_dbz = radar_dbz_from_precip(acc.precip_kind, acc.precip_rate, acc.lwc, acc.iwc)
            .max(storm.radar_dbz)
            .max(acc.feed_dbz);
        let runway_condition = resolve_runway_condition(self, pos, eff_utc, acc);
        let wind_dir = DVec3::new(acc.wind.x, acc.wind.y, 0.0).normalize_or(DVec3::X);
        let gust_ned_m_s = storm.gust_ned_m_s + wind_dir * acc.gust_speed;

        AtmosphereSample {
            temperature_k: acc.temp_k,
            pressure_pa: acc.pressure_pa,
            density_kg_m3,
            speed_of_sound_m_s,
            wind_ned_m_s: acc.wind,
            composition,
            weather: WeatherState {
                gust_ned_m_s,
                turbulence_edr: acc.edr,
                relative_humidity: acc.rh,
                dewpoint_k,
                sea_level_pressure_pa: acc.slp_pa,
                liquid_water_content_kg_m3: acc.lwc,
                ice_water_content_kg_m3: acc.iwc,
                median_volumetric_diameter_um: mvd_um,
                precip_kind: acc.precip_kind,
                precip_rate_mm_h: acc.precip_rate,
                radar_reflectivity_dbz: radar_dbz.max(CLEAR_RADAR_DBZ),
                visibility_m,
                aerosol_optical_depth: acc.aod,
                dust_optical_depth: if acc.precip_kind == PrecipitationKind::Dust {
                    acc.aod
                } else {
                    0.0
                },
                snow_depth_m: acc.snow_depth_m,
                runway_condition,
                icing_severity,
                icing_regime,
                lightning_flash_rate_per_min: storm.lightning_flash_rate.max(acc.feed_flash_rate),
                cape_j_kg: acc.cape,
                surface_wind_20ft_m_s: libm::hypot(acc.wind.x, acc.wind.y),
            },
        }
    }
}

fn apply_feed_layers(
    feed: &WeatherFeedBundle,
    pos: &Geodetic,
    eff_utc: UtcTime,
    acc: &mut ColumnAccum,
) {
    for cube in &feed.nwp_cubes {
        if let Some(nwp) = cube.sample(pos, eff_utc) {
            let w = nwp.domain_weight;
            acc.temp_k = acc.temp_k + (nwp.temperature_k - acc.temp_k) * w;
            acc.pressure_pa = acc.pressure_pa + (nwp.pressure_pa - acc.pressure_pa) * w;
            acc.slp_pa = acc.slp_pa + (nwp.sea_level_pressure_pa - acc.slp_pa) * w;
            acc.rh = acc.rh + (nwp.relative_humidity - acc.rh) * w;
            acc.wind = acc.wind.lerp(nwp.wind_ned_m_s, w);
            acc.lwc = acc.lwc + (nwp.lwc_kg_m3 - acc.lwc) * w;
            acc.iwc = acc.iwc + (nwp.iwc_kg_m3 - acc.iwc) * w;
            acc.edr = acc.edr.max(nwp.turbulence_edr * w);
            acc.snow_depth_m = acc.snow_depth_m.max(nwp.snow_depth_m * w);
            acc.cape = acc.cape.max(nwp.cape_j_kg * w);
            acc.aod = acc.aod.max(nwp.aerosol_optical_depth * w);
            if nwp.precip_rate_mm_h > acc.precip_rate && pos.height_m < 4_500.0 {
                acc.precip_rate = nwp.precip_rate_mm_h * w;
                acc.precip_kind = nwp.precip_kind;
            }
        }
    }
    apply_surface_obs(feed, pos, eff_utc, acc);
    apply_radar_and_cells(feed, pos, eff_utc, acc);
    let (haz_edr, haz_lwc, _) = assimilate_hazards(feed, pos, eff_utc);
    acc.edr = acc.edr.max(haz_edr);
    acc.lwc = acc.lwc.max(haz_lwc);
}

fn apply_surface_obs(
    feed: &WeatherFeedBundle,
    pos: &Geodetic,
    eff_utc: UtcTime,
    acc: &mut ColumnAccum,
) {
    if let Some((w_aloft, t_aloft, w_weight)) =
        assimilate_winds_aloft(&feed.wind_temps, pos, eff_utc)
    {
        acc.wind = acc.wind.lerp(w_aloft, w_weight);
        if let Some(ta) = t_aloft {
            acc.temp_k = acc.temp_k + (ta - acc.temp_k) * (0.65 * w_weight);
        }
    }
    if let Some(m) = assimilate_metars(&feed.metars, pos) {
        let w = m.weight;
        if let Some(tm) = m.temperature_k {
            acc.temp_k = acc.temp_k + (tm - acc.temp_k) * w;
        }
        if let Some(qnh) = m.altim_pa {
            let prev_slp = acc.slp_pa.max(1.0);
            acc.slp_pa = acc.slp_pa + (qnh - acc.slp_pa) * w;
            acc.pressure_pa *= (acc.slp_pa / prev_slp).clamp(0.9, 1.1);
        }
        if let Some(wm) = m.wind_ned_m_s {
            acc.wind = acc.wind.lerp(wm, w);
        }
        acc.gust_speed = acc.gust_speed.max(m.gust_m_s);
        acc.metar_vis = m.visibility_m;
        let (m_rh, _) = blended_humidity(acc.temp_k, m.dewpoint_k, acc.rh);
        acc.rh = acc.rh + (m_rh - acc.rh) * w;
        if let Some((pk, pr)) = m.precip
            && pr > acc.precip_rate
        {
            acc.precip_kind = pk;
            acc.precip_rate = pr;
        }
    }
    if let Some(taf) = assimilate_tafs(&feed.tafs, &feed.metars, pos, eff_utc) {
        let w = taf.weight;
        if let Some(wt) = taf.wind_ned_m_s {
            acc.wind = acc.wind.lerp(wt, w);
        }
        acc.gust_speed = acc.gust_speed.max(taf.gust_m_s);
        if let Some(vis) = taf.visibility_m {
            acc.metar_vis = Some(acc.metar_vis.map_or(vis, |cur| cur.min(vis)));
        }
        if let Some((pk, pr)) = taf.precip
            && pr > acc.precip_rate
        {
            acc.precip_kind = pk;
            acc.precip_rate = pr;
        }
    }
}

fn apply_radar_and_cells(
    feed: &WeatherFeedBundle,
    pos: &Geodetic,
    eff_utc: UtcTime,
    acc: &mut ColumnAccum,
) {
    for grid in &feed.radar_mosaics {
        if let Some(rad) = grid.sample_advected(pos, eff_utc, acc.temp_k) {
            let rate = precip_rate_from_dbz(
                rad.reflectivity_dbz,
                rad.precip_kind == PrecipitationKind::Snow,
            );
            acc.feed_dbz = acc.feed_dbz.max(rad.reflectivity_dbz);
            if rate > acc.precip_rate {
                acc.precip_rate = rate;
                acc.precip_kind = rad.precip_kind;
            }
        }
    }
    let (cell_edr, cell_lwc, cell_flash, cell_precip, cell_dbz) =
        assimilate_storm_cells(&feed.storm_cells, pos, eff_utc, acc.temp_k);
    acc.edr = acc.edr.max(cell_edr);
    acc.lwc = acc.lwc.max(cell_lwc);
    acc.feed_flash_rate = acc.feed_flash_rate.max(cell_flash);
    acc.feed_dbz = acc.feed_dbz.max(cell_dbz);
    if let Some((pk, pr)) = cell_precip
        && pr > acc.precip_rate
    {
        acc.precip_kind = pk;
        acc.precip_rate = pr;
    }
}

fn apply_storm_and_clouds(
    world: &WeatherWorld,
    pos: &Geodetic,
    utc: UtcTime,
    eff_utc: UtcTime,
    storm: &crate::storms::StormDelta,
    acc: &mut ColumnAccum,
) {
    acc.wind += storm.wind_ned_m_s;
    acc.temp_k = (acc.temp_k + storm.temp_delta_k).max(40.0);
    acc.pressure_pa = (acc.pressure_pa + storm.pressure_delta_pa).max(1.0);
    acc.slp_pa = (acc.slp_pa + storm.pressure_delta_pa).max(100.0);
    acc.lwc += storm.lwc_kg_m3;
    acc.iwc += storm.iwc_kg_m3;
    acc.edr = acc.edr.max(storm.turbulence_edr);
    acc.aod += storm.aerosol_od;
    acc.cape = acc.cape.max(storm.cape_j_kg);
    if storm.precip_rate_mm_h > acc.precip_rate {
        acc.precip_rate = storm.precip_rate_mm_h;
        acc.precip_kind = storm.precip_kind;
    }
    for layer in world.sample_layers(pos, utc) {
        if pos.height_m >= f64::from(layer.layer.base_m)
            && pos.height_m <= f64::from(layer.layer.top_m)
        {
            let cov = f64::from(layer.layer.coverage);
            acc.lwc = acc.lwc.max(
                (f64::from(layer.density_kg_m3) + world.overrides.cloud_lwc_kg_m3)
                    * cov
                    * f64::from(1.0 - layer.ice_fraction),
            );
            acc.iwc = acc
                .iwc
                .max(f64::from(layer.density_kg_m3) * cov * f64::from(layer.ice_fraction));
        }
    }
    if world.overrides.precip_kind != PrecipitationKind::None
        && world.overrides.precip_rate_mm_h > acc.precip_rate
    {
        acc.precip_kind = world.overrides.precip_kind;
        acc.precip_rate = world.overrides.precip_rate_mm_h;
    }
    let (thermal_w, thermal_edr) =
        sample_thermal_draft(&world.thermals, pos, eff_utc, world.sun_direction_fixed);
    acc.wind.z += thermal_w;
    acc.edr = acc.edr.max(thermal_edr);
}

fn resolve_runway_condition(
    world: &WeatherWorld,
    pos: &Geodetic,
    eff_utc: UtcTime,
    acc: &ColumnAccum,
) -> RunwaySurfaceCondition {
    world
        .feed
        .as_ref()
        .and_then(|f| runway_condition_from_notams(&f.notams, pos, eff_utc))
        .unwrap_or_else(|| {
            if world.overrides.runway_condition != RunwaySurfaceCondition::Dry {
                world.overrides.runway_condition
            } else if acc.snow_depth_m > 0.02 || acc.precip_kind == PrecipitationKind::Snow {
                RunwaySurfaceCondition::WetSnow
            } else if acc.precip_kind.is_freezing_liquid() {
                RunwaySurfaceCondition::Ice
            } else if acc.precip_rate > 4.0 {
                RunwaySurfaceCondition::StandingWater
            } else if acc.precip_rate > 0.2 {
                RunwaySurfaceCondition::Wet
            } else {
                RunwaySurfaceCondition::Dry
            }
        })
}

pub(super) fn blend_to_upper(
    low: AtmosphereSample,
    high: AtmosphereSample,
    s: f64,
) -> AtmosphereSample {
    let keep = 1.0 - s;
    let p = if low.pressure_pa > 0.0 && high.pressure_pa > 0.0 {
        (low.pressure_pa.ln() * keep + high.pressure_pa.ln() * s).exp()
    } else {
        low.pressure_pa + (high.pressure_pa - low.pressure_pa) * s
    };
    let rho = if low.density_kg_m3 > 0.0 && high.density_kg_m3 > 0.0 {
        (low.density_kg_m3.ln() * keep + high.density_kg_m3.ln() * s).exp()
    } else {
        low.density_kg_m3 + (high.density_kg_m3 - low.density_kg_m3) * s
    };
    AtmosphereSample {
        temperature_k: low.temperature_k + (high.temperature_k - low.temperature_k) * s,
        pressure_pa: p,
        density_kg_m3: rho,
        speed_of_sound_m_s: low.speed_of_sound_m_s
            + (high.speed_of_sound_m_s - low.speed_of_sound_m_s) * s,
        wind_ned_m_s: low.wind_ned_m_s * keep,
        composition: high.composition,
        weather: WeatherState {
            gust_ned_m_s: low.weather.gust_ned_m_s * keep,
            turbulence_edr: low.weather.turbulence_edr * keep,
            relative_humidity: low.weather.relative_humidity * keep,
            dewpoint_k: low.weather.dewpoint_k,
            sea_level_pressure_pa: DEFAULT_SEA_LEVEL_PRESSURE_PA,
            liquid_water_content_kg_m3: low.weather.liquid_water_content_kg_m3 * keep,
            ice_water_content_kg_m3: low.weather.ice_water_content_kg_m3 * keep,
            median_volumetric_diameter_um: low.weather.median_volumetric_diameter_um,
            precip_kind: PrecipitationKind::None,
            precip_rate_mm_h: 0.0,
            radar_reflectivity_dbz: CLEAR_RADAR_DBZ,
            visibility_m: DEFAULT_VISIBILITY_M
                + (low.weather.visibility_m - DEFAULT_VISIBILITY_M) * keep,
            aerosol_optical_depth: low.weather.aerosol_optical_depth * keep,
            dust_optical_depth: low.weather.dust_optical_depth * keep,
            snow_depth_m: 0.0,
            runway_condition: RunwaySurfaceCondition::Dry,
            icing_severity: 0.0,
            icing_regime: IcingRegime::None,
            lightning_flash_rate_per_min: 0.0,
            cape_j_kg: 0.0,
            surface_wind_20ft_m_s: 0.0,
        },
    }
}
