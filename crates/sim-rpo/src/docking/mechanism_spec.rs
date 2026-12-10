//! Parameter set of the active ring and passive SCM interface, built
//! from the cited and assumed constants of [`super::mechanism_sources`].

use super::mechanism_sources::{
    ACTUATOR_COUNT, ASSUMED_CAPTURE_SENSOR_GAP_M, ASSUMED_CAPTURE_TIMEOUT_S,
    ASSUMED_CONTACT_DAMPING_S_M, ASSUMED_CONTACT_DETECT_FORCE_N, ASSUMED_CONTACT_STIFFNESS_N_M15,
    ASSUMED_FLANGE_STIFFNESS_N_M, ASSUMED_FRICTION_REGULARISATION_M_S, ASSUMED_GUIDE_PIN_HEIGHT_M,
    ASSUMED_GUIDE_PIN_PLAY_M, ASSUMED_GUIDE_PIN_STIFFNESS_N_M, ASSUMED_HOOK_CIRCLE_RADIUS_M,
    ASSUMED_HOOK_CLOSE_TIME_S, ASSUMED_HOOK_STIFFNESS_N_M, ASSUMED_LEG_BASE_DEPTH_M,
    ASSUMED_LEG_BASE_RADIUS_M, ASSUMED_LEG_DAMPING_N_S_M, ASSUMED_LEG_PAIR_HALF_ANGLE_DEG,
    ASSUMED_LEG_RING_RADIUS_M, ASSUMED_LEG_SLIP_TIME_S, ASSUMED_LEG_STIFFNESS_N_M,
    ASSUMED_LEG_STOP_STIFFNESS_N_M, ASSUMED_MAGNET_GAP_SCALE_M, ASSUMED_MAX_EXTENSION_M,
    ASSUMED_PETAL_BASE_DIAMETER_M, ASSUMED_PETAL_CONE_ANGLE_DEG, ASSUMED_PETAL_EDGE_TAPER_DEG,
    ASSUMED_PETAL_HEIGHT_M, ASSUMED_PETAL_ROOT_PLAY_DEG, ASSUMED_PETAL_ROOT_SPAN_DEG,
    ASSUMED_PETAL_SHELL_DEPTH_M, ASSUMED_READY_EXTENSION_M, ASSUMED_RING_BORE_PLAY_M,
    ASSUMED_RING_LATERAL_TRAVEL_M, ASSUMED_RING_MASS_KG, ASSUMED_SETTLED_DWELL_S,
    ASSUMED_SETTLED_RATE_M_S, ASSUMED_STRIKER_PLATE_RADIUS_M, ASSUMED_STRIKER_RADIUS_M,
    CONTACT_FRICTION_COEFFICIENT, CONTACT_STIFFNESS_EXPONENT, DESIGN_ATTENUATE_SLIP_FORCE_N,
    DESIGN_HOOK_PRELOAD_N, DESIGN_LUNGE_RATE_M_S, DESIGN_LUNGE_SLIP_FORCE_N,
    DESIGN_POST_CONTACT_THRUST_FRACTION, DESIGN_REACH_FORCE_MARGIN,
    DESIGN_REQUIRED_STRIKER_MOUNT_STIFFNESS_N_M, DESIGN_RETRACT_RATE_M_S, MAGNET_HOLD_FORCE_N,
    PRECAPTURE_RESISTANCE_PER_SIDE_N, READY_TO_HOOK_GAP_M, SIMAC_REFERENCE_REDUCED_MASS_KG,
};

/// Geometry of one ring's three guide petals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetalSpec {
    /// Radius where the petal cone meets the mating plane, m.
    pub base_radius_m: f64,
    /// Tangent of the cone half-angle.
    pub cone_tan: f64,
    /// Petal height along the docking axis, m.
    pub height_m: f64,
    /// Half azimuth span at the root, rad.
    pub root_half_angle_rad: f64,
    /// Half azimuth span at the tip, rad.
    pub tip_half_angle_rad: f64,
    /// Depth of the contact shell below the surface, m.
    pub shell_depth_m: f64,
    /// Radial play to the opposing bore, m.
    pub bore_play_m: f64,
}

