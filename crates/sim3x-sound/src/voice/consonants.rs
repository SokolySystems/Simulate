//! The consonants: the place each pulls the resonances of its neighbours to, and the noise
//! it makes. The numbers are this voice's own, moved until the phrases were understood.

use super::phone::{Manner, NONE, Phone, band};

const fn narrow(formants: [f64; 4], yields: [f64; 4]) -> Phone {
    Phone::consonant(Manner::Narrow, formants, yields)
}

const fn released(breath_ms: f64, formants: [f64; 4], yields: [f64; 4]) -> Phone {
    Phone::consonant(Manner::Released { breath_ms }, formants, yields)
}

/// The places where the mouth is closed.
const LIPS: [f64; 4] = [230.0, 850.0, 2_150.0, 3_400.0];
const LIPS_YIELD: [f64; 4] = [0.15, 0.5, 0.5, 0.5];
const TEETH: [f64; 4] = [230.0, 1_780.0, 2_700.0, 3_600.0];
const TEETH_YIELD: [f64; 4] = [0.15, 0.3, 0.3, 0.3];
const BACK: [f64; 4] = [230.0, 2_500.0, 2_400.0, 3_400.0];
const BACK_YIELD: [f64; 4] = [0.15, 0.75, 0.3, 0.5];

pub(crate) const M: Phone = narrow(LIPS, [0.0, 0.3, 0.3, 0.3])
    .voiced(-5.0)
    .reaching(35.0)
    .through_nose(1_000.0);
pub(crate) const N: Phone = narrow(TEETH, [0.0, 0.25, 0.25, 0.3])
    .voiced(-5.0)
    .reaching(40.0)
    .through_nose(1_600.0);
/// As in "sink".
pub(crate) const NG: Phone = narrow(BACK, [0.0, 0.75, 0.3, 0.5])
    .voiced(-5.0)
    .reaching(50.0)
    .through_nose(2_800.0);
/// At the beginning of a syllable.
pub(crate) const L: Phone = Phone::consonant(
    Manner::Ringing,
    [360.0, 1_150.0, 2_750.0, 3_600.0],
    [0.0, 0.15, 0.1, 0.2],
)
.voiced(-4.0)
.reaching(40.0);
/// At the end of one.
pub(crate) const LL: Phone = Phone::consonant(
    Manner::Ringing,
    [450.0, 820.0, 2_700.0, 3_500.0],
    [0.05, 0.1, 0.1, 0.2],
)
.voiced(-2.0)
.reaching(60.0);
pub(crate) const R: Phone = Phone::consonant(
    Manner::Ringing,
    [340.0, 1_180.0, 1_600.0, 3_200.0],
    [0.0, 0.1, 0.05, 0.2],
)
.voiced(-2.0)
.reaching(60.0);
/// The breath before a vowel, whose mouth it already has.
pub(crate) const HH: Phone = narrow([500.0, 1_500.0, 2_500.0, 3_500.0], [1.0; 4])
    .breathed(-4.0)
    .reaching(10.0);
/// The same between two vowels, where the voice goes on under it.
pub(crate) const HV: Phone = HH.voiced(-12.0);
pub(crate) const F: Phone = narrow([260.0, 1_050.0, 2_150.0, 3_400.0], LIPS_YIELD)
    .hissed([band(1_800.0, 2_500.0, -26.0), band(7_500.0, 5_000.0, -16.0)])
    .reaching(35.0);
pub(crate) const V: Phone = narrow([260.0, 1_050.0, 2_150.0, 3_400.0], LIPS_YIELD)
    .hissed([band(1_800.0, 2_500.0, -34.0), band(7_500.0, 5_000.0, -28.0)])
    .voiced(-12.0)
    .reaching(35.0);
pub(crate) const S: Phone = narrow([280.0, 1_700.0, 2_650.0, 3_600.0], TEETH_YIELD)
    .hissed([band(6_800.0, 2_600.0, -7.0), band(9_000.0, 3_000.0, -10.0)])
    .reaching(40.0);
pub(crate) const Z: Phone = narrow([280.0, 1_700.0, 2_650.0, 3_600.0], TEETH_YIELD)
    .hissed([band(6_800.0, 2_600.0, -9.0), band(9_000.0, 3_000.0, -12.0)])
    .voiced(-14.0)
    .reaching(40.0);
/// As in "caution".
pub(crate) const SH: Phone = narrow([280.0, 1_900.0, 2_550.0, 3_500.0], TEETH_YIELD)
    .hissed([band(3_000.0, 900.0, -6.0), band(5_000.0, 2_200.0, -9.0)])
    .reaching(45.0);
pub(crate) const P: Phone = released(50.0, LIPS, LIPS_YIELD)
    .hissed([band(1_000.0, 1_400.0, -16.0), band(3_500.0, 4_000.0, -28.0)])
    .breathed(-14.0)
    .reaching(35.0);
pub(crate) const T: Phone = released(55.0, TEETH, TEETH_YIELD)
    .hissed([band(4_600.0, 2_200.0, -8.0), band(7_500.0, 3_500.0, -11.0)])
    .breathed(-14.0)
    .reaching(40.0);
/// Before an R, which draws the tongue back.
pub(crate) const TR: Phone = released(55.0, [230.0, 1_700.0, 2_400.0, 3_300.0], [0.1; 4])
    .hissed([band(3_300.0, 1_500.0, -5.0), band(5_500.0, 3_000.0, -8.0)])
    .breathed(-12.0)
    .reaching(40.0);
pub(crate) const K: Phone = released(55.0, BACK, BACK_YIELD)
    .hissed([
        band(2_600.0, 700.0, -8.0).following(0.85),
        band(4_200.0, 2_500.0, -18.0),
    ])
    .breathed(-14.0)
    .reaching(45.0);
/// The stops after an S and before an unstressed vowel, without breath.
pub(crate) const PP: Phone = Phone {
    manner: Manner::Released { breath_ms: 8.0 },
    breath_db: -24.0,
    ..P
};
pub(crate) const TT: Phone = Phone {
    manner: Manner::Released { breath_ms: 12.0 },
    breath_db: -22.0,
    ..T
};
pub(crate) const KK: Phone = Phone {
    manner: Manner::Released { breath_ms: 22.0 },
    breath_db: -18.0,
    ..K
};
/// At the end of a word, where it is hardly let go.
pub(crate) const TQ: Phone = Phone {
    bands: [band(4_600.0, 2_200.0, -22.0), band(7_500.0, 3_500.0, -26.0)],
    breath_db: -32.0,
    ..TT
};
pub(crate) const B: Phone = Phone {
    voice_db: -16.0,
    ..PP
};
pub(crate) const D: Phone = Phone {
    voice_db: -16.0,
    ..TT
};
/// At the end of a word, where it is hardly let go.
pub(crate) const DQ: Phone = Phone {
    voice_db: -16.0,
    ..TQ
};
pub(crate) const G: Phone = Phone {
    voice_db: -16.0,
    ..KK
};
/// The quick T of "vertical".
pub(crate) const DX: Phone = narrow(TEETH, TEETH_YIELD).voiced(-10.0).reaching(25.0);
/// The sound in the middle of "engaging" is this and [`ZH`]: a closed mouth that lets go
/// into a hiss.
pub(crate) const DZH: Phone = Phone {
    manner: Manner::Released { breath_ms: 0.0 },
    bands: SH.bands,
    ..D
};
pub(crate) const ZH: Phone = Phone {
    voice_db: -12.0,
    breath_db: NONE,
    ..SH
};
