//! Renderer-agnostic weather, convective storm, hurricane, runway-lighting, and
//! cockpit windshield optics data shared across every renderer.

/// Maximum simultaneous cloud layers packed for the GPU weather pass.
pub const MAX_RENDER_CLOUD_LAYERS: usize = 4;

/// Maximum simultaneous 3D convective thunderstorm towers packed per frame.
pub const MAX_RENDER_STORM_CELLS: usize = 2;

/// Names a cloud layer held by the host's weather state, so every renderer
/// draws the same clouds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CloudLayerHandle(pub u32);

/// One GPU-ready volumetric cloud deck in [`WeatherRenderFrame`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CloudLayerRender {
    /// Cloud base height MSL, metres.
    pub base_m: f32,
    /// Cloud top height MSL, metres.
    pub top_m: f32,
    /// Fractional sky cover (`0..=1`).
    pub coverage: f32,
    /// Peak hydrometeor mass density, `kg/m³`.
    pub density_kg_m3: f32,
    /// Cloud genus (`0 = Stratiform`, `1 = Cumuliform`, `2 = Convective`, `3 = Cirriform`).
    pub kind: u32,
    /// Horizontal advection offset `(east_m, north_m)` for coherent cloud motion.
    pub phase_offset_m: [f32; 2],
}

/// Propulsion configuration affecting cockpit windshield slipstream and swirl.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WindshieldPropulsionLayout {
    /// Jet, turboprop with wing-root inlets away from fuselage nose, or open/glider airframe.
    #[default]
    NoneOrJet = 0,
    /// Single tractor propeller mounted directly ahead of the windscreen (`C172S`, `C172P`).
    SingleNoseTractor = 1,
    /// Wing-mounted propellers whose wash misses the center windscreen (`P-38G`, `Tu-95MS`).
    WingMountedProps = 2,
}

/// Aircraft-specific installed windshield clearing hardware and geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindshieldEquipment {
    /// Whether this airframe actually has a mechanical windshield wiper installed.
    pub has_wiper: bool,
    /// Whether this airframe has a spinning heated Clear View Screen optical disc.
    pub has_clear_view_screen: bool,
    /// Whether warm bleed/electric cabin defrost air reaches the windshield base.
    pub has_defroster: bool,
    /// Whether pneumatic/chemical hydrophobic rain repellent can be applied.
    pub supports_rain_repellent: bool,
    /// Propulsion layout determining propwash over the central windscreen.
    pub propulsion_layout: WindshieldPropulsionLayout,
    /// Windscreen rake angle from vertical nose-up, degrees (drives normal-vs-tangent gravity).
    pub windshield_tilt_deg: f32,
}

impl Default for WindshieldEquipment {
    fn default() -> Self {
        Self::C172_GA
    }
}

impl WindshieldEquipment {
    /// Cessna 172S/P general aviation single: nose tractor propwash, cabin defroster, NO wiper.
    pub const C172_GA: Self = Self {
        has_wiper: false,
        has_clear_view_screen: false,
        has_defroster: true,
        supports_rain_repellent: true,
        propulsion_layout: WindshieldPropulsionLayout::SingleNoseTractor,
        windshield_tilt_deg: 38.0,
    };

    /// Lockheed P-38G Lightning: twin wing-boom props (zero centerline wash), NO wiper.
    pub const P38G_FIGHTER: Self = Self {
        has_wiper: false,
        has_clear_view_screen: false,
        has_defroster: true,
        supports_rain_repellent: false,
        propulsion_layout: WindshieldPropulsionLayout::WingMountedProps,
        windshield_tilt_deg: 45.0,
    };

    /// Heavy turboprop flight deck (`Tu-95MS`): cockpit wiper + Clear View disc, wing props.
    pub const HEAVY_WIPER_PROP: Self = Self {
        has_wiper: true,
        has_clear_view_screen: true,
        has_defroster: true,
        supports_rain_repellent: true,
        propulsion_layout: WindshieldPropulsionLayout::WingMountedProps,
        windshield_tilt_deg: 32.0,
    };

    /// Heavy transport/jet flight deck (`Tu-160`, airliners): cockpit wiper + Clear View disc, no propwash.
    pub const HEAVY_WIPER_JET: Self = Self {
        has_wiper: true,
        has_clear_view_screen: true,
        has_defroster: true,
        supports_rain_repellent: true,
        propulsion_layout: WindshieldPropulsionLayout::NoneOrJet,
        windshield_tilt_deg: 32.0,
    };

