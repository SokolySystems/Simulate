//! Live astronomical sky evaluated from the dynamics ephemeris first and falling back to
//! `Navigate`'s analytic ephemeris outside SPK coverage: Sun, Moon, eclipses, Earth's
//! shadow, twilight, and the bright starfield, evaluated each frame for the truth scene,
//! the instrument maps' relief lighting, and the fallback `GlobeScene`.

use glam::DVec3;
use sim_atmosphere::{WeatherConditions, WeatherPreset, WindPreset};
use sim_core::SimInstant;
use sim_geo::BodyEllipsoid;
use sim_maplibre::{
    AtmosphereQuality, CelestialDisc, CelestialEarthShadow, CelestialStar, RegionalWeatherMap,
};
use sim_navigate::{CelestialClock, CelestialFrame, ReferenceBody, SkyTimeMode, StarSkySample};
use sim_render::{EnvironmentFrame, Fog};
use sim_scenario::ScenarioProfile;

use crate::atmosphere_rig::{AtmosphereRig, CachedRegionalWeather, refresh_regional_cache};
use crate::environment::environment_frame;
use crate::esc_menu::{MenuCommand, Step};
use crate::flight::Flight;

#[cfg(test)]
mod tests;

/// One frame's sky for the renderers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyFrame<'a> {
    /// Sun, twilight, atmosphere, and fog: what every renderer lights and fogs the world by.
    pub environment: EnvironmentFrame,
    /// What only the truth scene draws on top, or `None` to light it by the Sun alone.
    pub bodies: Option<SkyBodies<'a>>,
    /// Active physical atmosphere preset state for Hillaire sky, clouds, and exposure.
    pub atmosphere: WeatherConditions,
    /// Volumetric clouds and post-processing quality tier.
    pub atmosphere_quality: AtmosphereQuality,
    /// Optional spatially varying regional radar/weather field uploaded to GPU `weather_2d`.
    pub regional_weather: Option<&'a RegionalWeatherMap>,
}

/// The Moon, Earth's shadow, and the stars for the truth scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyBodies<'a> {
    /// Lunar disc, when the Moon is drawn.
    pub moon: Option<CelestialDisc>,
    /// Earth's shadow, during a lunar eclipse.
    pub earth_shadow: Option<CelestialEarthShadow>,
    /// Replacement star list; `None` keeps the stars already uploaded.
    pub stars: Option<&'a [CelestialStar]>,
    /// Whether the sky evaluation fell back to `Navigate`'s analytic ephemeris outside SPK coverage.
    pub used_analytic_fallback: bool,
}

impl SkyFrame<'static> {
    /// A sky over `body` lit only by the Sun in a given direction.
    #[must_use]
    pub fn fixed_sun(body: BodyEllipsoid, sun_direction_ecef: DVec3) -> Self {
        Self {
            environment: environment_frame(
                &CelestialFrame::with_sun(sun_direction_ecef, 0.0),
                body,
            ),
            bodies: None,
            atmosphere: WeatherPreset::Clear.default_conditions(WindPreset::Breeze, 0.0),
            atmosphere_quality: AtmosphereQuality::High,
            regional_weather: None,
        }
    }
}

impl<'a> SkyFrame<'a> {
    /// Returns a copy of this sky frame carrying explicit `weather` and `quality` settings.
    #[cfg(test)]
    #[must_use]
    pub fn with_weather(mut self, weather: WeatherConditions, quality: AtmosphereQuality) -> Self {
        self.atmosphere = weather.sanitized();
        self.atmosphere_quality = quality;
        self
    }

    /// Attaches a regional weather / NEXRAD precipitation texture to this sky frame.
    #[cfg(test)]
    #[must_use]
    pub const fn with_regional_weather(mut self, map: &'a RegionalWeatherMap) -> Self {
        self.regional_weather = Some(map);
        self
    }
}

#[cfg(any(test, not(target_arch = "wasm32")))]
impl SkyFrame<'static> {
    /// [`Self::fixed_sun`] with the scenario world's body and Sun.
    #[must_use]
    pub fn of_world(world: sim_scenario::ScenarioWorld) -> Self {
        Self::fixed_sun(world.body(), world.sun_direction_ecef())
    }
}

/// Minimum interval (`s`) and observer displacement (`m²`) before recomputing ephemeris.
const EPHEMERIS_MIN_DT_S: f64 = 0.10;
const EPHEMERIS_MAX_MOVE_M2: f64 = 500.0 * 500.0;

#[derive(Debug, Clone)]
struct CachedSkyEval {
    mode: SkyTimeMode,
    body: ReferenceBody,
    profile: Option<ScenarioProfile>,
    base_utc_s: Option<f64>,
    observer_fixed_m: DVec3,
    elapsed_s: f64,
    live_wall_utc_s: f64,
    frame: CelestialFrame,
}

/// Owns the ephemeris clock, [`SkyTimeMode`], [`AtmosphereRig`], and starfield.
#[derive(Debug, Default)]
pub struct SkyRig {
    clock: CelestialClock,
    mode: SkyTimeMode,
    atmosphere: AtmosphereRig,
    stars: Vec<CelestialStar>,
    cached: Option<CachedSkyEval>,
    regional_cache: Option<CachedRegionalWeather>,
}