/// Normal and friction law of a contact point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactLaw {
    /// Stiffness coefficient `k` of `F = k d^e`, `N/m^e`.
    pub stiffness: f64,
    /// Exponent `e`.
    pub exponent: f64,
    /// Hunt-Crossley factor `a` of `(1 + a v)`, `s/m`.
    pub damping_s_m: f64,
    /// Coulomb coefficient.
    pub friction: f64,
    /// Sliding speed that smooths the friction direction, `m/s`.
    pub friction_speed_m_s: f64,
}

/// Six-actuator platform geometry and actuator law.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexapodSpec {
    /// Radius of the base joints, m.
    pub base_radius_m: f64,
    /// Radius of the ring joints, m.
    pub ring_radius_m: f64,
    /// Depth of the base joints below the hard-capture plane, m.
    pub base_depth_m: f64,
    /// Half azimuth between the joints of a pair, base and ring, rad.
    pub pair_half_angle_rad: f64,
    /// Holding stiffness of one actuator, `N/m`.
    pub stiffness_n_m: f64,
    /// Holding damping of one actuator, `N s/m`.
    pub damping_n_s_m: f64,
    /// Slip response time, s.
    pub slip_time_s: f64,
    /// End-stop stiffness, `N/m`.
    pub stop_stiffness_n_m: f64,
    /// Slip force while reaching, N.
    pub lunge_slip_n: f64,
    /// Slip force while attenuating, aligning and retracting, N.
    pub attenuate_slip_n: f64,
    /// No-load reach rate, `m/s`.
    pub lunge_rate_m_s: f64,
    /// Align and retract rate, `m/s`.
    pub retract_rate_m_s: f64,
    /// Ready-to-capture ring extension, m.
    pub ready_extension_m: f64,
    /// Largest ring extension, m.
    pub max_extension_m: f64,
}

/// Soft-capture magnets and their sensors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagnetSpec {
    /// Radius of the magnet centres, m.
    pub radius_m: f64,
    /// Striker plate radius, m.
    pub plate_radius_m: f64,
    /// Holding force at zero gap, N.
    pub hold_force_n: f64,
    /// Gap scale of the force law, m.
    pub gap_scale_m: f64,
    /// Sensor gap that declares capture, m.
    pub sensor_gap_m: f64,
    /// Passive-side resistance before capture, shared by the strikers, N.
    pub precapture_resistance_n: f64,
    /// Contact law of a pole face on its striker.
    pub pad_contact: ContactLaw,
}

/// Hooks, flange and guide pins of the hard-capture interface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HardCaptureSpec {
    /// Hook circle radius, m.
    pub hook_radius_m: f64,
    /// Flange gap at which hooks may close, m.
    pub ready_gap_m: f64,
    /// Preload of one hook pair, N.
    pub preload_n: f64,
    /// Stiffness of one hook pair, `N/m`.
    pub hook_stiffness_n_m: f64,
    /// Hook closing time, s.
    pub close_time_s: f64,
    /// Contact law of the flange at one hook station.
    pub flange_contact: ContactLaw,
    /// Guide pin engagement height, m.
    pub pin_height_m: f64,
    /// Guide pin radial play, m.
    pub pin_play_m: f64,
    /// Guide pin lateral stiffness, `N/m`.
    pub pin_stiffness_n_m: f64,
}

/// Thresholds of the docking sequence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SequenceSpec {
    /// Load-cell force that declares first contact, N.
    pub contact_detect_n: f64,
    /// Time allowed from first contact to capture, s.
    pub capture_timeout_s: f64,
    /// Actuator rate taken as settled, `m/s`.
    pub settled_rate_m_s: f64,
    /// Dwell required at the settled rate, s.
    pub settled_dwell_s: f64,
    /// Lateral ring travel at which the run is declared failed, m.
    pub ring_travel_m: f64,
    /// Axial post-contact thrust from first contact until capture, N; zero for none.
    pub post_contact_thrust_n: f64,
}

