//! How loud the panel is.

use super::volume;

#[test]
fn a_percentage_or_off_sets_the_volume() {
    let set = ["", "off", "35", "35%", "250", "loud"].map(volume);
    assert_eq!(set, [1.0, 0.0, 0.35, 0.35, 1.0, 1.0]);
}
