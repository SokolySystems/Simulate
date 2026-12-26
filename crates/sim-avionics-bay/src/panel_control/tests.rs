use super::*;

#[test]
fn a_key_is_out_or_in_and_a_knob_is_counted() {
    let key = PanelControl::key("left", "menu", "MENU");
    assert_eq!(key.signal(), Signal::state("left.menu", &["out", "in"]));
    assert_eq!(key.signal().kind.value_of("in"), Some(1.0));
    let knob = PanelControl::knob("left", "heading", "HDG");
    assert_eq!(knob.signal(), Signal::steps_turned("left.heading"));
}

#[test]
fn two_units_have_a_control_of_one_name() {
    let [one, other] = ["left", "right"].map(|unit| PanelControl::key(unit, "menu", "MENU"));
    assert_ne!(one.id(), other.id());
    assert_ne!(one.signal(), other.signal());
}
