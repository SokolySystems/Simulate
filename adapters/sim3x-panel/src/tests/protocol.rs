//! The version of the types on the link.

use serde_reflection::{ContainerFormat, Registry, Samples, Tracer, TracerConfig};
use sim3x_avionics::Command;
use sim3x_avionics::aircraft::{BandKind, StationKind};
use sim3x_avionics::command::{
    AlertCommand, AudioSwitch, CheckCommand, NavCommand, RadioCommand, Select, Setting, TunerId,
    VnavCommand,
};
use sim3x_avionics::navdata::{
    AltitudeLimit, ApproachGuidance, Database, FixRole, PointKind, ProcedureKind,
};
use sim3x_avionics::navdata::{UserSymbol, WantedSurface};
use sim3x_avionics::sensed::units::{ComFault, NavFault, TransponderFault};
use sim3x_avionics::sensed::{
    AdvisoryKind, AirmetKind, FaultKind, Intensity, NavGuidance, ReceiverState, Reported, SkyCover,
    TrafficService, Unit,
};
use sim3x_avionics::suite::afcs::{AfcsKey, Disconnect, Lateral, SpeedLimit, Vertical};
use sim3x_avionics::suite::alerts::{AlertLevel, MinimumsStage, Sound};
use sim3x_avionics::suite::engine::EngineCommand;
use sim3x_avionics::suite::fms::{
    CardCommand, CardFile, CardJob, CardOutcome, CdiScale, FileFault, FlightPhase, LegKind,
    PlanCommand, PlanEdit, PlanSource, PointOrigin, StoredCommand, Transition, UserCommand,
};
use sim3x_avionics::suite::hazards::{HazardKind, Nearness, Threat};
use sim3x_avionics::suite::load::LoadCommand;
use sim3x_avionics::suite::logs::LogCommand;
use sim3x_avionics::suite::logs::track::{TrackCommand, TrackPart};
use sim3x_avionics::suite::messages::Notice;
use sim3x_avionics::suite::nav::{BearingSource, NavSource, SourceKind, ToFrom, VerticalKind};
use sim3x_avionics::suite::proximity::ProximityCommand;
use sim3x_avionics::suite::radios::{Band, Isolation, TransponderMode, UserFrequencyCommand};
use sim3x_avionics::suite::receiver::{GpsCommand, GpsState};
use sim3x_avionics::suite::settings::{
    Airways, AltitudeMode, BacklightControl, CautionElevation, ColourMode, DataField, DetailLevel,
    FlightField, FuelField, GMeterView, Inset, KnobAction, LocationFormat, LookAhead, MapDatum,
    MapOrientation, MapType, NextWaypointAlarm, PlaceField, PlanField, PressureUnit, RecordMode,
    Sensitivity, Shown, Side, StartupPage, TextSize, TimeFormat, TrackColour, TrackInterval,
    TrackVector, WindView,
};
use sim3x_avionics::suite::{AhrsInput, Reversion};

use sim3x_avionics::suite::timers::TimerCommand;

use crate::{CrewAction, PROTOCOL, Received};

/// Every type on the link, with all its fields and variants. The tracer refuses to finish
/// while it has not seen all of an enumeration, so one missing below is noticed.
fn types_on_the_link() -> Registry {
    let samples = Samples::new();
    let mut tracer = Tracer::new(TracerConfig::default());
    macro_rules! trace {
        ($($kind:ty),* $(,)?) => {
            $(tracer.trace_type::<$kind>(&samples).unwrap();)*
        };
    }
    trace! {
        AdvisoryKind, AfcsKey, AhrsInput, AirmetKind, Airways, AlertCommand, AlertLevel, AltitudeLimit, AltitudeMode, ApproachGuidance, AudioSwitch, BacklightControl, Band, BandKind, BearingSource, CardCommand, CardFile, CardJob, CardOutcome, CautionElevation, CdiScale, CheckCommand, ColourMode, ComFault, Command, CrewAction, DataField, Database, DetailLevel, Disconnect, EngineCommand, FaultKind, FileFault, FixRole, FlightField, FlightPhase, FuelField, GMeterView, GpsCommand, GpsState, HazardKind, Inset, Intensity, Isolation, KnobAction, Lateral, LegKind, LoadCommand, LocationFormat, LogCommand, LookAhead, MapDatum, MapOrientation, MapType, MinimumsStage, NavCommand, NavFault, NavGuidance, NavSource, Nearness, NextWaypointAlarm, Notice, PlaceField, PlanCommand, PlanEdit, PlanField, PlanSource, PointKind, PointOrigin, PressureUnit, ProcedureKind, ProximityCommand, RadioCommand, Received, ReceiverState, RecordMode, Reported, Reversion, Select, Sensitivity, Setting, Shown, Side, SkyCover, Sound, SourceKind, SpeedLimit, StartupPage, StationKind, StoredCommand, TextSize, Threat, TimeFormat, TimerCommand, ToFrom, TrackColour, TrackCommand, TrackInterval, TrackPart, TrackVector, TrafficService, Transition, TransponderFault, TransponderMode, TunerId, Unit, UserCommand, UserFrequencyCommand, UserSymbol, Vertical, VerticalKind, VnavCommand, WantedSurface, WindView,
    }
    // The altitude alerter and the autopilot keep these to themselves, and are in every
    // state.
    for name in ["Stage", "Rejoin"] {
        while tracer.check_incomplete_enum(name).is_some() {
            tracer.trace_type_once::<Received>(&samples).unwrap();
        }
    }
    let types = tracer.registry().unwrap();
    // A variant that was seen by its name alone still has a number from the far end.
    for (name, kind) in &types {
        if let ContainerFormat::Enum(variants) = kind {
            let last = variants.keys().next_back().copied();
            assert_eq!(last, Some(variants.len() as u32 - 1), "{name}");
        }
    }
    types
}

/// Both ends must read the same types from the same bytes, down to the last command. When
/// this fails, one of them has changed: raise the version of [`PROTOCOL`], and write the new
/// pair here.
#[test]
fn the_version_goes_up_with_every_change_to_what_is_sent() {
    let types = format!("{:?}", types_on_the_link());
    // FNV-1a.
    let number = types.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    assert_eq!((PROTOCOL.version(), number), (1, 5_217_932_420_177_396_003));
}
