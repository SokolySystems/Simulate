use super::*;

#[test]
fn the_panel_map_does_not_reuse_slots_or_channel_names() {
    let mut slots = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    for (slot, kind, id) in contacts() {
        assert!(slot < 64 && slots.insert(slot), "{slot}");
        assert!(matches!(kind, "breaker" | "switch"));
        assert!(ids.insert((kind, id)), "{kind}.{id}");
    }
    assert_eq!(slots.len(), 42);
}

#[test]
fn protection_and_switch_names_are_resolved_independently_of_state_order() {
    let signals = [
        Signal::state(
            "breaker.flap.state",
            &["open", "failed_closed", "tripped", "closed"],
        ),
        Signal::state("switch.battery", &["on", "off"]),
        Signal::state(
            "switch.ignition",
            &["left", "right", "both", "start", "off"],
        ),
        Signal::state("switch.land", &["off", "on"]),
    ];
    let panel = Panel::bind("c172s", &signals);
    let mut art = AirframeArticulation::default();
    basic(SystemControls::running_defaults(), &mut art);
    for (n, out) in [true, false, true, false].into_iter().enumerate() {
        panel.apply(
            &signals,
            &[Some(n as f64), Some(1.), Some(1.), Some(0.)],
            &mut art,
        );
        assert_eq!(art.electrical.contact(0), Some(out));
        assert_eq!(art.electrical.contact(34), Some(false));
        assert_eq!(art.electrical.contact(39), Some(false));
        assert!(!art.cockpit.ignition.master_on);
        assert_eq!(art.cockpit.ignition.magnetos, MagnetoSwitch::Right);
    }
    panel.apply(&signals, &[Some(1.25)], &mut art);
    assert_eq!(art.electrical.contact(0), None);
    assert_eq!(art.electrical.contact(39), None);
    assert!(Panel::bind("other", &signals).contacts.is_empty());
}

#[test]
fn a_dead_filament_or_missing_sample_cannot_borrow_another_branch() {
    let signals = [
        Signal::quantity("light.beacon", "1"),
        Signal::quantity("light.landing", "1"),
        Signal::quantity("light.taxi", "1"),
        Signal::quantity("light.nav_tail", "1"),
        Signal::quantity("light.nav_r", "V"),
        Signal::quantity("light.strobe_r", "1"),
    ];
    let panel = Panel::bind("c172s", &signals);
    let mut art = AirframeArticulation::default();
    let raw = [0., f64::NAN, 0.6, 1.25, 24., 0.9].map(Some);
    art.lights.landing_light_norm = 1.;
    panel.apply(&signals, &raw, &mut art);
    assert_eq!(art.lights.beacon_flash_norm, 0.);
    assert_eq!(art.lights.landing_light_norm, 0.);
    assert_eq!(art.electrical.strobe_norm, [0., 0.9]);
    assert_eq!(art.electrical.navigation_norm, [0., 0., 1.]);
    assert_eq!(art.electrical.taxi_norm, 0.6);
    panel.apply(&signals, &[], &mut art);
    assert_eq!(art.electrical.strobe_norm, [0., 0.]);
    assert_eq!(art.electrical.taxi_norm, 0.);
}