    /// Multi-rotor UAV / camera pod (`X500`): no enclosed GA wiper hardware.
    pub const OPEN_UAV: Self = Self {
        has_wiper: false,
        has_clear_view_screen: false,
        has_defroster: false,
        supports_rain_repellent: false,
        propulsion_layout: WindshieldPropulsionLayout::NoneOrJet,
        windshield_tilt_deg: 25.0,
    };
}

/// Mechanical cockpit windshield wiper operating mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WindshieldWiperMode {
    /// Wiper parked at the lower cowl stop.
    #[default]
    Off,
    /// Periodic wipe every ~3.5 seconds with gradual re-wetting between sweeps.
    Intermittent,
    /// Continuous steady sweep (~0.75 cycles/s).
    Slow,
    /// Continuous rapid sweep (~1.45 cycles/s) for heavy rain or wet snow.
    Fast,
}

impl WindshieldWiperMode {
    /// Cycles through `Off -> Intermittent -> Slow -> Fast -> Off`.
    #[must_use]
    pub const fn cycle_next(self) -> Self {
        match self {
            Self::Off => Self::Intermittent,
            Self::Intermittent => Self::Slow,
            Self::Slow => Self::Fast,
            Self::Fast => Self::Off,
        }
    }

    /// Short uppercase status label safe for the cockpit hub bitmap glyph pack.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Intermittent => "INT",
            Self::Slow => "SLOW",
            Self::Fast => "FAST",
        }
    }
}

/// Physical cockpit glass moisture, icing, flow, and clear-view device state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindshieldOpticsFrame {
    /// Aircraft-specific installed windshield hardware & propulsion geometry.
    pub equipment: WindshieldEquipment,
    /// Liquid film and water-pooling intensity (`0..=1`).
    pub wetness: f32,
    /// Crystalline perimeter rime frost obscuration (`0..=1`).
    pub rime_frost: f32,
    /// Glossy wavy supercooled large-droplet (`SLD`) freezing-rain glaze sheet (`0..=1`).
    pub glaze_ice: f32,
    /// Heated defroster fan clearing progress rising from the lower cowl (`0..=1`).
    pub defrost_progress: f32,
    /// Effective propeller slipstream speed over the windscreen (`m/s`), nonzero when nose prop runs.
    pub propwash_m_s: f32,
    /// Signed helical propeller slipstream swirl velocity over the windscreen (`rad/s`).
    pub prop_swirl_rad_s: f32,
    /// Engine-mount vibration intensity (`0..=1`) jittering pinned drops at idle/high power.
    pub engine_vibration: f32,
    /// Projected apparent gravity on windscreen tangent plane `(right, up)` in `m/s²`.
    pub glass_gravity_tan: [f32; 2],
    /// Projected free-stream aerodynamic flow on windscreen tangent plane `(right, up)` in `m/s`.
    pub glass_airflow_tan: [f32; 2],
    /// Mechanical wiper selector mode (forced `Off` when `!equipment.has_wiper`).
    pub wiper_mode: WindshieldWiperMode,
    /// Current articulated wiper blade angle from parked bottom stop (`0.0..=1.85 rad`).
    pub wiper_angle_rad: f32,
    /// Normalized blade sweep progress (`0` parked .. `1` top reversal) for blade draw.
    pub wiper_sweep_norm: f32,
    /// Signed blade angular velocity direction (`+1` sweeping up, `-1` returning, `0` parked).
    pub wiper_sweep_dir: f32,
    /// Residual wake clarity memory (`0..=1`) fading gradually after switching wipers off.
    pub wiper_wake_strength: f32,
    /// Heated spinning Clear View Screen (Kent spinning optical disc) active flag.
    pub clear_view_screen: bool,
    /// Hydrophobic pneumatic rain-repellent surface treatment active flag.
    pub rain_repellent: bool,
    /// Monotonic reset/respawn generation counter to re-seed stateful particle simulation.
    pub reset_epoch: u32,
    /// Near-field cockpit depth cutoff (metres) placing interior dash/yoke/pillars ahead of glass.
    pub glass_cutoff_m: f32,
}

impl Default for WindshieldOpticsFrame {
    fn default() -> Self {
        Self::CLEAR
    }
}

impl WindshieldOpticsFrame {
    /// Clean, dry cockpit glazing with all clear-view devices off.
    pub const CLEAR: Self = Self {
        equipment: WindshieldEquipment::C172_GA,
        wetness: 0.0,
        rime_frost: 0.0,
        glaze_ice: 0.0,
        defrost_progress: 0.0,
        propwash_m_s: 0.0,
        prop_swirl_rad_s: 0.0,
        engine_vibration: 0.0,
        glass_gravity_tan: [0.0, -9.81],
        glass_airflow_tan: [0.0, 0.0],
        wiper_mode: WindshieldWiperMode::Off,
        wiper_angle_rad: 0.0,
        wiper_sweep_norm: 0.0,
        wiper_sweep_dir: 0.0,
        wiper_wake_strength: 0.0,
        clear_view_screen: false,
        rain_repellent: false,
        reset_epoch: 0,
        glass_cutoff_m: 0.92,
    };

