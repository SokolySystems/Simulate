//! The setup of what the aircraft is flown by.

use sim3x_avionics::command::{Command, RadioCommand, Select, Setting};
use sim3x_avionics::suite::afcs::AfcsKey;
use sim3x_avionics::suite::fms::{CdiScale, FlightPhase, PlanCommand, Transition};
use sim3x_avionics::suite::settings::{GMeterView, KnobAction, PfdSetup, Side, WindView};

use super::super::super::View;
use super::super::super::act::{Act, Entry, NumberFor, TextFor};
use super::super::super::forms::Row;
use super::super::options::pfd_choice;
use super::choice;

pub(super) fn pfd(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.pfd;
    let on = [("Off", false), ("On", true)];
    let side = if view.suite.settings.display.split_side == Side::Left {
        "Right Side Knob Action"
    } else {
        "Left Side Knob Action"
    };
    let switch = |name, now, put: fn(&mut PfdSetup, bool)| pfd_choice(setup, name, now, &on, put);
    let winds = [
        ("Off", WindView::Off),
        ("Speed/Dir", WindView::SpeedAndDirection),
        ("Head/X-wind", WindView::Components),
    ];
    let knobs = [
        ("Course/Baro", KnobAction::CourseBaro),
        ("FD Bug/Baro", KnobAction::DirectorBaro),
        ("Heading/Altitude", KnobAction::HeadingAltitude),
    ];
    let looks = [("Tapes", false), ("Round Gauges", true)];
    let attitudes = [("Full Screen", false), ("Round Gauge", true)];
    let [meter, reset] = g_meter(setup);
    vec![
        pfd_choice(
            setup,
            "PFD Presentation",
            setup.round_gauges,
            &looks,
            |s, v| {
                s.round_gauges = v;
            },
        ),
        pfd_choice(
            setup,
            "Attitude Presentation",
            setup.round_attitude,
            &attitudes,
            |s, v| s.round_attitude = v,
        ),
        pfd_choice(setup, "Wind Vector", setup.wind, &winds, |s, v| s.wind = v),
        cdi_scale(view),
        pfd_choice(setup, side, setup.other_knob, &knobs, |s, v| {
            s.other_knob = v
        }),
        switch("Press To Toggle Knob", setup.press_toggles_knob, |s, v| {
            s.press_toggles_knob = v;
        }),
        meter,
        reset,
        switch("Lateral Deviation", setup.lateral_deviation, |s, v| {
            s.lateral_deviation = v;
        }),
        switch("Synthetic Vision", setup.synthetic_vision, |s, v| {
            s.synthetic_vision = v;
        }),
        switch("Flt Path Marker", setup.flight_path_marker, |s, v| {
            s.flight_path_marker = v;
        }),
        switch("Pathways", setup.pathways, |s, v| s.pathways = v),
        switch("Traffic", setup.traffic, |s, v| s.traffic = v),
        switch("Standard Rate Pointers", setup.standard_rate, |s, v| {
            s.standard_rate = v;
        }),
        pfd_choice(
            setup,
            "Roll Scale",
            setup.sky_pointer,
            &[("Ground Pointer", false), ("Sky Pointer", true)],
            |s, v| s.sky_pointer = v,
        ),
    ]
}

/// When the G meter stands in the compass's place, and its marks put back.
fn g_meter(setup: PfdSetup) -> [Row; 2] {
    let meters = [
        ("Off", GMeterView::Off),
        ("Auto Display", GMeterView::Auto),
        ("On (Replace HSI)", GMeterView::On),
    ];
    let shown = pfd_choice(setup, "G Meter", setup.g_meter, &meters, |s, v| {
        s.g_meter = v
    });
    let reset = Act::Send(Command::Select(Select::ResetG));
    [shown, Row::Button("Reset G Meter".to_owned(), reset)]
}

fn cdi_scale(view: &View<'_>) -> Row {
    let scales = [
        ("Auto", CdiScale::Auto),
        ("0.25 NM", CdiScale::Fixed(FlightPhase::Approach)),
        ("1.25 NM", CdiScale::Fixed(FlightPhase::Terminal)),
        ("5.00 NM", CdiScale::Fixed(FlightPhase::Enroute)),
    ];
    let now = view.suite.fms.scale;
    let chosen = scales.iter().position(|(_, scale)| *scale == now);
    let options = scales
        .iter()
        .map(|(name, scale)| {
            let command = Command::Plan(PlanCommand::Scale(*scale));
            ((*name).to_owned(), Act::SendClose(command))
        })
        .collect();
    Row::choice("CDI Scale", chosen.unwrap_or(0), options)
}

pub(super) fn transponder(view: &View<'_>) -> Vec<Row> {
    let transponder = &view.suite.radios.transponder;
    vec![
        Row::typed(
            "Flight ID",
            transponder.flight_id.clone(),
            Entry::Text(TextFor::FlightId),
        ),
        Row::choice(
            "ADS-B Transmit",
            usize::from(!transponder.broadcasts),
            [("Enabled", true), ("Disabled", false)]
                .map(|(name, on)| {
                    let command = Command::Radio(RadioCommand::Broadcast(on));
                    (name.to_owned(), Act::SendClose(command))
                })
                .to_vec(),
        ),
    ]
}

pub(super) fn autopilot(view: &View<'_>) -> Vec<Row> {
    let on = view.suite.afcs.protection.enabled;
    vec![
        Row::switch(
            "Stability & Protection",
            on,
            Act::Send(Command::Afcs(AfcsKey::Protection)),
        ),
        Row::Fact(
            "Servos".to_owned(),
            if view.suite.sensed.servos.available {
                "Ready"
            } else {
                "Not available"
            }
            .to_owned(),
        ),
    ]
}

pub(super) fn director(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.pfd;
    vec![pfd_choice(
        setup,
        "Command Bars",
        setup.dual_cue,
        &[("Single Cue", false), ("Dual Cue", true)],
        |s, v| s.dual_cue = v,
    )]
}

pub(super) fn navigation(view: &View<'_>) -> Vec<Row> {
    let transition = view.suite.fms.transition;
    let command = |transition| Command::Plan(PlanCommand::SetTransition(transition));
    let distance = matches!(transition, Transition::Distance(_));
    let options = vec![
        ("Auto".to_owned(), Act::SendClose(command(Transition::Auto))),
        (
            "Distance".to_owned(),
            Act::SendClose(command(Transition::Distance(0.5))),
        ),
    ];
    let mut rows = vec![Row::choice(
        "Waypoint Transition",
        usize::from(distance),
        options,
    )];
    if let Transition::Distance(nm) = transition {
        let entry = Entry::Number(NumberFor::TransitionDistance);
        rows.push(Row::typed("Distance", format!("{nm:.2} NM"), entry));
    }
    rows
}

pub(super) fn keyboard(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.display;
    vec![choice(
        &setup,
        "Keyboard Format",
        setup.alphabetical_keys,
        &[("ABCDE", true), ("QWERTY", false)],
        |s, v| {
            s.alphabetical_keys = v;
            Setting::Display(*s)
        },
    )]
}
