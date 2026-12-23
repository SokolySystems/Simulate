//! The line between the frames and the audio device: orders one way, a pulse the other.
//!
//! The device asks for samples in a callback that must be done in a few milliseconds
//! whatever the rest of the program does. So the orders go through a ring without a lock, and
//! everything the callback uses is made before it and dropped after it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use dasp_sample::{FromSample, Sample};
use rtrb::{Consumer, Producer, RingBuffer};
use sim3x_sound::{Bank, Mixer, Order};

/// Orders the ring holds. A frame gives a few, and the callback takes them many times a
/// second.
const ORDERS: usize = 64;
/// Frames in which the device may ask for nothing before it is taken to be asleep.
const PATIENCE: u32 = 60;
/// Channels that are played on; a device's others are not in front of the listener.
const FRONT: usize = 2;

/// What both ends see.
#[derive(Debug, Default)]
struct Shared {
    /// Changes with every callback.
    pulse: AtomicU32,
    /// The device has failed for good.
    lost: AtomicBool,
    /// Changes when all that was ordered so far is no longer true.
    hushed: AtomicU32,
}

/// The end beside the frames.
pub(crate) struct Line {
    orders: Producer<(u32, Order)>,
    shared: Arc<Shared>,
    pulse: u32,
    /// Frames since the pulse changed.
    still: u32,
    hushed: u32,
}

/// The end in the device's callback.
pub(crate) struct Filler {
    orders: Consumer<(u32, Order)>,
    shared: Arc<Shared>,
    mixer: Mixer,
    channels: usize,
    hushed: u32,
}

/// What the device tells of a failure.
pub(crate) struct Fault(Arc<Shared>);

/// A line to a device with so many `channels`, which plays the sounds in `bank`.
pub(crate) fn line(bank: Bank, channels: usize) -> (Line, Filler, Fault) {
    let (producer, consumer) = RingBuffer::new(ORDERS);
    let shared = Arc::new(Shared::default());
    let line = Line {
        orders: producer,
        shared: Arc::clone(&shared),
        pulse: 0,
        still: 0,
        hushed: 0,
    };
    let filler = Filler {
        orders: consumer,
        shared: Arc::clone(&shared),
        mixer: Mixer::new(bank),
        channels: channels.max(1),
        hushed: 0,
    };
    (line, filler, Fault(shared))
}

/// How the device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Health {
    /// It plays.
    Awake,
    /// It asks for nothing, as in a browser until its page is touched. `knock` says that it
    /// is time to ask it to play again.
    Asleep { knock: bool },
    /// It will play no more.
    Lost,
}

impl Line {
    /// Passes `order` on; false when there is no room for it now.
    pub(crate) fn give(&mut self, order: Order) -> bool {
        self.orders.push((self.hushed, order)).is_ok()
    }

    /// Falls silent, and takes back what was ordered so far. A device that sleeps takes its
    /// orders when it wakes, and by then they would be heard long after their cause.
    pub(crate) fn hush(&mut self) {
        self.hushed = self.hushed.wrapping_add(1);
        self.shared.hushed.store(self.hushed, Ordering::Release);
    }

    /// Looks after the device, once for every frame.
    pub(crate) fn look(&mut self) -> Health {
        if self.shared.lost.load(Ordering::Relaxed) {
            return Health::Lost;
        }
        let pulse = self.shared.pulse.load(Ordering::Relaxed);
        if pulse != self.pulse {
            self.pulse = pulse;
            self.still = 0;
            return Health::Awake;
        }
        self.still = self.still.wrapping_add(1);
        if self.still < PATIENCE {
            return Health::Awake;
        }
        // Counted on by whole patiences, so that it is knocked at once in each.
        let knock = self.still.is_multiple_of(PATIENCE);
        Health::Asleep { knock }
    }
}

impl Filler {
    /// Fills `data`, which holds a sample for each channel in turn.
    pub(crate) fn fill<T: Sample + FromSample<f32>>(&mut self, data: &mut [T]) {
        self.hush(self.shared.hushed.load(Ordering::Acquire));
        while self.mixer.has_room() {
            let Ok((given, order)) = self.orders.pop() else {
                break;
            };
            // The order may be newer than the hush that was read above.
            self.hush(given);
            if given == self.hushed {
                self.mixer.obey(order);
            }
        }
        for frame in data.chunks_mut(self.channels) {
            let sample = T::from_sample(self.mixer.next_sample());
            for (channel, place) in frame.iter_mut().enumerate() {
                *place = if channel < FRONT {
                    sample
                } else {
                    T::EQUILIBRIUM
                };
            }
        }
        self.shared.pulse.fetch_add(1, Ordering::Relaxed);
    }

    /// Falls silent if the hush of the number `hushed` is a new one.
    fn hush(&mut self, hushed: u32) {
        if hushed.wrapping_sub(self.hushed).cast_signed() > 0 {
            self.hushed = hushed;
            self.mixer.hush();
        }
    }
}

impl Fault {
    /// The device will play no more.
    pub(crate) fn tell(&self) {
        self.0.lost.store(true, Ordering::Relaxed);
    }
}
