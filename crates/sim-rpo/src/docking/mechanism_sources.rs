//! Mechanism parameters of a LIDS-lineage active ring and a passive Soft
//! Capture Mechanism (SCM) interface.
//!
//! Every value is quoted from a public primary document (named with its
//! section, table or figure) or is a named `ASSUMED_*` / `DESIGN_*` constant
//! whose comment states why no source exists.

pub use crate::lids_scm::{
    ACTUATOR_COUNT, ASSUMED_FIXITY_RADIUS_M, ASSUMED_GUIDE_PIN_HEIGHT_M,
    ASSUMED_HOOK_CIRCLE_RADIUS_M, ASSUMED_LEG_BASE_DEPTH_M, ASSUMED_LEG_BASE_RADIUS_M,
    ASSUMED_LEG_PAIR_HALF_ANGLE_DEG, ASSUMED_LEG_RING_RADIUS_M, ASSUMED_MAX_EXTENSION_M,
    ASSUMED_PETAL_BASE_DIAMETER_M, ASSUMED_PETAL_CONE_ANGLE_DEG, ASSUMED_PETAL_EDGE_TAPER_DEG,
    ASSUMED_PETAL_HEIGHT_M, ASSUMED_PETAL_ROOT_PLAY_DEG, ASSUMED_PETAL_ROOT_SPAN_DEG,
    ASSUMED_READY_EXTENSION_M, ASSUMED_RING_BORE_PLAY_M, ASSUMED_STRIKER_PLATE_RADIUS_M,
    ASSUMED_STRIKER_RADIUS_M, FIXITY_COUNT, GUIDE_PIN_COUNT, HOOK_COUNT, IN_TO_M, PETAL_COUNT,
    READY_TO_HOOK_GAP_M,
};

/// Metres per foot (exact).
pub const FT_TO_M: f64 = 0.3048;

/// Newtons per pound-force (exact).
pub const LBF_TO_N: f64 = 4.448_221_615_260_5;

/// Newton-metres per inch-pound-force (exact).
pub const IN_LBF_TO_N_M: f64 = 0.112_984_829_027_616_7;

/// Holding force of one electromagnet on its striker (`200 lbf = 889.64 N`).
pub const MAGNET_HOLD_FORCE_N: f64 = 200.0 * LBF_TO_N;

/// Depth below a petal surface inside which a point is still treated as
/// touching that surface.
pub const ASSUMED_PETAL_SHELL_DEPTH_M: f64 = 0.030;

/// Mass of the moving capture ring with petals, magnets and load cells (`kg`).
pub const ASSUMED_RING_MASS_KG: f64 = 30.0;

/// Air gap at which the magnet force has fallen to one quarter of its hold
/// value (`F = F_hold / (1 + g/g0)^2`).
pub const ASSUMED_MAGNET_GAP_SCALE_M: f64 = 0.001;

/// Gap at all three capture sensors that declares the mating planes coplanar
/// and energises the magnets (NDS IDD F §4.1.2.4).
pub const ASSUMED_CAPTURE_SENSOR_GAP_M: f64 = 0.002;

/// Compressive resistance of the passive side before capture (NDS IDD F §4.1.2.5
/// `[R.LIDS.5014]`: `6 lbf` max per side).
pub const PRECAPTURE_RESISTANCE_PER_SIDE_N: f64 = 6.0 * LBF_TO_N;

/// Stiffness of a magnet pole face seated on a rigidly mounted striker plate (`N/m`).
pub const ASSUMED_RIGID_STRIKER_STIFFNESS_N_M: f64 = 5.0e6;

/// Design requirement on the magnet/striker mount seating stiffness (`N/m`).
pub const DESIGN_REQUIRED_STRIKER_MOUNT_STIFFNESS_N_M: f64 = 5.0e5;

/// Contact stiffness coefficient of `F = k d^1.5` (MSFC CFM Table 3: `40,000 lbf/ft^1.5`).
pub const ASSUMED_CONTACT_STIFFNESS_N_M15: f64 = 40_000.0 * LBF_TO_N / 0.168_277_246_6;

/// Exponent of the contact force law (MSFC CFM Table 3).
pub const CONTACT_STIFFNESS_EXPONENT: f64 = 1.5;

/// Hunt-Crossley damping factor `a` of `F = k d^e (1 + a v)` (`s/m`).
pub const ASSUMED_CONTACT_DAMPING_S_M: f64 = 2.0;

