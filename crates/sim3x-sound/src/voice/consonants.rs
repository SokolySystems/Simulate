//! The consonants: the place each pulls the resonances of its neighbours to, by how much it
//! gives way to them, and the noise it makes. The numbers are this voice's own, moved until
//! the phrases were understood.

use super::phone::{Formants, Manner, Phone, band};

const fn narrow(formants: Formants, yields: Formants) -> Phone {
    Phone::consonant(Manner::Narrow, formants, yields)
}

const fn ringing(formants: Formants, yields: Formants) -> Phone {
    Phone::consonant(Manner::Ringing, formants, yields)
}

const fn released(breath_ms: f64, formants: Formants, yields: Formants) -> Phone {
    Phone::consonant(Manner::Released { breath_ms }, formants, yields)
}

pub(crate) const M: Phone = narrow([230.0, 850.0, 2_080.0, 3_400.0], [0.0, 0.3, 0.3, 0.3])
    .voiced(-5.0)
    .reaching(35.0)
    .through_nose(1_000.0);
pub(crate) const N: Phone = narrow([230.0, 1_780.0, 2_700.0, 3_600.0], [0.0, 0.25, 0.25, 0.3])
    .voiced(-5.0)
    .reaching(40.0)
    .through_nose(1_600.0);
/// As in "sink".
pub(crate) const NG: Phone = narrow([230.0, 2_500.0, 2_400.0, 3_400.0], [0.0, 0.75, 0.3, 0.5])
    .voiced(-2.5)
    .reaching(58.0)
    .through_nose(2_930.0);
/// At the beginning of a syllable.
pub(crate) const L: Phone = ringing([360.0, 1_150.0, 2_750.0, 3_600.0], [0.0, 0.15, 0.1, 0.2])
    .voiced(-4.0)
    .reaching(40.0);
/// At the end of one.
pub(crate) const LL: Phone = ringing([450.0, 820.0, 2_700.0, 3_500.0], [0.05, 0.1, 0.1, 0.2])
    .voiced(-2.0)
    .reaching(60.0);
pub(crate) const R: Phone = ringing([340.0, 1_180.0, 1_600.0, 3_200.0], [0.0, 0.0, 0.0, 0.2])
    .voiced(-2.0)
    .reaching(60.0);
/// The breath before a vowel, whose mouth it already has.
pub(crate) const HH: Phone = narrow([500.0, 1_500.0, 2_500.0, 3_500.0], [1.0, 1.0, 1.0, 1.0])
    .breathed(-4.0)
    .reaching(10.0);
/// The same between two vowels, where the voice hardly stops.
pub(crate) const HV: Phone = narrow([500.0, 1_500.0, 2_500.0, 3_500.0], [1.0, 1.0, 1.0, 1.0])
    .voiced(-20.0)
    .breathed(-4.0)
    .reaching(10.0);
pub(crate) const F: Phone = narrow([260.0, 1_050.0, 2_150.0, 3_400.0], [0.15, 0.5, 0.5, 0.5])
    .hissed([band(1_800.0, 2_500.0, -26.0), band(7_500.0, 5_000.0, -16.0)])
    .reaching(35.0);
pub(crate) const V: Phone = narrow([260.0, 1_050.0, 2_150.0, 3_400.0], [0.15, 0.5, 0.5, 0.5])
    .hissed([band(1_800.0, 2_500.0, -34.0), band(7_500.0, 5_000.0, -28.0)])
    .voiced(-12.0)
    .reaching(35.0);
pub(crate) const S: Phone = narrow([280.0, 1_700.0, 2_650.0, 3_600.0], [0.15, 0.3, 0.3, 0.3])
    .hissed([band(6_800.0, 2_600.0, -8.5), band(9_000.0, 3_400.0, -10.0)])
    .reaching(40.0);
pub(crate) const Z: Phone = narrow([280.0, 1_700.0, 2_650.0, 3_600.0], [0.15, 0.3, 0.3, 0.3])
    .hissed([band(6_800.0, 2_600.0, -9.0), band(9_000.0, 3_000.0, -12.0)])
    .voiced(-20.5)
    .reaching(40.0);
/// As in "caution".
pub(crate) const SH: Phone = narrow([280.0, 1_900.0, 2_550.0, 3_500.0], [0.15, 0.3, 0.3, 0.3])
    .hissed([band(3_000.0, 900.0, -6.0), band(5_300.0, 2_200.0, -9.0)])
    .reaching(52.0);
pub(crate) const ZH: Phone = narrow([280.0, 1_900.0, 2_550.0, 3_500.0], [0.15, 0.3, 0.3, 0.3])
    .hissed([band(3_000.0, 900.0, -6.0), band(5_000.0, 2_200.0, -9.0)])
    .voiced(-12.0)
    .reaching(45.0);
