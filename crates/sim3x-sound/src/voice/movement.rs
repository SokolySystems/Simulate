//! Where the tongue, the lips, the breath and the voice are in every millisecond of a
//! phrase.
//!
//! A vowel rests at its place only in its middle. At the edge of a consonant its resonances
//! are pulled toward the consonant's own places, the more the less the consonant gives way:
//! by this movement, more than by its noise, a listener tells one consonant from another.

use alloc::vec::Vec;

use libm::{cos, exp, exp10};

use super::melody::Melody;
use super::phone::{Band, Formants, Manner, NONE, Phone, Say};
use super::speaker::Speaker;

/// Silence before and after a phrase, milliseconds.
const AROUND_MS: f64 = 15.0;
/// How wide the resonances are with the mouth open, with it closed, and with the vocal
/// folds apart, hertz.
const OPEN_HZ: Formants = [75.0, 95.0, 140.0, 220.0];
const CLOSED_HZ: Formants = [90.0, 240.0, 300.0, 380.0];
const APART_HZ: Formants = [260.0, 150.0, 200.0, 280.0];
/// How much wider they are when the nose rings with them.
const NOSE_WIDENS: Formants = [1.0, 0.5, 0.4, 0.3];
/// Milliseconds the burst of a released sound lasts.
const BURST_MS: f64 = 9.0;
/// The time constants, in milliseconds, with which levels follow: those of a burst, of a
/// hiss and of the voice.
const BURST_TAU: f64 = 1.0;
const HISS_TAU: f64 = 7.0;
const VOICE_TAU: f64 = 4.0;

/// A band of noise at a moment.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Hissing {
    pub(super) hz: f64,
    pub(super) wide_hz: f64,
    pub(super) loud: f64,
}

/// The speaker at a moment.
#[derive(Debug, Clone, Copy)]
pub(super) struct Position {
    pub(super) pitch_hz: f64,
    pub(super) formants: Formants,
    pub(super) widths: Formants,
    pub(super) voice: f64,
    pub(super) breath: f64,
    pub(super) bands: [Hissing; 2],
    /// What the nose takes out, hertz, and how much of that it does.
    pub(super) nose_hz: f64,
    pub(super) nose: f64,
}

/// Milliseconds in which a vowel beside a nasal sound loses the ring of the nose.
const NOSE_TAU: f64 = 35.0;

/// A stretch in which nothing changes but the resonances.
#[derive(Debug, Clone, Copy)]
struct Span {
    from_ms: f64,
    until_ms: f64,
    voice_db: f64,
    breath_db: f64,
    bands: Option<[Band; 2]>,
    widths: Formants,
    nose_hz: Option<f64>,
    hiss_tau: f64,
}

/// A place of the resonances at a time.
#[derive(Debug, Clone, Copy)]
struct Knot {
    at_ms: f64,
    formants: Formants,
}

/// A speech sound with its times.
#[derive(Debug, Clone, Copy)]
struct Timed {
    say: Say,
    from_ms: f64,
    /// When the mouth opens again.
    opens_ms: f64,
    to_ms: f64,
}

/// A phrase as movements.
pub(super) struct Movement {
    spans: Vec<Span>,
    knots: Vec<Knot>,
    melody: Melody,
    tract: Formants,
    whole_ms: f64,
}

impl Movement {
    pub(super) fn of(said: &[Say], speaker: &Speaker) -> Self {
        let mut at_ms = AROUND_MS;
        let timed: Vec<Timed> = said
            .iter()
            .map(|say| {
                let from_ms = at_ms;
                let opens_ms = from_ms + say.ms * speaker.slow;
                let after = match say.phone.manner {
                    Manner::Released { breath_ms } => BURST_MS + breath_ms,
                    _ => 0.0,
                };
                at_ms = opens_ms + after;
                Timed {
                    say: *say,
                    from_ms,
                    opens_ms,
                    to_ms: at_ms,
                }
            })
            .collect();
        Self {
            spans: timed.iter().flat_map(Timed::spans).collect(),
            knots: knots(&timed),
            tract: speaker.tract,
            melody: Melody::over(
                speaker,
                timed
                    .iter()
                    .filter_map(|t| Some(((t.from_ms + t.to_ms) / 2.0, t.say.pitch?))),
            ),
            whole_ms: at_ms + AROUND_MS,
        }
    }