/// Coefficient of friction of sliding guide surfaces (MSFC CFM Table 3).
pub const CONTACT_FRICTION_COEFFICIENT: f64 = 0.15;

/// Sliding speed below which Coulomb friction is smoothed (`m/s`).
pub const ASSUMED_FRICTION_REGULARISATION_M_S: f64 = 0.001;

/// Actuator stiffness while holding position inside its slip level (`N/m`).
pub const ASSUMED_LEG_STIFFNESS_N_M: f64 = 1.0e5;

/// Actuator damping while holding position (`N s/m`).
pub const ASSUMED_LEG_DAMPING_N_S_M: f64 = 2.0e3;

/// Time constant with which a slipping actuator's held position follows the load (`s`).
pub const ASSUMED_LEG_SLIP_TIME_S: f64 = 0.010;

/// Penalty stiffness of an actuator end stop (`N/m`).
pub const ASSUMED_LEG_STOP_STIFFNESS_N_M: f64 = 2.0e6;

/// Slip force of one actuator while reaching for capture (SIMAC Table 5: `15 lbf`).
pub const DESIGN_LUNGE_SLIP_FORCE_N: f64 = 15.0 * LBF_TO_N;

/// Slip force of one actuator while attenuating (SIMAC Table 5: `80 lbf`).
pub const DESIGN_ATTENUATE_SLIP_FORCE_N: f64 = 80.0 * LBF_TO_N;

/// No-load actuator extension rate after first contact (SIMAC Table 5: `4 in/s`).
pub const DESIGN_LUNGE_RATE_M_S: f64 = 4.0 * IN_TO_M;

/// Reduced mass of the vehicle pair the SIMAC slip levels were sized for (`kg`).
pub const SIMAC_REFERENCE_REDUCED_MASS_KG: f64 = 2_500.0;

/// Least ratio of the six actuators' combined reach force to passive pre-capture resistance.
pub const DESIGN_REACH_FORCE_MARGIN: f64 = 3.0;

/// Post-contact thrust as a fraction of the six actuators' combined reach slip force.
pub const DESIGN_POST_CONTACT_THRUST_FRACTION: f64 = 0.5;

/// Largest lateral travel of the ring centre from the tunnel axis before failure (`m`).
pub const ASSUMED_RING_LATERAL_TRAVEL_M: f64 = 0.15;

/// Actuator rate while aligning and retracting (`m/s`).
pub const DESIGN_RETRACT_RATE_M_S: f64 = 0.010;

/// Load-cell force that declares first contact and starts the reach (`N`).
pub const ASSUMED_CONTACT_DETECT_FORCE_N: f64 = 2.0;

/// Preload of one hook pair (`N`).
pub const DESIGN_HOOK_PRELOAD_N: f64 = 5_000.0;

/// Stiffness of one hook pair in series (`N/m`).
pub const ASSUMED_HOOK_STIFFNESS_N_M: f64 = 5.0e6;

/// Time for the hook drive to close and lock (`s`).
pub const ASSUMED_HOOK_CLOSE_TIME_S: f64 = 30.0;

/// Stiffness of the mating flange face at one hook station (`N/m`).
pub const ASSUMED_FLANGE_STIFFNESS_N_M: f64 = 2.0e7;

/// Radial play of a guide pin in its receptacle (`m`).
pub const ASSUMED_GUIDE_PIN_PLAY_M: f64 = 0.0005;

/// Lateral stiffness of an engaged guide pin (`N/m`).
pub const ASSUMED_GUIDE_PIN_STIFFNESS_N_M: f64 = 5.0e6;

/// Longest free drift a docking may take (`s`, iLIDS TRS `R.LIDS.0073`: 20 min).
pub const FREE_DRIFT_LIMIT_S: f64 = 20.0 * 60.0;

/// Time after first contact by which capture must be indicated (`s`).
pub const ASSUMED_CAPTURE_TIMEOUT_S: f64 = 10.0;

/// Actuator rate below which the ring is taken as settled (`m/s`).
pub const ASSUMED_SETTLED_RATE_M_S: f64 = 0.0005;

/// Time the ring must stay settled before the next phase starts (`s`).
pub const ASSUMED_SETTLED_DWELL_S: f64 = 2.0;

/// Upper closing rate of the LIDS contact envelope (`0.15 ft/s` in `m/s`).
pub const CLOSING_RATE_SCALE_M_S: f64 = 0.15 * FT_TO_M;
