//! Whose panel is heard, and how loud.

use super::Loudness;
use crate::session::Whose;

#[test]
fn only_the_demonstration_is_heard_unless_a_person_says_otherwise() {
    let loudness = |wrote| Loudness::written(wrote).unwrap();
    let both =
        |wrote| [Whose::Demonstration, Whose::Simulator].map(|whose| loudness(wrote).of(whose));
    assert_eq!(both(""), [1.0, 0.0]);
    assert_eq!(both("on"), [1.0, 1.0]);
    assert_eq!(both("off"), [0.0, 0.0]);
    assert_eq!(both("40"), [0.4, 0.4]);
    assert_eq!(both(" 40% "), [0.4, 0.4]);
}

#[test]
fn what_means_nothing_is_not_guessed() {
    for wrote in ["loud", "-10", "150", "NaN", "%"] {
        assert_eq!(Loudness::written(wrote), None, "{wrote}");
    }
}
