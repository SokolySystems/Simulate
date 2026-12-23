//! The version of the types on the link.

use serde_reflection::{ContainerFormat, Registry, Samples, Tracer, TracerConfig};
use sim3x_avionics::Command;
use sim3x_avionics::aircraft::{BandKind, StationKind};
use sim3x_avionics::command::{
    AlertCommand, AudioSwitch, CheckCommand, LoadCommand, NavCommand, RadioCommand, Select,
    Setting, TunerId, VnavCommand,
};
use sim3x_avionics::navdata::{AltitudeLimit, ApproachGuidance, FixRole, PointKind, ProcedureKind};
use sim3x_avionics::sensed::units::{ComFault, NavFault, TransponderFault};
use sim3x_avionics::sensed::{AdvisoryKind, NavGuidance};
use sim3x_avionics::suite::Reversion;
use sim3x_avionics::suite::afcs::{AfcsKey, Disconnect, Lateral, SpeedLimit, Vertical};
use sim3x_avionics::suite::alerts::{AlertLevel, Sound};
use sim3x_avionics::suite::engine::EngineCommand;
use sim3x_avionics::suite::fms::{
    CdiScale, FlightPhase, LegKind, PlanCommand, PlanSource, PointOrigin, Transition,
};
use sim3x_avionics::suite::hazards::{HazardKind, Nearness, Threat};
use sim3x_avionics::suite::nav::{BearingSource, NavSource, SourceKind, ToFrom, VerticalKind};
use sim3x_avionics::suite::radios::{Band, Isolation, TransponderMode, UserFrequencyCommand};
use sim3x_avionics::suite::settings::{
    BacklightControl, ColourMode, DataField, FlightField, FuelField, GMeterView, Inset, KnobAction,
    LocationFormat, MapDatum, MapOrientation, NextWaypointAlarm, PlaceField, PlanField,
    PressureUnit, Side, StartupPage, TimeFormat, WindView,
};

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
        AdvisoryKind, AfcsKey, AlertCommand, AlertLevel, AltitudeLimit, ApproachGuidance,
        AudioSwitch, Band, BandKind, BearingSource, CdiScale, CheckCommand, ColourMode, ComFault, Command,
        DataField, Disconnect, EngineCommand, FixRole, FlightField, FlightPhase, FuelField,
        GMeterView, HazardKind, Inset, Isolation, KnobAction, Lateral, LegKind, LoadCommand,
        MapOrientation, NavCommand, NavFault, NavGuidance, NavSource, Nearness, NextWaypointAlarm, PlaceField,
        PlanCommand, PlanField, PlanSource, PointKind, PointOrigin, ProcedureKind, RadioCommand,
        Reversion, Select, Setting, Side, Sound, SourceKind, SpeedLimit, StationKind, Threat,
        TimeFormat, TimerCommand, ToFrom, Transition, TransponderFault, TransponderMode, TunerId, UserFrequencyCommand, Vertical,
        VerticalKind, VnavCommand, WindView, CrewAction, Received, BacklightControl,
        LocationFormat, MapDatum, PressureUnit, StartupPage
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
    assert_eq!(
        (PROTOCOL.version(), number),
        (1, 18_002_611_576_792_638_488)
    );
}
