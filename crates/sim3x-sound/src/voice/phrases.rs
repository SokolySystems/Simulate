//! The phrases, word by word.

use sim3x_avionics::suite::alerts::Sound;

use super::Phrase;
use super::consonants::{
    B, D, DQ, DX, DZH, F, G, HH, HV, K, KK, L, LL, M, N, NG, P, R, S, SH, T, TQ, TR, TRH, TT, V, Z,
    ZH,
};
use super::phone::{Say, pause, say, sing};
use super::vowels::{AA, AE, AH, AO, AX, AY, EH, ER, EY, IH, IX, IY, OW, UH};

const COMMA: &[Say] = &[pause(170.0)];
const BREAK: &[Say] = &[pause(60.0)];

const CAUTION: &[Say] = &[
    say(K, 25.0),
    sing(AO, 170.0, 5.8),
    say(SH, 134.0),
    sing(AX, 60.0, 0.0),
    say(N, 95.0),
];
const TERRAIN: &[Say] = &[
    say(T, 60.0),
    sing(EH, 82.0, 3.0),
    say(R, 75.0),
    sing(EY, 210.0, 6.0),
    say(N, 100.0),
];
const OBSTACLE: &[Say] = &[
    sing(AA, 151.0, 6.0),
    say(B, 55.0),
    say(S, 95.0),
    say(TT, 45.0),
    sing(AX, 51.0, 1.3),
    say(KK, 67.0),
    say(LL, 150.0),
];
const AHEAD: &[Say] = &[
    sing(AH, 93.0, 0.0),
    say(HV, 90.0),
    sing(EH, 190.0, 7.0),
    say(D, 85.0),
];
const PULL: &[Say] = &[say(P, 40.0), sing(UH, 104.0, 6.8), say(LL, 110.0)];
const UP: &[Say] = &[sing(AH, 170.0, 4.0), say(P, 77.0)];
const SINK: &[Say] = &[
    say(S, 120.0),
    sing(IH, 100.0, 5.5),
    say(NG, 55.0),
    say(KK, 70.0),
    pause(60.0),
];
const RATE: &[Say] = &[say(R, 80.0), sing(EY, 145.0, 3.0), say(TT, 50.0)];
const TRAFFIC: &[Say] = &[
    say(TR, 30.0),
    say(R, 40.0),
    sing(AE, 150.0, 6.0),
    say(F, 112.0),
    sing(IH, 94.0, 0.0),
    say(KK, 70.0),
];
const NOT: &[Say] = &[say(N, 75.0), sing(AA, 150.0, 3.0), say(TT, 60.0)];
const AVAILABLE: &[Say] = &[
    sing(AX, 60.0, 1.0),
    say(V, 65.0),
    sing(EY, 170.0, 5.0),
    say(L, 60.0),
    sing(AX, 55.0, 1.0),
    say(B, 55.0),
    say(LL, 150.0),
];
const MINIMUMS: &[Say] = &[
    say(M, 73.0),
    sing(IH, 65.0, 6.0),
    say(N, 75.0),
    sing(IX, 60.0, 2.1),
    say(M, 59.0),
    sing(AX, 92.0, -3.0),
    say(M, 85.0),
    say(Z, 130.0),
];
const FIVE: &[Say] = &[say(F, 110.0), sing(AY, 210.0, 5.0), say(V, 70.0)];
const HUNDRED: &[Say] = &[
    say(HH, 65.0),
    sing(AH, 110.0, 4.0),
    say(N, 65.0),
    say(D, 30.0),
    say(R, 50.0),
    sing(AX, 75.0, 0.0),
    say(DQ, 60.0),
];
const VERTICAL: &[Say] = &[
    say(V, 80.0),
    sing(ER, 154.0, 3.4),
    say(TT, 40.0),
    sing(IX, 74.0, 2.0),
    say(KK, 48.0),
    sing(AX, 30.0, 0.0),
    say(LL, 127.0),
];
const TRACK: &[Say] = &[
    say(TRH, 59.0),
    say(R, 55.0),
    sing(AE, 169.0, 3.0),
    say(K, 115.0),
];
const ENGAGING: &[Say] = &[
    sing(IH, 90.0, 2.0),
    say(N, 60.0),
    say(G, 65.0),
    sing(EY, 181.0, 6.0),
    say(DZH, 35.0),
    say(ZH, 65.0),
    sing(IH, 95.0, 1.0),
    say(NG, 110.0),
];
const AUTOPILOT: &[Say] = &[
    sing(AO, 125.0, 5.0),
    say(DX, 28.0),
    sing(OW, 110.0, 1.0),
    say(P, 63.0),
    sing(AY, 170.0, 3.0),
    say(L, 55.0),
    sing(AX, 70.0, 0.0),
    say(TQ, 60.0),
];
const AIRSPEED: &[Say] = &[
    sing(EH, 130.0, 6.0),
    say(R, 56.0),
    say(S, 110.0),
    say(P, 70.0),
    sing(IY, 173.0, 3.0),
    say(D, 67.0),
];

/// The words of a sound; none of one that is a tone.
pub(crate) const fn phrase(sound: Sound) -> Phrase {
    match sound {
        Sound::Minimums => &[MINIMUMS, COMMA, MINIMUMS],
        Sound::EngagingAutopilot => &[ENGAGING, BREAK, AUTOPILOT],
        Sound::FiveHundred => &[FIVE, HUNDRED],
        Sound::VerticalTrack => &[VERTICAL, BREAK, TRACK],
        Sound::Traffic => &[TRAFFIC],
        Sound::TrafficLost => &[TRAFFIC, BREAK, NOT, AVAILABLE],
        Sound::CautionTerrain => &[CAUTION, COMMA, TERRAIN],
        Sound::CautionTerrainAhead => &[CAUTION, COMMA, TERRAIN, BREAK, AHEAD],
        Sound::TerrainPullUp => &[TERRAIN, BREAK, AHEAD, COMMA, PULL, UP],
        Sound::TerrainTwicePullUp => &[TERRAIN, COMMA, TERRAIN, COMMA, PULL, UP, COMMA, PULL, UP],
        Sound::CautionObstacle => &[CAUTION, COMMA, OBSTACLE],
        Sound::CautionObstacleAhead => &[CAUTION, COMMA, OBSTACLE, BREAK, AHEAD],
        Sound::ObstaclePullUp => &[OBSTACLE, BREAK, AHEAD, COMMA, PULL, UP],
        Sound::ObstacleTwicePullUp => {
            &[OBSTACLE, COMMA, OBSTACLE, COMMA, PULL, UP, COMMA, PULL, UP]
        }
        Sound::CautionSinkRate => &[CAUTION, COMMA, SINK, RATE],
        Sound::SinkRatePullUp => &[SINK, RATE, COMMA, PULL, UP],
        Sound::PullUp => &[PULL, UP],
        Sound::Airspeed => &[AIRSPEED],
        Sound::Altitude | Sound::Disconnect | Sound::Chime | Sound::Warning | Sound::YawDamper => {
            &[]
        }
    }
}
