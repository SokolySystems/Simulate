//! Geometry of the active `54"` LIDS-lineage docking ring and of a passive
//! Soft Capture Mechanism (SCM), shared between OpenUSD port models and the
//! compliant docking contact solver (`crate::docking`).
//!
//! Every value is quoted from a public primary document (named with its
//! figure), measured on a NASA photograph (named, with the scale reference),
//! or is a named `ASSUMED_*` / `DESIGN_*` constant whose comment states why no
//! source exists.
//!
//! Source keys:
//! - **NDS IDD F**: JSC-65795 Rev F, NASA Docking System Interface Definitions
//!   Document (NTRS 20120006490), the magnetic-capture descendant of LIDS.
//! - **IDSS E**: International Docking System Standard IDD Rev E (NTRS
//!   20170001546).
//! - **SCRS FS**: NASA Facts FS-2007-08-088-GSFC, "The Soft Capture and
//!   Rendezvous System".
//! - **EDU-54**: T. LaBauve, "Low Impact Docking System (LIDS)" (NTRS
//!   20090007783).
//! - **KSC-08pd2432 / -2437**: NASA photographs of the flight SCM; ratios are
//!   measured against the SCM ring outside diameter.

mod layout;

#[cfg(test)]
mod tests;

pub use layout::{
    HOOK_JAW_HEIGHT_M, HookPose, PetalDrawing, PetalProfile, active_petal_azimuths_rad,
    hexapod_base_joint, hexapod_ring_joint, hook_azimuths_rad, hook_pose, jaw_azimuths_rad,
    scene_azimuth_rad, scene_radial, scm_jaw_height_m, scm_petal_azimuths_rad,
    scm_ring_outer_radius_m, scm_ring_thickness_m, scm_truss_height_at_m, striker_azimuths_rad,
};

/// Metres per inch (exact).
pub const IN_TO_M: f64 = 0.0254;

/// Scene `y` of the aft bulkhead plane behind an aft-mounted SCM (`m`).
pub const AFT_BULKHEAD_SCENE_Y_M: f64 = 0.600;

/// Scene `y` of the hard-capture mating plane when docked (`m`).
pub const DOCKED_MATE_PLANE_Y_M: f64 = 0.138;

/// Guide petals per ring. NDS IDD F §4.1.2.1: "Three guide petals mount to the
/// soft capture ring and face inward ... equally spaced".
pub const PETAL_COUNT: usize = 3;

/// Diameter at which the petal cone meets the soft-capture mating plane.
/// NDS IDD F §3.4 and Figure 4-3: "intersects the conic outline of the guide
/// petals at a diameter of 41.14 in. (1045 mm)". The SCM's own drawing is not
/// public; using the iLIDS value for it is an assumption of lineage.
pub const ASSUMED_PETAL_BASE_DIAMETER_M: f64 = 1.045;

/// Petal cone half-angle from the docking axis. IDSS E Figure 3.1.1.1-3 gives
/// 45 deg (+0 deg 30 min); NDS IDD F Figure 4-3 draws the same 45 deg.
pub const ASSUMED_PETAL_CONE_ANGLE_DEG: f64 = 45.0;

/// Petal height above the mating plane, measured on the flight SCM:
/// KSC-08pd2437 shows the petals 0.17 +/- 0.02 of the ring outside diameter
/// below its face: 0.228 m on the petal-base scale, 0.233 m on the 54-in
/// scale ([`SCM_RING_OUTER_RADIUS_M`]); 0.228 +/- 0.03 m.
pub const ASSUMED_PETAL_HEIGHT_M: f64 = 0.17 * 2.0 * SCM_RING_OUTER_RADIUS_M;

/// Azimuth span of a petal root. IDSS E Figure 3.2.2.1-2 "60 deg REF"; NDS IDD
/// F Figure 4-9 "3X 60 deg"; analog.
pub const ASSUMED_PETAL_ROOT_SPAN_DEG: f64 = 60.0;

/// Slant of a petal side edge. NDS IDD F Figure 4-10 "(35.5 deg)" REF, the
/// lineage of the 1045 mm petal base; IDSS E Figure 3.2.2.1-4 gives 32 deg 30
/// min for its larger petal.
pub const ASSUMED_PETAL_EDGE_TAPER_DEG: f64 = 35.5;