    /// The speaker's position in each millisecond.
    pub(super) fn positions(&self) -> impl Iterator<Item = Position> + '_ {
        let mut now = Position {
            pitch_hz: 0.0,
            formants: [500.0; 4],
            widths: OPEN_HZ,
            voice: 0.0,
            breath: 0.0,
            bands: [Hissing::default(); 2],
            nose_hz: 1_000.0,
            nose: 0.0,
        };
        let mut spans = self.spans.iter().copied().peekable();
        (0..self.whole_ms as u32).map(move |ms| {
            let at_ms = f64::from(ms);
            while spans.next_if(|span| span.until_ms <= at_ms).is_some() {}
            let span = spans.peek().copied().filter(|_| at_ms >= AROUND_MS);
            now.pitch_hz = self.melody.hz(at_ms);
            now.formants = self.formants(at_ms);
            now.follow(span);
            let rings = self.nose_rings(at_ms);
            let widths = zip(now.widths, NOSE_WIDENS, |hz, by| hz * (1.0 + by * rings));
            Position { widths, ..now }
        })
    }

    /// How much of the nose is heard beside the mouth, from zero to one: the way to it opens
    /// before a nasal sound begins, and closes after it has ended.
    fn nose_rings(&self, at_ms: f64) -> f64 {
        let nasal = self.spans.iter().filter(|span| span.nose_hz.is_some());
        nasal
            .map(|span| (span.from_ms - at_ms).max(at_ms - span.until_ms).max(0.0))
            .map(|away_ms| exp(-away_ms / NOSE_TAU))
            .fold(0.0, f64::max)
    }

    fn formants(&self, at_ms: f64) -> Formants {
        let after = self.knots.partition_point(|knot| knot.at_ms <= at_ms);
        let before = after.checked_sub(1).and_then(|index| self.knots.get(index));
        let places = match (before, self.knots.get(after)) {
            (Some(a), Some(b)) => {
                let part = (at_ms - a.at_ms) / (b.at_ms - a.at_ms).max(1.0e-6);
                let part = 0.5 - 0.5 * cos(core::f64::consts::PI * part);
                mix(a.formants, b.formants, [part; 4])
            }
            (Some(only), None) | (None, Some(only)) => only.formants,
            (None, None) => [500.0, 1_500.0, 2_500.0, 3_500.0],
        };
        zip(places, self.tract, |hz, size| hz * size)
    }
}

impl Span {
    /// Whether anything comes from the vocal folds.
    fn sounds(&self) -> bool {
        self.voice_db > NONE || self.breath_db > NONE
    }
}

impl Position {
    /// Comes nearer to what `span` asks for by a millisecond.
    fn follow(&mut self, span: Option<Span>) {
        let hiss_tau = span.map_or(HISS_TAU, |span| span.hiss_tau);
        let level = |db: fn(&Span) -> f64| span.as_ref().map_or(0.0, |span| loud(db(span)));
        approach(&mut self.voice, level(|span| span.voice_db), VOICE_TAU);
        approach(&mut self.breath, level(|span| span.breath_db), VOICE_TAU);
        // The mouth keeps its shape while the last of the sound before it dies away.
        if let Some(span) = span.filter(Span::sounds) {
            for (now, aim) in self.widths.iter_mut().zip(span.widths) {
                approach(now, aim, 5.0);
            }
            let through_nose = if span.nose_hz.is_some() { 1.0 } else { 0.0 };
            approach(&mut self.nose, through_nose, 6.0);
            self.nose_hz = span.nose_hz.unwrap_or(self.nose_hz);
        }
        let [_, second, ..] = self.formants;
        let bands = span.and_then(|span| span.bands);
        for (index, now) in self.bands.iter_mut().enumerate() {
            let band = bands.as_ref().and_then(|bands| bands.get(index));
            // A hiss that dies away stays in its own band.
            if let Some(band) = band.filter(|band| band.db > NONE) {
                now.hz = band.hz + band.follows * (second - band.hz);
                now.wide_hz = band.wide_hz;
            }
            approach(
                &mut now.loud,
                band.map_or(0.0, |band| loud(band.db)),
                hiss_tau,
            );
        }
    }
}

impl Timed {
    /// What it is made of: one stretch, or a closure, a burst and a breath.
    fn spans(&self) -> impl Iterator<Item = Span> + use<> {
        let phone = self.say.phone;
        let is_open = phone.manner == Manner::Open;
        let whole = Span {
            from_ms: self.from_ms,
            until_ms: self.opens_ms,
            voice_db: phone.voice_db,
            breath_db: phone.breath_db,
            bands: Some(phone.bands),
            widths: if is_open { OPEN_HZ } else { CLOSED_HZ },
            nose_hz: phone.nose_hz,
            hiss_tau: HISS_TAU,
        };
        let stretches = if let Manner::Released { breath_ms } = phone.manner {
            let closed = Span {
                breath_db: NONE,
                bands: None,
                hiss_tau: BURST_TAU,
                ..whole
            };
            let burst = Span {
                from_ms: self.opens_ms,
                until_ms: self.opens_ms + BURST_MS,
                voice_db: NONE,
                bands: Some(phone.bands),
                widths: APART_HZ,
                ..closed
            };
            let breath = Span {
                from_ms: self.opens_ms + BURST_MS,
                until_ms: self.opens_ms + BURST_MS + breath_ms,
                breath_db: phone.breath_db,
                bands: None,
                hiss_tau: 5.0,
                ..burst
            };
            [Some(closed), Some(burst), Some(breath)]
        } else if phone.breath_db > phone.voice_db {
            let apart = Span {
                widths: APART_HZ,
                ..whole
            };
            [Some(apart), None, None]
        } else {
            [Some(whole), None, None]
        };
        stretches.into_iter().flatten()
    }
}