    /// Returns `true` when the windshield optics overlay has no active effects or hardware.
    #[must_use]
    pub fn is_clear(&self) -> bool {
        let wiper_active = self.equipment.has_wiper
            && (self.wiper_mode != WindshieldWiperMode::Off || self.wiper_wake_strength > 0.01);
        let clear_view_active = self.equipment.has_clear_view_screen && self.clear_view_screen;
        self.wetness <= 0.001
            && self.rime_frost <= 0.001
            && self.glaze_ice <= 0.001
            && !wiper_active
            && !clear_view_active
    }
}

/// Observer-relative 3D cumulonimbus thunderstorm tower parameters for volumetric raymarching.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StormCellVisual {
    /// Observer-relative storm core centre `(east_m, north_m)`.
    pub center_en_m: [f32; 2],
    /// Cloud base height MSL, metres.
    pub base_m: f32,
    /// Overshooting/anvil top height MSL, metres.
    pub top_m: f32,
    /// Convective updraft core radius, metres.
    pub core_radius_m: f32,
    /// Spreading cirrus anvil radius aloft, metres.
    pub anvil_radius_m: f32,
    /// Dark sub-cloud precipitation/hail shaft intensity (`0..=1`).
    pub precip_shaft_intensity: f32,
    /// Internal volumetric lightning flash glow (`0..=1`).
    pub lightning_glow: f32,
    /// Unit horizontal downwind anvil shear direction `(east, north)`.
    pub anvil_dir_en: [f32; 2],
}

impl StormCellVisual {
    /// Inactive storm slot.
    pub const NONE: Self = Self {
        center_en_m: [0.0, 0.0],
        base_m: 0.0,
        top_m: 0.0,
        core_radius_m: 0.0,
        anvil_radius_m: 0.0,
        precip_shaft_intensity: 0.0,
        lightning_glow: 0.0,
        anvil_dir_en: [1.0, 0.2],
    };
}

/// Observer-relative 3D tropical cyclone / hurricane stadium eyewall volume.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HurricaneVisual {
    /// Whether an active cyclone eyewall volume is within visual range.
    pub active: bool,
    /// Observer-relative eye center `(east_m, north_m)`.
    pub eye_en_m: [f32; 2],
    /// Inner seawall base radius of maximum winds, metres.
    pub eyewall_radius_m: f32,
    /// Outer spiral rainband radius, metres.
    pub outer_radius_m: f32,
    /// Eyewall cloud top height MSL, metres.
    pub top_m: f32,
    /// Normalized vortex cloud wall intensity (`0..=1`).
    pub intensity: f32,
    /// Spiral swirl sign (`+1.0` Northern Hemisphere CCW, `-1.0` Southern Hemisphere CW).
    pub spin_sign: f32,
}

impl HurricaneVisual {
    /// Inactive cyclone slot.
    pub const NONE: Self = Self {
        active: false,
        eye_en_m: [0.0, 0.0],
        eyewall_radius_m: 0.0,
        outer_radius_m: 0.0,
        top_m: 0.0,
        intensity: 0.0,
        spin_sign: 1.0,
    };
}

/// Active landing runway physical lighting array for Day/Night IFR approach & breakout fog bloom.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RunwayLightingVisual {
    /// Whether runway/approach/PAPI lights are active near the observer.
    pub active: bool,
    /// Runway landing threshold position in local ENU relative to camera/anchor (`east, north, msl_m`).
    pub threshold_enu_m: [f32; 3],
    /// Runway reciprocal/far end position in local ENU (`east, north, msl_m`).
    pub far_end_enu_m: [f32; 3],
    /// Pavement width, metres.
    pub width_m: f32,
    /// Luminous step setting (`0..=1`, higher at night and in low visibility).
    pub intensity: f32,
}

impl RunwayLightingVisual {
    /// No active runway lighting array.
    pub const NONE: Self = Self {
        active: false,
        threshold_enu_m: [0.0, 0.0, 0.0],
        far_end_enu_m: [0.0, 0.0, 0.0],
        width_m: 45.0,
        intensity: 0.0,
    };
}