/// Azimuth play between interleaved petal roots at full mate, per side. No
/// public tolerance exists for the SCM petals.
pub const ASSUMED_PETAL_ROOT_PLAY_DEG: f64 = 0.5;

/// Radial play between a petal root and the opposing ring bore. IDSS E Figure
/// 3.2.2.1-4 shows a 1 mm (+0.36) relief at the petal root.
pub const ASSUMED_RING_BORE_PLAY_M: f64 = 0.001;

/// Ready-to-capture ring extension above the hard-capture mating plane.
/// NDS IDD F Figure 4-3 note: "Reference ready-to-dock extension = 12.5
/// (317.)" in. (mm); analog for a 54-inch-class ring.
pub const ASSUMED_READY_EXTENSION_M: f64 = 0.317;

/// Largest ring extension. NDS IDD F Figure 4-3 note: "Maximum extension =
/// 20.63 (524)" in. (mm); analog.
pub const ASSUMED_MAX_EXTENSION_M: f64 = 0.524;

/// Radius of the three magnet/striker centres, measured on the flight SCM:
/// KSC-08pd2432 puts the striker plates on a circle 0.91 +/- 0.01 of the ring
/// outside diameter ([`SCM_RING_OUTER_RADIUS_M`]).
pub const ASSUMED_STRIKER_RADIUS_M: f64 = SCM_STRIKER_CIRCLE_OVER_OD * SCM_RING_OUTER_RADIUS_M;

/// Striker circle over the SCM ring outside diameter, KSC-08pd2432.
pub const SCM_STRIKER_CIRCLE_OVER_OD: f64 = 0.91;

/// Azimuth of a striker from the SCM petal next to it, measured on
/// KSC-08pd2432: 18, 18 and 21 deg, all the same way round, 19 +/- 5 deg.
pub const SCM_STRIKER_FROM_PETAL_DEG: f64 = 19.0;

/// Radius of a striker plate, measured on KSC-08pd2432 as 0.065 +/- 0.007 of
/// the ring outside diameter (Ø87 +/- 9 mm).
pub const ASSUMED_STRIKER_PLATE_RADIUS_M: f64 = 0.065 * SCM_RING_OUTER_RADIUS_M;

/// Radius of a magnet pole face. NDS IDD F Figure 4-13 "MAGNET Ø2.50 \[63,5\]".
pub const MAGNET_POLE_RADIUS_M: f64 = 0.5 * 2.50 * IN_TO_M;

/// Azimuth of a soft-capture sensor from its magnet. NDS IDD F Figure 4-13
/// "3X EQUALLY SPACED SCS SENSOR Ø.50 \[12,7\]" drawn 7 deg from the magnet.
pub const SENSOR_OFFSET_FROM_MAGNET_DEG: f64 = 7.0;

/// Radius of a soft-capture sensor plunger (NDS IDD F Figure 4-13 Ø0.50 in).
pub const SENSOR_RADIUS_M: f64 = 0.5 * 0.50 * IN_TO_M;

/// Number of linear actuators. NDS IDD F §3.1: "Electro-Mechanical Actuators
/// (EMAs) in a Stewart platform configuration".
pub const ACTUATOR_COUNT: usize = 6;

/// Radius of the actuator base joints on the servicer tunnel. Not public.
pub const ASSUMED_LEG_BASE_RADIUS_M: f64 = 0.600;

/// Radius of the actuator joints on the capture ring. Not public.
pub const ASSUMED_LEG_RING_RADIUS_M: f64 = 0.570;

/// Depth of the actuator base joints below the hard-capture mating plane.
pub const ASSUMED_LEG_BASE_DEPTH_M: f64 = 0.250;

/// Half the azimuth between the two joints of a pair, base and ring.
pub const ASSUMED_LEG_PAIR_HALF_ANGLE_DEG: f64 = 20.0;

/// Hook pairs of the hard-capture system. NDS IDD F §4.1.3.4: "12 active
/// hooks on one system engage 12 passive hooks on the mating system".
pub const HOOK_COUNT: usize = 12;

/// Radius of the hook pivots on the servicer.
pub const ASSUMED_HOOK_CIRCLE_RADIUS_M: f64 =
    SCM_RING_OUTER_RADIUS_M + ASSUMED_HOOK_RIM_CLEARANCE_M;

/// Radial clearance of a hook pivot's arm outside the SCM rim. Not public.
pub const ASSUMED_HOOK_RIM_CLEARANCE_M: f64 = 0.0165;

