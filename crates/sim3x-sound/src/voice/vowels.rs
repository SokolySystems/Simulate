//! The vowels, by the resonances of a grown speaker's mouth. They lie near the averages
//! that are published for American English, and were moved until the phrases were understood.

use super::phone::Phone;

/// As in "speed".
pub(crate) const IY: Phone = Phone::gliding(
    [330.0, 2_200.0, 2_850.0, 3_600.0],
    [290.0, 2_330.0, 3_000.0, 3_600.0],
);
/// As in "sink".
pub(crate) const IH: Phone = Phone::vowel([410.0, 1_980.0, 2_600.0, 3_550.0]);
/// As in "ahead".
pub(crate) const EH: Phone = Phone::gliding(
    [570.0, 1_820.0, 2_580.0, 3_550.0],
    [580.0, 1_720.0, 2_540.0, 3_550.0],
);
/// As in "rate".
pub(crate) const EY: Phone = Phone::gliding(
    [490.0, 2_010.0, 2_570.0, 3_550.0],
    [330.0, 2_520.0, 2_850.0, 3_600.0],
)
.reaching(46.0);
/// As in "track".
pub(crate) const AE: Phone = Phone::gliding(
    [660.0, 1_780.0, 2_460.0, 3_500.0],
    [690.0, 1_640.0, 2_440.0, 3_500.0],
);
/// As in "obstacle".
pub(crate) const AA: Phone = Phone::vowel([820.0, 1_190.0, 2_460.0, 3_400.0]);
/// As in "caution".
pub(crate) const AO: Phone = Phone::vowel([640.0, 960.0, 2_520.0, 3_400.0]);
/// As in "up".
pub(crate) const AH: Phone = Phone::vowel([650.0, 1_190.0, 2_480.0, 3_450.0]).reaching(44.0);
/// As in the first sound of "ahead".
pub(crate) const AX: Phone = Phone::vowel([500.0, 1_420.0, 2_480.0, 3_500.0]).voiced(-2.0);
/// As in the last sound but one of "engaging".
pub(crate) const IX: Phone = Phone::vowel([420.0, 1_800.0, 2_560.0, 3_500.0]).voiced(-2.0);
/// As in "pull".
pub(crate) const UH: Phone = Phone::vowel([450.0, 1_000.0, 2_350.0, 3_350.0]);
/// As in "vertical".
pub(crate) const ER: Phone = Phone::vowel([490.0, 1_340.0, 1_680.0, 3_300.0]);
/// As in "auto".
pub(crate) const OW: Phone = Phone::gliding(
    [540.0, 1_050.0, 2_450.0, 3_400.0],
    [380.0, 850.0, 2_350.0, 3_350.0],
);
/// As in "five".
pub(crate) const AY: Phone = Phone::gliding(
    [740.0, 1_170.0, 2_500.0, 3_450.0],
    [410.0, 1_980.0, 2_650.0, 3_550.0],
)
.voiced(-1.5);