/// Complete parameter set of the active ring and the passive SCM interface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MechanismSpec {
    /// Mass of the moving capture ring, kg.
    pub ring_mass_kg: f64,
    /// Guide petals of either ring.
    pub petals: PetalSpec,
    /// Contact law of petals, strikers and flange.
    pub contact: ContactLaw,
    /// Actuator platform.
    pub hexapod: HexapodSpec,
    /// Soft-capture magnets.
    pub magnets: MagnetSpec,
    /// Hard-capture interface.
    pub hard_capture: HardCaptureSpec,
    /// Sequence thresholds.
    pub sequence: SequenceSpec,
}

impl PetalSpec {
    /// Petals built from the cited and assumed constants of [`super::mechanism_sources`].
    #[must_use]
    pub fn lids54() -> Self {
        let base_radius_m = 0.5 * ASSUMED_PETAL_BASE_DIAMETER_M;
        let cone_tan = libm::tan(ASSUMED_PETAL_CONE_ANGLE_DEG.to_radians());
        let root_half_angle_rad =
            (0.5 * ASSUMED_PETAL_ROOT_SPAN_DEG - ASSUMED_PETAL_ROOT_PLAY_DEG).to_radians();
        let slant = ASSUMED_PETAL_HEIGHT_M * libm::sqrt(1.0 + cone_tan * cone_tan);
        let root_half_chord = base_radius_m * libm::sin(root_half_angle_rad);
        let tip_radius = base_radius_m - ASSUMED_PETAL_HEIGHT_M * cone_tan;
        let tip_half_chord = (root_half_chord
            - slant * libm::tan(ASSUMED_PETAL_EDGE_TAPER_DEG.to_radians()))
        .max(0.01);
        Self {
            base_radius_m,
            cone_tan,
            height_m: ASSUMED_PETAL_HEIGHT_M,
            root_half_angle_rad,
            tip_half_angle_rad: libm::asin((tip_half_chord / tip_radius).min(1.0)),
            shell_depth_m: ASSUMED_PETAL_SHELL_DEPTH_M,
            bore_play_m: ASSUMED_RING_BORE_PLAY_M,
        }
    }
}

impl MechanismSpec {
    /// Sets up the mechanism scaled for `servicer_mass_kg` docking to `target_mass_kg`.
    #[must_use]
    pub fn lids54_scm_for(servicer_mass_kg: f64, target_mass_kg: f64) -> Self {
        let reduced = servicer_mass_kg * target_mass_kg / (servicer_mass_kg + target_mass_kg);
        let scale = reduced / SIMAC_REFERENCE_REDUCED_MASS_KG;
        let mut spec = Self::lids54_scm();
        let floor = DESIGN_REACH_FORCE_MARGIN * spec.magnets.precapture_resistance_n
            / ACTUATOR_COUNT as f64;
        spec.hexapod.lunge_slip_n = (spec.hexapod.lunge_slip_n * scale).max(floor);
        spec.hexapod.attenuate_slip_n *= scale;
        spec
    }

    /// Adds post-contact thrust offsetting the reach reaction.
    #[must_use]
    pub fn with_post_contact_thrust(mut self) -> Self {
        self.sequence.post_contact_thrust_n =
            DESIGN_POST_CONTACT_THRUST_FRACTION * ACTUATOR_COUNT as f64 * self.hexapod.lunge_slip_n;
        self
    }

    /// Sizes the reach slip level to the axial thrust the servicer can deliver.
    #[must_use]
    pub fn with_reach_within_thrust(mut self, axial_thrust_n: f64) -> Self {
        let floor = DESIGN_REACH_FORCE_MARGIN * self.magnets.precapture_resistance_n
            / ACTUATOR_COUNT as f64;
        let held = axial_thrust_n / (DESIGN_POST_CONTACT_THRUST_FRACTION * ACTUATOR_COUNT as f64);
        self.hexapod.lunge_slip_n = self.hexapod.lunge_slip_n.min(held).max(floor);
        self = self.with_post_contact_thrust();
        self.sequence.post_contact_thrust_n =
            self.sequence.post_contact_thrust_n.min(axial_thrust_n);
        self
    }