impl SkyRig {
    /// A rig following [`SkyTimeMode::Auto`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The active time mode.
    #[must_use]
    pub const fn mode(&self) -> SkyTimeMode {
        self.mode
    }

    /// The active Hillaire atmosphere, wind, and exposure controller.
    #[must_use]
    pub const fn atmosphere(&self) -> &AtmosphereRig {
        &self.atmosphere
    }

    /// Applies atmosphere, wind, or exposure menu commands; returns `true` when handled.
    pub fn apply_atmosphere_command(&mut self, command: MenuCommand) -> bool {
        match command {
            MenuCommand::Atmosphere(step) => {
                let preset = self.atmosphere.step_weather(step);
                tracing::info!(preset = preset.label(), "selected atmosphere preset");
                true
            }
            MenuCommand::AtmosphereWind(step) => {
                let wind = self.atmosphere.step_wind(step);
                tracing::info!(wind = wind.label(), "selected atmosphere wind preset");
                true
            }
            MenuCommand::Exposure(step) => {
                let ev = self.atmosphere.step_exposure(step);
                tracing::info!(exposure_ev = ev, "adjusted exposure bias");
                true
            }
            _ => false,
        }
    }

    /// Sets the active time mode, invalidating cached ephemeris when it changes.
    pub fn set_mode(&mut self, mode: SkyTimeMode) {
        if self.mode != mode {
            self.mode = mode;
            self.cached = None;
        }
    }

    /// Cycles the time mode (`Auto → Live UTC → Dawn → Noon → Dusk → Night`).
    pub fn cycle(&mut self, step: Step) -> SkyTimeMode {
        self.mode = match step {
            Step::Next => self.mode.next(),
            Step::Prev => self.mode.prev(),
        };
        self.mode
    }

    /// The sky over `observer_fixed_m` at the flight's instant, with stars attached only on
    /// the frames the clock refreshes them (every two seconds of sky time).
    #[cfg_attr(not(test), allow(dead_code, reason = "used by sky_rig unit tests"))]
    pub fn evaluate(
        &mut self,
        flight: &Flight,
        observer_fixed_m: DVec3,
        live_wall_utc_s: f64,
    ) -> SkyFrame<'_> {
        self.evaluate_for_view(flight, observer_fixed_m, live_wall_utc_s, false)
    }

    /// Evaluates sky and volumetric weather using `camera`'s exact pose and camera-relative airflow.
    pub fn evaluate_for_camera(
        &mut self,
        flight: &Flight,
        camera: &sim_render::Camera,
        live_wall_utc_s: f64,
        is_cockpit_view: bool,
    ) -> SkyFrame<'_> {
        let mut sky = self.evaluate_for_view(
            flight,
            camera.pose.position_ecef,
            live_wall_utc_s,
            is_cockpit_view,
        );
        let wx = flight.weather_render_frame_for_camera(camera, is_cockpit_view);
        sky.environment = attach_weather_frame(sky.environment, wx);
        sky
    }

    /// Evaluates the sky and volumetric weather over `observer_fixed_m`, enabling cockpit
    /// windshield raindrops and frost when `is_cockpit_view` is `true`.
    pub fn evaluate_for_view(
        &mut self,
        flight: &Flight,
        observer_fixed_m: DVec3,
        live_wall_utc_s: f64,
        is_cockpit_view: bool,
    ) -> SkyFrame<'_> {
        let world_body = flight.world().body();
        // The sky's own ephemeris stands on Earth or the Moon. Anywhere else a flight
        // goes, the Sun is where the dynamics have it (or the world's fixed Sun outside
        // kernel coverage).
        if world_body != BodyEllipsoid::WGS84 && world_body != BodyEllipsoid::MOON_IAU {
            let sun = flight
                .dynamics_direction_fixed(sim_orbital::NaifId::SUN, observer_fixed_m)
                .unwrap_or_else(|| flight.world().sun_direction_ecef());
            return SkyFrame::fixed_sun(world_body, sun);
        }
        let body = if world_body == BodyEllipsoid::MOON_IAU {
            ReferenceBody::Moon
        } else {
            ReferenceBody::Earth
        };
        let profile = flight.profile();
        let base_utc_s = flight
            .sim_epoch()
            .start_utc()
            .ok()
            .map(|utc| utc.unix_seconds());
        let elapsed_s = flight.now().duration_since(SimInstant::START).as_seconds();
        let atmo = self.atmosphere.conditions();
        refresh_regional_cache(&mut self.regional_cache, observer_fixed_m, atmo);
        let refreshed = self.ensure_cached_eval(
            flight,
            body,
            profile,
            base_utc_s,
            observer_fixed_m,
            elapsed_s,
            live_wall_utc_s,
        );
        let stars = refreshed.then_some(self.stars.as_slice());
        let Some(cached) = self.cached.as_ref() else {
            return SkyFrame::fixed_sun(world_body, DVec3::Z);
        };
        let environment = attach_weather(
            environment_frame(&cached.frame, world_body),
            flight,
            observer_fixed_m,
            is_cockpit_view,
        );
        SkyFrame {
            environment,
            bodies: Some(sky_bodies(&cached.frame, stars)),
            atmosphere: atmo,
            atmosphere_quality: self.atmosphere.quality(),
            regional_weather: self.regional_cache.as_ref().map(|r| &r.map),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ensure_cached_eval(
        &mut self,
        flight: &Flight,
        body: ReferenceBody,
        profile: Option<sim_scenario::ScenarioProfile>,
        base_utc_s: Option<f64>,
        observer_fixed_m: DVec3,
        elapsed_s: f64,
        live_wall_utc_s: f64,
    ) -> bool {
        if self.cached.as_ref().is_some_and(|c| {
            cache_matches(
                c,
                self.mode,
                body,
                profile,
                base_utc_s,
                observer_fixed_m,
                elapsed_s,
                live_wall_utc_s,
            )
        }) {
            return false;
        }
        let frame = self.clock.evaluate_with_ephemeris(
            &flight.celestial_observer_adapter(),
            self.mode,
            body,
            observer_fixed_m,
            elapsed_s,
            base_utc_s,
            live_wall_utc_s,
        );
        let refreshed = frame
            .stars_update
            .as_deref()
            .map(|stars| {
                self.stars.clear();
                self.stars.extend(stars.iter().map(celestial_star));
            })
            .is_some();
        self.cached = Some(CachedSkyEval {
            mode: self.mode,
            body,
            profile,
            base_utc_s,
            observer_fixed_m,
            elapsed_s,
            live_wall_utc_s,
            frame,
        });
        refreshed
    }
}

