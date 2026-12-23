//! What fingers on the glass mean.

use std::time::Duration;

use crate::{Point, TouchPhase, pt};

/// How far a finger may wander and still be pressing, pixels: a finger on a shaking panel
/// does not hold still.
const WANDER_PX: f32 = 14.0;
/// How long a finger rests before it is holding.
const HOLD: Duration = Duration::from_millis(900);

/// What fingers on the glass mean.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// A finger came down here: what it is on lights up.
    Down(Point),
    /// The finger lifted where it came down.
    Tap(Point),
    /// The finger has rested here long enough to be holding.
    Hold(Point),
    /// The finger moved from `start` and is now at `at`, `by` since the last report.
    Drag {
        /// Where the finger came down.
        start: Point,
        /// Where it is.
        at: Point,
        /// How far it moved since the last report.
        by: Point,
    },
    /// The dragging finger lifted.
    DragEnd {
        /// Where the finger came down.
        start: Point,
    },
    /// Two fingers moved apart by `scale` since the last report, about `about`.
    Pinch {
        /// The point between the fingers.
        about: Point,
        /// The ratio of their distance to the last one.
        scale: f32,
    },
    /// The contact ended with nothing done.
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Finger {
    id: u32,
    start: Point,
    at: Point,
    since: Duration,
    dragging: bool,
    held: bool,
}

/// Follows the fingers on the glass.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TouchTracker {
    fingers: Vec<Finger>,
    pinching: bool,
}

fn distance(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

impl TouchTracker {
    /// What a contact's change at `now` means.
    pub fn touch(
        &mut self,
        id: u32,
        phase: TouchPhase,
        at: Point,
        now: Duration,
    ) -> Option<Gesture> {
        match phase {
            TouchPhase::Down => self.down(id, at, now),
            TouchPhase::Move => self.moved(id, at),
            TouchPhase::Up => self.up(id, at),
            TouchPhase::Cancel => {
                self.fingers.retain(|finger| finger.id != id);
                self.pinching &= !self.fingers.is_empty();
                Some(Gesture::Release)
            }
        }
    }

    fn down(&mut self, id: u32, at: Point, now: Duration) -> Option<Gesture> {
        self.fingers.retain(|finger| finger.id != id);
        self.fingers.push(Finger {
            id,
            start: at,
            at,
            since: now,
            dragging: false,
            held: false,
        });
        match self.fingers.len() {
            1 => Some(Gesture::Down(at)),
            // A second finger turns a press into a pinch: the first one does nothing.
            2 => {
                self.pinching = true;
                Some(Gesture::Release)
            }
            _ => None,
        }
    }

    fn moved(&mut self, id: u32, at: Point) -> Option<Gesture> {
        let before = self.spread();
        let finger = self.fingers.iter_mut().find(|finger| finger.id == id)?;
        let by = pt(at.x - finger.at.x, at.y - finger.at.y);
        if self.pinching {
            finger.at = at;
            let (about, spread) = self.spread()?;
            let (_, last) = before?;
            return (last > 1.0).then(|| Gesture::Pinch {
                about,
                scale: spread / last,
            });
        }
        if finger.held {
            finger.at = at;
            return None;
        }
        if !finger.dragging && distance(finger.start, at) < WANDER_PX {
            return None;
        }
        finger.dragging = true;
        finger.at = at;
        Some(Gesture::Drag {
            start: finger.start,
            at,
            by,
        })
    }

    fn up(&mut self, id: u32, at: Point) -> Option<Gesture> {
        let index = self.fingers.iter().position(|finger| finger.id == id)?;
        let finger = self.fingers.remove(index);
        if self.pinching {
            // The finger left behind by a pinch does nothing when it lifts either.
            self.pinching = !self.fingers.is_empty();
            return None;
        }
        Some(if finger.dragging {
            Gesture::DragEnd {
                start: finger.start,
            }
        } else if finger.held || distance(finger.start, at) >= WANDER_PX {
            Gesture::Release
        } else {
            Gesture::Tap(finger.start)
        })
    }

    /// The hold that began before `now` and has not been reported.
    pub fn poll(&mut self, now: Duration) -> Option<Gesture> {
        if self.pinching {
            return None;
        }
        let finger = self.fingers.first_mut()?;
        if finger.dragging || finger.held || now.saturating_sub(finger.since) < HOLD {
            return None;
        }
        finger.held = true;
        Some(Gesture::Hold(finger.start))
    }

    /// Where the finger pressing now came down.
    #[must_use]
    pub fn pressing(&self) -> Option<Point> {
        let finger = self.fingers.first()?;
        (!self.pinching && !finger.dragging).then_some(finger.start)
    }

    fn spread(&self) -> Option<(Point, f32)> {
        let [a, b, ..] = self.fingers.as_slice() else {
            return None;
        };
        Some((
            pt((a.at.x + b.at.x) / 2.0, (a.at.y + b.at.y) / 2.0),
            distance(a.at, b.at),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn a_finger_that_wanders_a_little_still_taps() {
        let mut touch = TouchTracker::default();
        touch.touch(1, TouchPhase::Down, pt(100.0, 100.0), MS(0));
        assert_eq!(
            touch.touch(1, TouchPhase::Move, pt(106.0, 104.0), MS(40)),
            None
        );
        assert_eq!(
            touch.touch(1, TouchPhase::Up, pt(107.0, 105.0), MS(80)),
            Some(Gesture::Tap(pt(100.0, 100.0)))
        );
    }

    #[test]
    fn a_held_finger_reports_once_and_then_does_not_tap() {
        let mut touch = TouchTracker::default();
        touch.touch(1, TouchPhase::Down, pt(10.0, 10.0), MS(0));
        assert_eq!(touch.poll(MS(500)), None);
        assert_eq!(touch.poll(MS(950)), Some(Gesture::Hold(pt(10.0, 10.0))));
        assert_eq!(touch.poll(MS(1200)), None);
        assert_eq!(
            touch.touch(1, TouchPhase::Up, pt(10.0, 10.0), MS(1300)),
            Some(Gesture::Release)
        );
    }

    #[test]
    fn a_second_finger_makes_a_pinch_and_neither_finger_taps() {
        let mut touch = TouchTracker::default();
        touch.touch(1, TouchPhase::Down, pt(100.0, 100.0), MS(0));
        touch.touch(2, TouchPhase::Down, pt(200.0, 100.0), MS(10));
        let Some(Gesture::Pinch { about, scale }) =
            touch.touch(2, TouchPhase::Move, pt(300.0, 100.0), MS(20))
        else {
            panic!("two fingers moving apart pinch");
        };
        assert_eq!(about, pt(200.0, 100.0));
        assert!((scale - 2.0).abs() < 1e-5);
        assert_eq!(
            touch.touch(2, TouchPhase::Up, pt(300.0, 100.0), MS(30)),
            None
        );
        assert_eq!(
            touch.touch(1, TouchPhase::Up, pt(100.0, 100.0), MS(40)),
            None
        );
    }

    #[test]
    fn a_cancelled_finger_leaves_nothing_behind() {
        let mut touch = TouchTracker::default();
        touch.touch(1, TouchPhase::Down, pt(5.0, 5.0), MS(0));
        touch.touch(1, TouchPhase::Cancel, pt(5.0, 5.0), MS(5));
        assert_eq!(touch.poll(MS(5000)), None);
        assert_eq!(
            touch.touch(2, TouchPhase::Down, pt(6.0, 6.0), MS(6000)),
            Some(Gesture::Down(pt(6.0, 6.0)))
        );
    }
}
