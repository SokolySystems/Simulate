//! Camera mounting roles and the semantic part roles they cull ownship parts by.

/// Camera mounting role governing interior/glass/wing self-occlusion culling on ownship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlotCameraRole {
    /// Unobstructed forward HUD / boresight view hiding all ownship airframe and propeller parts.
    HudForward,
    /// Pilot eye inside a closed cabin: sees the cabin, the cowl over the glareshield and the
    /// wing and strut through the windows, but not the pilot's own body.
    CockpitInterior,
    /// Pilot eye in an open-view cockpit (a fighter's bubble canopy), which sees the
    /// whole airframe around it but not the pilot's own body.
    PilotEye,
    /// Left cabin window camera looking abeam under the high wing and strut.
    LeftCabinWindow,
    /// Belly nadir optical navigation camera with unobstructed downward view.
    BellyNadir,
    /// External camera (chase, tower PTZ, wingtip, flyby) viewing the complete aircraft.
    #[default]
    External,
}

/// Semantic articulation role authored via `custom token sim:partRole` on each USD `Mesh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartRole {
    /// Main fuselage, empennage, and wheel-pant exterior skin.
    CabinExterior,
    /// Cabin interior liner and instrument glare shield.
    CabinInterior,
    /// The seated pilot, hidden from the pilot's own eye.
    PilotFigure,
    /// Forward engine cowling visible ahead of the windshield from the pilot seat.
    NoseCowling,
    /// High-wing structure visible from external and cabin-window cameras.
    WingStructure,
    /// Wing skin fittings and service panels outside the aerodynamic reference surface.
    WingHardware,
    /// Diagonal wing lift struts and pitot hardware.
    WingStrut,
    /// Fixed or retractable landing-gear struts and open wheel-bay doors.
    GearStruts,
    /// Left fixed-gear spring from a travelling axle to an inboard sill socket.
    SpringLeft,
    /// Right fixed-gear spring from a travelling axle to an inboard sill socket.
    SpringRight,
    /// Flashing red anti-collision fin beacon lens.
    BeaconLight,
    /// Retractable under-wing or leading-edge landing light assembly.
    LandingLight,
    /// Translucent cabin windshield and side/rear windows.
    CabinGlass,
    /// Polished nose spinner cone rotating with the propeller hub.
    PropellerSpinner,
    /// Solid twisted propeller blades and safety tips (visible at low RPM / stopped).
    PropellerBlades,
    /// Translucent motion-blurred propeller disc annulus (visible at running RPM).
    PropellerDisc,
    /// Left trailing-edge electric slotted flap.
    FlapLeft,
    /// Right trailing-edge electric slotted flap.
    FlapRight,
    /// Left outboard differential aileron.
    AileronLeft,
    /// Right outboard differential aileron.
    AileronRight,
    /// Horizontal-tail elevator.
    Elevator,
    /// Swept vertical-fin rudder.
    Rudder,
    /// Left V-tail ruddervator hinged about local `+X`, deflecting by
    /// `elevator_rad - rudder_rad` so it mixes pitch and yaw.
    RuddervatorLeft,
    /// Right V-tail ruddervator hinged about local `+X`, deflecting by
    /// `elevator_rad + rudder_rad` so it mixes pitch and yaw.
    RuddervatorRight,
    /// Steerable nosewheel tire and hubcap.
    NoseWheel,
    /// Steerable nose fork and axle translating with the nosewheel, without its spin.
    NoseFork,
    /// Left brake carrier and axle translating with the suspension.
    BrakeLeft,
    /// Right brake carrier and axle translating with the suspension.
    BrakeRight,
    /// Left main-gear tire and hubcap.
    WheelLeft,
    /// Right main-gear tire and hubcap.
    WheelRight,
    /// An instrument needle turning about its part-local `+Y` (the dial normal,
    /// into the panel) by the angle of its [`UsdMeshPart::needle_channel`],
    /// clockwise from twelve o'clock as the pilot sees the dial.
    ///
    /// [`UsdMeshPart::needle_channel`]: super::UsdMeshPart::needle_channel
    InstrumentNeedle,
    /// A flat face a display texture maps onto (an instrument dial), with `uv`
    /// spanning `0..1` across it (`u` right, `v` down).
    DisplaySurface,
    /// A drum window's digit wheel turning about its part-local `+X` by the
    /// position of its [`UsdMeshPart::needle_channel`] wheel channel, and
    /// hidden while its slot's drum shows no value.
    ///
    /// [`UsdMeshPart::needle_channel`]: super::UsdMeshPart::needle_channel
    InstrumentDrum,
    /// A dial's failure flag, shown while the layout slot its
    /// [`UsdMeshPart::needle_channel`] names is flagged.
    ///
    /// [`UsdMeshPart::needle_channel`]: super::UsdMeshPart::needle_channel
    InstrumentFlag,
    /// A dial's moving card, such as a gyro horizon's bar, turning about its
    /// part-local `+Y` and travelling down its turned vertical as its
    /// [`UsdMeshPart::needle_channel`] card channel says.
    ///
    /// [`UsdMeshPart::needle_channel`]: super::UsdMeshPart::needle_channel
    InstrumentCard,
    /// An Indicate scale, gyro, shutter or pointer with a physical drive.
    InstrumentPlate(sim_indicate::analog::Link),
    /// Frequency, station identifier and course for a physical NAV radio.
    NavReadout(sim_indicate::analog::Input),
    /// Clock, mechanical hour window or annunciator on a conventional panel.
    EngineWindow(sim_indicate::analog::auxiliary::Window),
    /// A cockpit control (wheel, lever, pedal, trim wheel) moving on its
    /// [`UsdMeshPart::control_joints`].
    ///
    /// [`UsdMeshPart::control_joints`]: super::UsdMeshPart::control_joints
    CockpitControl,
}