/// Flange separation at which hooks may be driven. IDSS E §3.2.3.7 states
/// sensor forces "at a separation of >= 4.2 mm between the HCS Mating Planes".
pub const READY_TO_HOOK_GAP_M: f64 = 0.0042;

/// Guide pins of the hard-capture interface (IDSS E §3.2.3.3: "two guide
/// pins and two guide pin receptacles").
pub const GUIDE_PIN_COUNT: usize = 2;

/// Height at which a guide pin enters its receptacle.
pub const ASSUMED_GUIDE_PIN_HEIGHT_M: f64 = 0.020;

/// Guide pin diameter.
pub const ASSUMED_GUIDE_PIN_DIAMETER_M: f64 = 0.025;

/// Inside radius of the active hard-capture tunnel, which the retracted
/// capture ring stows in.
pub const ASSUMED_TUNNEL_INNER_RADIUS_M: f64 = ASSUMED_ACTIVE_RING_OUTER_RADIUS_M + 0.010;

/// Radius of the SCM's fixity to the client bulkhead. SCRS FS: the SCM is
/// "about 72 inches in diameter".
pub const ASSUMED_FIXITY_RADIUS_M: f64 = 36.0 * IN_TO_M;

/// Number of client fixity locations.
pub const FIXITY_COUNT: usize = 3;

/// Overall SCM height. SCRS FS: "About 72 inches in diameter and 2 feet high".
pub const SCM_OVERALL_HEIGHT_M: f64 = 24.0 * IN_TO_M;

/// SCM ring inside over outside diameter, measured on KSC-08pd2432: 0.78 +/- 0.02.
pub const SCM_RING_ID_OVER_OD: f64 = 0.78;

/// Outside radius of the SCM ring (0.671 m, Ø52.8 in).
pub const SCM_RING_OUTER_RADIUS_M: f64 =
    (0.5 * ASSUMED_PETAL_BASE_DIAMETER_M + ASSUMED_RING_BORE_PLAY_M) / SCM_RING_ID_OVER_OD;

/// SCM ring axial thickness over its outside diameter, measured on KSC-08pd2437.
pub const SCM_RING_THICKNESS_OVER_OD: f64 = 0.07;

/// Azimuth of the SCM jaws (berthing-pin clamps) from the nearest SCM petal.
pub const SCM_JAW_FROM_PETAL_DEG: f64 = 60.0;

/// Scene azimuth (from `+X` toward `+Z`) of the docking interface's `0`
/// azimuth, at which the first active petal stands.
pub const ASSUMED_INTERFACE_CLOCK_SCENE_DEG: f64 = -30.0;

/// Outside radius of the active capture ring.
pub const ASSUMED_ACTIVE_RING_OUTER_RADIUS_M: f64 =
    ASSUMED_STRIKER_RADIUS_M + MAGNET_POLE_RADIUS_M + 0.012;

/// Axial depth of the active capture ring below its mating face. Not public.
pub const ASSUMED_ACTIVE_RING_DEPTH_M: f64 = 0.050;

/// Radial overhang of a closed hook jaw inside the SCM ring rim. Not public.
pub const ASSUMED_HOOK_BITE_M: f64 = 0.022;

/// Distance of the SCM target face behind the SCM mating plane.
pub const ASSUMED_TARGET_DEPTH_M: f64 = 0.290;

/// Largest radius of the SCM's centre target plate, measured on KSC-08pd2432
/// as 0.13 of the ring outside diameter.
pub const SCM_TARGET_PLATE_OVER_OD: f64 = 0.13;

/// Radius at which the SCM truss arms leave the rear face of the SCM ring.
pub const ASSUMED_SCM_TRUSS_ROOT_RADIUS_M: f64 = 0.550;

/// Half depth of an SCM truss arm (`m`).
pub const ASSUMED_SCM_TRUSS_HALF_DEPTH_M: f64 = 0.035;

/// Half height of an SCM jaw box (`m`), which sits against the aft bulkhead.
pub const ASSUMED_SCM_JAW_HALF_HEIGHT_M: f64 = 0.070;

/// Recess of the passive capture ring's face behind the striker tops.
/// NDS IDD F Figure 4-7: "SCS MATING PLANE (TOP OF MAGNETIC STRIKERS)", `.059 in`.
pub const SCM_RING_FACE_RECESS_M: f64 = 0.059 * IN_TO_M;