/// The sound in the middle of "engaging" is this and [`ZH`]: a closed mouth that lets go
/// into a hiss.
pub(crate) const DZH: Phone = released(
    0.0,
    [230.0, 1_780.0, 2_700.0, 3_600.0],
    [0.15, 0.3, 0.3, 0.3],
)
.hissed([band(3_000.0, 900.0, -6.0), band(5_000.0, 2_200.0, -9.0)])
.voiced(-16.0)
.breathed(-22.0)
.reaching(40.0);
pub(crate) const P: Phone = released(
    50.0,
    [230.0, 850.0, 2_150.0, 3_400.0],
    [0.15, 0.55, 0.45, 0.5],
)
.hissed([band(1_000.0, 1_600.0, -16.0), band(3_500.0, 4_000.0, -28.0)])
.breathed(-14.0)
.reaching(34.0);
pub(crate) const T: Phone = released(
    55.0,
    [230.0, 1_780.0, 2_700.0, 3_600.0],
    [0.15, 0.3, 0.3, 0.3],
)
.hissed([band(4_600.0, 1_850.0, -8.0), band(7_500.0, 3_500.0, -7.0)])
.breathed(-14.0)
.reaching(40.0);
/// Before an R, which draws the tongue back.
pub(crate) const TR: Phone = released(
    55.0,
    [230.0, 1_700.0, 2_400.0, 3_300.0],
    [0.1, 0.1, 0.1, 0.1],
)
.hissed([band(2_900.0, 1_500.0, -5.0), band(5_500.0, 3_000.0, -8.0)])
.breathed(-12.0)
.reaching(24.0);
/// The same at the beginning of a stressed word, with more breath.
pub(crate) const TRH: Phone = released(
    77.0,
    [230.0, 1_700.0, 2_400.0, 3_300.0],
    [0.1, 0.1, 0.1, 0.1],
)
.hissed([band(2_900.0, 1_500.0, -5.0), band(5_500.0, 3_000.0, -8.0)])
.breathed(-12.0)
.reaching(24.0);
pub(crate) const K: Phone = released(
    55.0,
    [230.0, 2_500.0, 2_400.0, 3_400.0],
    [0.15, 0.65, 0.3, 0.5],
)
.hissed([
    band(2_600.0, 550.0, -8.0).following(0.85),
    band(4_200.0, 2_500.0, -20.5),
])
.breathed(-14.0)
.reaching(45.0);
/// The stops after an S and before an unstressed vowel, without breath.
pub(crate) const TT: Phone = released(
    12.0,
    [230.0, 1_780.0, 2_700.0, 3_600.0],
    [0.15, 0.3, 0.3, 0.3],
)
.hissed([band(4_600.0, 2_200.0, -6.5), band(7_500.0, 3_500.0, -11.0)])
.breathed(-22.0)
.reaching(42.0);
pub(crate) const KK: Phone = released(
    28.0,
    [230.0, 2_500.0, 2_400.0, 3_400.0],
    [0.15, 0.8, 0.2, 0.5],
)
.hissed([
    band(2_550.0, 700.0, -8.0).following(0.85),
    band(4_200.0, 2_500.0, -18.0),
])
.breathed(-18.0)
.reaching(45.0);
/// At the end of a word, where it is hardly let go.
pub(crate) const TQ: Phone = released(
    12.0,
    [230.0, 1_780.0, 2_700.0, 3_600.0],
    [0.15, 0.3, 0.3, 0.3],
)
.hissed([band(4_600.0, 2_200.0, -27.5), band(7_500.0, 3_500.0, -26.0)])
.breathed(-32.0)
.reaching(40.0);
pub(crate) const B: Phone = released(8.0, [220.0, 850.0, 2_150.0, 3_400.0], [0.15, 0.5, 0.5, 0.5])
    .hissed([band(1_150.0, 1_100.0, -16.0), band(3_500.0, 4_000.0, -28.0)])
    .voiced(-15.0)
    .breathed(-24.5)
    .reaching(35.0);
pub(crate) const D: Phone = released(
    12.0,
    [230.0, 1_780.0, 2_700.0, 3_600.0],
    [0.15, 0.3, 0.3, 0.3],
)
.hissed([band(4_600.0, 2_200.0, -8.0), band(7_500.0, 3_500.0, -11.0)])
.voiced(-16.0)
.breathed(-22.0)
.reaching(40.0);
/// At the end of a word, where it is hardly let go.
pub(crate) const DQ: Phone = released(
    12.0,
    [230.0, 1_780.0, 2_700.0, 3_600.0],
    [0.15, 0.3, 0.25, 0.3],
)
.hissed([band(4_600.0, 2_200.0, -22.0), band(7_500.0, 3_500.0, -26.0)])
.voiced(-16.0)
.breathed(-29.5)
.reaching(40.0);
pub(crate) const G: Phone = released(
    22.0,
    [230.0, 2_500.0, 2_400.0, 3_400.0],
    [0.15, 0.75, 0.3, 0.5],
)
.hissed([
    band(2_600.0, 700.0, -8.0).following(0.85),
    band(4_200.0, 2_500.0, -18.0),
])
.voiced(-16.0)
.breathed(-18.0)
.reaching(45.0);
/// The quick T of "vertical".
pub(crate) const DX: Phone = narrow([210.0, 1_780.0, 2_700.0, 3_600.0], [0.15, 0.3, 0.3, 0.3])
    .voiced(-10.0)
    .reaching(25.0);