/// Complete visual weather state shared across all renderers for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherRenderFrame {
    /// Up to four vertical cloud decks ordered low-to-high.
    pub clouds: [CloudLayerRender; MAX_RENDER_CLOUD_LAYERS],
    /// Number of valid entries in `clouds` (`0..=4`).
    pub cloud_count: u32,
    /// Horizontal meteorological visibility, metres.
    pub visibility_m: f32,
    /// Scattered haze/fog linear RGB tint.
    pub fog_color_linear: [f32; 3],
    /// Column aerosol optical depth.
    pub aerosol_optical_depth: f32,
    /// Active precipitation kind (`0 = None, 1 = Rain, 2 = FreezingRain, 3 = Snow, 4 = Hail, 5 = Drizzle, 6 = Dust`).
    pub precip_kind: u32,
    /// Precipitation intensity, `mm/h`.
    pub precip_rate_mm_h: f32,
    /// Camera-relative air velocity `(right, up, forward)` m/s for precipitation streak tilt.
    pub wind_relative_camera_m_s: [f32; 3],
    /// True airspeed magnitude, m/s (drives cockpit windshield droplet shearing/streaking).
    pub airspeed_m_s: f32,
    /// Liquid wetness on canopy/windshield (`0..=1`).
    pub windshield_wetness: f32,
    /// Crystalline frost obscuration on canopy/windshield edges (`0..=1`).
    pub windshield_frost: f32,
    /// Detailed 3D cockpit windshield optics, glaze, frost, and clear-view device state.
    pub windshield: WindshieldOpticsFrame,
    /// Up to two 3D cumulonimbus thunderstorm towers within visual range.
    pub storms: [StormCellVisual; MAX_RENDER_STORM_CELLS],
    /// Number of valid entries in `storms` (`0..=2`).
    pub storm_count: u32,
    /// Active 3D tropical cyclone stadium eyewall volume, if within range.
    pub hurricane: HurricaneVisual,
    /// Active runway approach, threshold, edge, and PAPI lighting array.
    pub runway_lights: RunwayLightingVisual,
    /// Fraction by which the camera sits immersed inside a cloud deck (`0..=1`).
    pub in_cloud_fraction: f32,
    /// Instantaneous lightning sky/cloud illumination flash (`0..=1`).
    pub lightning_flash: f32,
    /// Ambient daylight attenuation factor under overcast/storm decks (`0..=1`).
    pub overcast_ambient_dim: f32,
    /// Continuous simulation time in seconds for animated droplets/streaks.
    pub sim_time_s: f32,
    /// Whether the active slot renders from an interior cockpit camera.
    pub is_cockpit_view: bool,
}

impl Default for WeatherRenderFrame {
    fn default() -> Self {
        Self::CLEAR
    }
}

impl WeatherRenderFrame {
    /// Calm clear sky with zero clouds, precipitation, wetness, frost, or haze.
    pub const CLEAR: Self = Self {
        clouds: [CloudLayerRender {
            base_m: 0.0,
            top_m: 0.0,
            coverage: 0.0,
            density_kg_m3: 0.0,
            kind: 0,
            phase_offset_m: [0.0, 0.0],
        }; MAX_RENDER_CLOUD_LAYERS],
        cloud_count: 0,
        visibility_m: 50_000.0,
        fog_color_linear: [0.58, 0.66, 0.78],
        aerosol_optical_depth: 0.05,
        precip_kind: 0,
        precip_rate_mm_h: 0.0,
        wind_relative_camera_m_s: [0.0, 0.0, 0.0],
        airspeed_m_s: 0.0,
        windshield_wetness: 0.0,
        windshield_frost: 0.0,
        windshield: WindshieldOpticsFrame::CLEAR,
        storms: [StormCellVisual::NONE; MAX_RENDER_STORM_CELLS],
        storm_count: 0,
        hurricane: HurricaneVisual::NONE,
        runway_lights: RunwayLightingVisual::NONE,
        in_cloud_fraction: 0.0,
        lightning_flash: 0.0,
        overcast_ambient_dim: 0.0,
        sim_time_s: 0.0,
        is_cockpit_view: false,
    };

    /// Returns `true` when the GPU weather pass can bypass rendering at zero cost.
    #[must_use]
    pub fn is_clear(&self) -> bool {
        self.cloud_count == 0
            && self.storm_count == 0
            && !self.hurricane.active
            && !self.runway_lights.active
            && self.precip_kind == 0
            && self.visibility_m >= 45_000.0
            && self.windshield_wetness <= 0.001
            && self.windshield_frost <= 0.001
            && self.windshield.is_clear()
            && self.in_cloud_fraction <= 0.001
            && self.lightning_flash <= 0.001
            && self.aerosol_optical_depth <= 0.12
    }
}