    /// LIDS-lineage active ring against passive SCM from default sourced constants.
    #[must_use]
    pub fn lids54_scm() -> Self {
        let linear = |stiffness| ContactLaw {
            stiffness,
            exponent: 1.0,
            damping_s_m: ASSUMED_CONTACT_DAMPING_S_M,
            friction: CONTACT_FRICTION_COEFFICIENT,
            friction_speed_m_s: ASSUMED_FRICTION_REGULARISATION_M_S,
        };
        Self {
            ring_mass_kg: ASSUMED_RING_MASS_KG,
            petals: PetalSpec::lids54(),
            contact: ContactLaw {
                stiffness: ASSUMED_CONTACT_STIFFNESS_N_M15,
                exponent: CONTACT_STIFFNESS_EXPONENT,
                damping_s_m: ASSUMED_CONTACT_DAMPING_S_M,
                friction: CONTACT_FRICTION_COEFFICIENT,
                friction_speed_m_s: ASSUMED_FRICTION_REGULARISATION_M_S,
            },
            hexapod: HexapodSpec {
                base_radius_m: ASSUMED_LEG_BASE_RADIUS_M,
                ring_radius_m: ASSUMED_LEG_RING_RADIUS_M,
                base_depth_m: ASSUMED_LEG_BASE_DEPTH_M,
                pair_half_angle_rad: ASSUMED_LEG_PAIR_HALF_ANGLE_DEG.to_radians(),
                stiffness_n_m: ASSUMED_LEG_STIFFNESS_N_M,
                damping_n_s_m: ASSUMED_LEG_DAMPING_N_S_M,
                slip_time_s: ASSUMED_LEG_SLIP_TIME_S,
                stop_stiffness_n_m: ASSUMED_LEG_STOP_STIFFNESS_N_M,
                lunge_slip_n: DESIGN_LUNGE_SLIP_FORCE_N,
                attenuate_slip_n: DESIGN_ATTENUATE_SLIP_FORCE_N,
                lunge_rate_m_s: DESIGN_LUNGE_RATE_M_S,
                retract_rate_m_s: DESIGN_RETRACT_RATE_M_S,
                ready_extension_m: ASSUMED_READY_EXTENSION_M,
                max_extension_m: ASSUMED_MAX_EXTENSION_M,
            },
            magnets: MagnetSpec {
                radius_m: ASSUMED_STRIKER_RADIUS_M,
                plate_radius_m: ASSUMED_STRIKER_PLATE_RADIUS_M,
                hold_force_n: MAGNET_HOLD_FORCE_N,
                gap_scale_m: ASSUMED_MAGNET_GAP_SCALE_M,
                sensor_gap_m: ASSUMED_CAPTURE_SENSOR_GAP_M,
                precapture_resistance_n: PRECAPTURE_RESISTANCE_PER_SIDE_N,
                pad_contact: linear(DESIGN_REQUIRED_STRIKER_MOUNT_STIFFNESS_N_M),
            },
            hard_capture: HardCaptureSpec {
                hook_radius_m: ASSUMED_HOOK_CIRCLE_RADIUS_M,
                ready_gap_m: READY_TO_HOOK_GAP_M,
                preload_n: DESIGN_HOOK_PRELOAD_N,
                hook_stiffness_n_m: ASSUMED_HOOK_STIFFNESS_N_M,
                close_time_s: ASSUMED_HOOK_CLOSE_TIME_S,
                flange_contact: linear(ASSUMED_FLANGE_STIFFNESS_N_M),
                pin_height_m: ASSUMED_GUIDE_PIN_HEIGHT_M,
                pin_play_m: ASSUMED_GUIDE_PIN_PLAY_M,
                pin_stiffness_n_m: ASSUMED_GUIDE_PIN_STIFFNESS_N_M,
            },
            sequence: SequenceSpec {
                contact_detect_n: ASSUMED_CONTACT_DETECT_FORCE_N,
                capture_timeout_s: ASSUMED_CAPTURE_TIMEOUT_S,
                settled_rate_m_s: ASSUMED_SETTLED_RATE_M_S,
                settled_dwell_s: ASSUMED_SETTLED_DWELL_S,
                ring_travel_m: ASSUMED_RING_LATERAL_TRAVEL_M,
                post_contact_thrust_n: 0.0,
            },
        }
    }
}
