//! Thread-safe shared handle to [`WeatherWorld`] and aircraft anti-ice switch states.

use std::sync::{
    Arc, RwLock,
    atomic::{AtomicU8, Ordering},
};

use sim_atmosphere::{
    AtmosphereContent, AtmosphereError, AtmosphereField, AtmosphereSample, CloudField,
    CloudLayerSample, CloudSample, GeoidStandardAtmosphere,
};
use sim_core::AntiIceControls;
use sim_geo::{Geodetic, UtcTime};
use sim_weather::WeatherWorld;

const BIT_PITOT: u8 = 1 << 0;
const BIT_CARB: u8 = 1 << 1;
const BIT_DEICE: u8 = 1 << 2;
const BIT_PROP: u8 = 1 << 3;
const BIT_WINDSHIELD: u8 = 1 << 4;

/// Shared, thread-safe handle to the active [`WeatherWorld`] and anti-ice switches.
///
/// Implements [`AtmosphereField`], [`CloudField`], and [`AtmosphereContent`] so physics
/// blocks, onboard sensors, and GPU clouds always observe one authoritative air mass.
#[derive(Clone, Debug)]
pub struct SharedWeatherField {
    world: Arc<RwLock<Arc<WeatherWorld>>>,
    anti_ice_bits: Arc<AtomicU8>,
}

impl Default for SharedWeatherField {
    fn default() -> Self {
        Self::new(WeatherWorld::clear_earth())
    }
}

impl SharedWeatherField {
    /// Creates a shared weather field initialized with `world`.
    #[must_use]
    pub fn new(world: WeatherWorld) -> Self {
        Self {
            world: Arc::new(RwLock::new(Arc::new(world))),
            anti_ice_bits: Arc::new(AtomicU8::new(0)),
        }
    }

    /// Replaces the live atmospheric state atomically across all readers.
    pub fn replace(&self, world: WeatherWorld) {
        if let Ok(mut guard) = self.world.write() {
            *guard = Arc::new(world);
        }
    }

    /// Clones a cheap `Arc` snapshot of the current [`WeatherWorld`].
    #[must_use]
    pub fn world(&self) -> Arc<WeatherWorld> {
        self.world.read().map_or_else(
            |_| Arc::new(WeatherWorld::clear_earth()),
            |g| Arc::clone(&g),
        )
    }

    /// Reads the active [`AntiIceControls`] bitmask.
    #[must_use]
    pub fn anti_ice(&self) -> AntiIceControls {
        let bits = self.anti_ice_bits.load(Ordering::Relaxed);
        AntiIceControls {
            pitot_heat: bits & BIT_PITOT != 0,
            carb_heat: bits & BIT_CARB != 0,
            airframe_deice: bits & BIT_DEICE != 0,
            prop_deice: bits & BIT_PROP != 0,
            windshield_heat: bits & BIT_WINDSHIELD != 0,
        }
    }

    /// Stores the active [`AntiIceControls`] bitmask for physics blocks.
    pub fn set_anti_ice(&self, c: AntiIceControls) {
        let mut bits = 0_u8;
        if c.pitot_heat {
            bits |= BIT_PITOT;
        }
        if c.carb_heat {
            bits |= BIT_CARB;
        }
        if c.airframe_deice {
            bits |= BIT_DEICE;
        }
        if c.prop_deice {
            bits |= BIT_PROP;
        }
        if c.windshield_heat {
            bits |= BIT_WINDSHIELD;
        }
        self.anti_ice_bits.store(bits, Ordering::Relaxed);
    }
}

impl AtmosphereField for SharedWeatherField {
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let guard = match self.world.read() {
            Ok(g) => g,
            Err(_) => return GeoidStandardAtmosphere::new().sample(position, utc),
        };
        AtmosphereField::sample(&**guard, position, utc)
    }
}

impl CloudField for SharedWeatherField {
    fn sample(&self, position: &Geodetic, utc: UtcTime) -> Option<CloudSample> {
        let guard = self.world.read().ok()?;
        CloudField::sample(&**guard, position, utc)
    }

    fn sample_layers(&self, position: &Geodetic, utc: UtcTime) -> Vec<CloudLayerSample> {
        let Ok(guard) = self.world.read() else {
            return Vec::new();
        };
        guard.sample_layers(position, utc)
    }
}

impl AtmosphereContent for SharedWeatherField {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        if let Ok(guard) = self.world.read() {
            guard.visit_content(f);
        }
    }
}