#[allow(clippy::too_many_arguments)]
fn cache_matches(
    c: &CachedSkyEval,
    mode: SkyTimeMode,
    body: ReferenceBody,
    profile: Option<sim_scenario::ScenarioProfile>,
    base_utc_s: Option<f64>,
    observer_fixed_m: DVec3,
    elapsed_s: f64,
    live_wall_utc_s: f64,
) -> bool {
    c.mode == mode
        && c.body == body
        && c.profile == profile
        && c.base_utc_s == base_utc_s
        && (elapsed_s - c.elapsed_s).abs() < EPHEMERIS_MIN_DT_S
        && (live_wall_utc_s - c.live_wall_utc_s).abs() < EPHEMERIS_MIN_DT_S
        && observer_fixed_m.distance_squared(c.observer_fixed_m) < EPHEMERIS_MAX_MOVE_M2
}

/// The host's wall-clock UTC, Unix seconds (`0` if the clock reads before 1970).
#[must_use]
pub fn wall_clock_utc_s() -> f64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn attach_weather(
    env: EnvironmentFrame,
    flight: &Flight,
    observer_fixed_m: DVec3,
    is_cockpit_view: bool,
) -> EnvironmentFrame {
    let wx = flight.weather_render_frame(observer_fixed_m, is_cockpit_view);
    attach_weather_frame(env, wx)
}

fn attach_weather_frame(
    mut env: EnvironmentFrame,
    wx: sim_render::WeatherRenderFrame,
) -> EnvironmentFrame {
    env.weather = wx;
    if !wx.is_clear() && wx.visibility_m < 45_000.0 {
        env.fog = Fog {
            extinction_per_m: 3.912 / f64::from(wx.visibility_m.max(50.0)),
            colour_linear: wx.fog_color_linear,
        };
    }
    env
}

/// What the truth scene draws beyond the Sun, from the ephemeris frame.
fn sky_bodies<'a>(frame: &CelestialFrame, stars: Option<&'a [CelestialStar]>) -> SkyBodies<'a> {
    SkyBodies {
        moon: frame.moon_disc.map(|moon| CelestialDisc {
            direction_ecef: moon.direction_ecef,
            angular_radius_deg: moon.angular_radius_deg,
        }),
        earth_shadow: frame.earth_shadow.map(|shadow| CelestialEarthShadow {
            axis_ecef: shadow.direction_ecef,
            umbra_deg: shadow.umbra_radius_deg,
            penumbra_deg: shadow.penumbra_radius_deg,
            danjon: shadow.danjon,
        }),
        stars,
        used_analytic_fallback: frame.used_analytic_fallback,
    }
}

/// A catalogue star with its linear colour gamma-encoded to the sRGB `maplibre` expects.
fn celestial_star(star: &StarSkySample) -> CelestialStar {
    CelestialStar {
        direction_ecef: star.direction_ecef,
        v_mag: star.v_magnitude,
        srgb: star.linear_rgb.map(srgb_encode),
    }
}

/// The sRGB transfer function, clamped to `0..=1` (non-finite input encodes as black).
#[must_use]
pub fn srgb_encode(linear: f32) -> f32 {
    let c = if linear.is_finite() { linear } else { 0.0 };
    let encoded = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    encoded.clamp(0.0, 1.0)
}