/// The places the resonances pass, in the order of their times.
fn knots(timed: &[Timed]) -> Vec<Knot> {
    let mut knots: Vec<Knot> = Vec::new();
    let mut put = |at_ms: f64, formants| {
        // A short sound does not get all the way: its places come later than the last ones.
        let at_ms = knots
            .last()
            .map_or(at_ms, |last| at_ms.max(last.at_ms + 1.0));
        knots.push(Knot { at_ms, formants });
    };
    for (index, now) in timed.iter().enumerate() {
        let before = timed.get(..index).unwrap_or_default();
        let after = timed.get(index + 1..).unwrap_or_default();
        let phone = now.say.phone;
        if phone.manner == Manner::Open {
            open(now, before.last(), after.first(), &mut put);
            continue;
        }
        let left = ringing(before.iter().rev()).map(|phone| phone.towards);
        let right = ringing(after.iter()).map(|phone| phone.formants);
        let left = left.or(right).unwrap_or(phone.formants);
        let right = right.unwrap_or(left);
        let place = |beside| mix(phone.formants, beside, phone.yields);
        // What is voiced through its closure is heard moving there too.
        let inside = if phone.manner == Manner::Ringing {
            (now.opens_ms - now.from_ms) * 0.3
        } else {
            0.0
        };
        put(now.from_ms + inside, place(left));
        put(now.opens_ms - inside, place(right));
    }
    knots
}

/// The first of `sounds` whose resonances ring, if no silence comes before it.
fn ringing<'a>(sounds: impl Iterator<Item = &'a Timed>) -> Option<Phone> {
    let rings = |phone: &Phone| matches!(phone.manner, Manner::Open | Manner::Ringing);
    sounds
        .map(|timed| timed.say.phone)
        .find(|phone| rings(phone) || phone.manner == Manner::Silent)
        .filter(rings)
}

/// The places of a vowel between its neighbours.
fn open(
    now: &Timed,
    before: Option<&Timed>,
    after: Option<&Timed>,
    put: &mut impl FnMut(f64, Formants),
) {
    let long = now.to_ms - now.from_ms;
    let reach = |phone: &Phone| phone.reach_ms;
    let comes = before.map_or(0.0, |t| {
        // The mouth has been moving since it opened.
        (reach(&t.say.phone) - (t.to_ms - t.opens_ms)).max(12.0)
    });
    let goes = after.map_or(0.0, |t| reach(&t.say.phone));
    let room = (0.9 * long / (comes + goes).max(1.0)).min(1.0);
    let (from, to) = (now.from_ms + comes * room, now.to_ms - goes * room);
    let phone = now.say.phone;
    put(from, phone.formants);
    if phone.formants != phone.towards {
        put(from + 0.25 * (to - from), phone.formants);
    }
    put(to, phone.towards);
}

fn approach(now: &mut f64, aim: f64, tau_ms: f64) {
    *now += (aim - *now) * (1.0 - exp(-1.0 / tau_ms));
}

fn loud(db: f64) -> f64 {
    if db <= NONE { 0.0 } else { exp10(db / 20.0) }
}

/// `a` with `part` of the way to `b`, for each resonance.
fn mix(a: Formants, b: Formants, part: Formants) -> Formants {
    zip(zip(a, b, |a, b| b - a), part, |far, part| far * part)
        .into_iter()
        .zip(a)
        .map(|(moved, a)| a + moved)
        .collect_formants()
}

fn zip(a: Formants, b: Formants, with: impl Fn(f64, f64) -> f64) -> Formants {
    a.into_iter()
        .zip(b)
        .map(|(a, b)| with(a, b))
        .collect_formants()
}

trait CollectFormants: Iterator<Item = f64> + Sized {
    /// The four values it gives.
    fn collect_formants(mut self) -> Formants {
        core::array::from_fn(|_| self.next().unwrap_or_default())
    }
}

impl<I: Iterator<Item = f64>> CollectFormants for I {}