impl PartRole {
    /// Cabin furnishings, controls and complete dial stacks live and cull together.
    pub(crate) fn is_cabin(self) -> bool {
        matches!(
            self,
            Self::CabinInterior | Self::CockpitControl | Self::DisplaySurface
        ) || self.is_dial_detail()
    }

    /// Moving details and readouts inside an instrument. Keep the fixed faces
    /// and placards, which can also fill a cutout in the physical panel.
    pub(crate) fn is_dial_detail(self) -> bool {
        matches!(
            self,
            Self::InstrumentNeedle
                | Self::InstrumentCard
                | Self::InstrumentPlate(_)
                | Self::NavReadout(_)
                | Self::EngineWindow(_)
                | Self::InstrumentDrum
                | Self::InstrumentFlag
        )
    }

    pub(crate) fn from_token(token: &str) -> Self {
        match token {
            "cabin_interior" => Self::CabinInterior,
            "pilot_figure" => Self::PilotFigure,
            "nose_cowling" => Self::NoseCowling,
            "wing_structure" => Self::WingStructure,
            "wing_hardware" => Self::WingHardware,
            "wing_strut" => Self::WingStrut,
            "gear_struts" => Self::GearStruts,
            "spring_left" => Self::SpringLeft,
            "spring_right" => Self::SpringRight,
            "beacon_light" => Self::BeaconLight,
            "landing_light" => Self::LandingLight,
            "cabin_glass" => Self::CabinGlass,
            "propeller_spinner" => Self::PropellerSpinner,
            "propeller_blades" => Self::PropellerBlades,
            "propeller_disc" => Self::PropellerDisc,
            "flap_left" => Self::FlapLeft,
            "flap_right" => Self::FlapRight,
            "aileron_left" => Self::AileronLeft,
            "aileron_right" => Self::AileronRight,
            "elevator" => Self::Elevator,
            "rudder" => Self::Rudder,
            "ruddervator_left" => Self::RuddervatorLeft,
            "ruddervator_right" => Self::RuddervatorRight,
            "nose_wheel" => Self::NoseWheel,
            "nose_fork" => Self::NoseFork,
            "brake_left" => Self::BrakeLeft,
            "brake_right" => Self::BrakeRight,
            "wheel_left" => Self::WheelLeft,
            "wheel_right" => Self::WheelRight,
            "instrument_needle" => Self::InstrumentNeedle,
            "display_surface" => Self::DisplaySurface,
            "instrument_drum" => Self::InstrumentDrum,
            "instrument_flag" => Self::InstrumentFlag,
            "cockpit_control" => Self::CockpitControl,
            "instrument_card" => Self::InstrumentCard,
            _ => Self::CabinExterior,
        }
    }
}

pub(super) fn role_visible_to_camera(role: PartRole, camera: SlotCameraRole) -> bool {
    use PartRole::{CabinExterior, CabinGlass, PilotFigure};
    match camera {
        SlotCameraRole::External => true,
        SlotCameraRole::HudForward | SlotCameraRole::BellyNadir => false,
        SlotCameraRole::CockpitInterior | SlotCameraRole::PilotEye => role != PilotFigure,
        SlotCameraRole::LeftCabinWindow => {
            !role.is_cabin() && !matches!(role, CabinExterior | CabinGlass | PilotFigure)
        }
    }
}
