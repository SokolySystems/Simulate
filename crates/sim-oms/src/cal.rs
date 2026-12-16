//! Sans-IO deterministic Common Abstraction Layer (CAL) bus with snapshot, fork, and epoch isolation.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim_spacetime::{ContentHash, DomainHasher, SimInstant, sim_instant_serde};

use crate::{ElementId, OmsMessage};

/// Topic name routing OMS messages across the CAL.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CalTopic(pub String);

/// Quality-of-service policy for a CAL message stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CalQos {
    /// Unreliable latest-sample semantics (per OMS `PositionReport` `BEST_EFFORT`, depth 1).
    BestEffortLatest {
        /// Retention queue depth (typically `1`).
        depth: u32,
    },
    /// Reliable ordered delivery retaining every message.
    ReliableOrdered {
        /// Bounded logical depth hint.
        depth: u32,
    },
}

/// Stamped CAL envelope queued for deterministic simulation delivery.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalEnvelope {
    /// Monotonic sequence assigned on publication.
    pub seq: u64,
    /// Timeline epoch active when published.
    pub epoch: u32,
    /// Logical OMS topic name.
    pub topic: CalTopic,
    /// Publishing element identifier.
    pub source: ElementId,
    /// Source publication timestamp on master clock.
    #[serde(with = "sim_instant_serde")]
    pub sent_at: SimInstant,
    /// Scheduled delivery instant on master clock.
    #[serde(with = "sim_instant_serde")]
    pub deliver_at: SimInstant,
    /// Delivery QoS policy.
    pub qos: CalQos,
    /// OMS UCI message payload.
    pub payload: OmsMessage,
}

/// Cumulative health and drop statistics for [`DeterministicCalBus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CalBusStats {
    /// Total envelopes published.
    pub published: u64,
    /// Total envelopes delivered to subscribers.
    pub delivered: u64,
    /// Envelopes superseded by a newer sample under `BestEffortLatest`.
    pub superseded_drops: u64,
    /// Envelopes purged on [`CalTransport::advance_epoch`].
    pub stale_epoch_discards: u64,
}

/// Language-agnostic Common Abstraction Layer transport contract.
pub trait CalTransport {
    /// Publishes an envelope onto the bus, stamping `seq` and current `epoch`.
    fn publish(&mut self, envelope: CalEnvelope);

    /// Drains all envelopes whose `deliver_at <= now` in deterministic order.
    fn drain_due(&mut self, now: SimInstant) -> Vec<CalEnvelope>;

    /// Returns the active timeline epoch.
    fn timeline_epoch(&self) -> u32;

    /// Advances timeline epoch, discarding queued envelopes from the abandoned timeline.
    fn advance_epoch(&mut self);
}

/// Serializable exact snapshot of a [`DeterministicCalBus`] for fork/rewind replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalBusSnapshot {
    queue: Vec<CalEnvelope>,
    next_seq: u64,
    epoch: u32,
    stats: CalBusStats,
}

impl CalBusSnapshot {
    /// Returns the epoch recorded inside this snapshot.
    #[must_use]
    pub const fn epoch(&self) -> u32 {
        self.epoch
    }
}

/// Deterministic in-memory CAL bus suitable for native and `wasm32` targets.
#[derive(Debug, Clone, Default)]
pub struct DeterministicCalBus {
    queue: BTreeMap<(SimInstant, u64), CalEnvelope>,
    next_seq: u64,
    epoch: u32,
    stats: CalBusStats,
}

impl DeterministicCalBus {
    /// Creates an empty deterministic CAL bus at epoch `0`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Captures an exact snapshot for branching or rollback.
    #[must_use]
    pub fn snapshot(&self) -> CalBusSnapshot {
        CalBusSnapshot {
            queue: self.queue.values().cloned().collect(),
            next_seq: self.next_seq,
            epoch: self.epoch,
            stats: self.stats,
        }
    }

    /// Restores bus state from a previously captured [`CalBusSnapshot`].
    pub fn restore(&mut self, snapshot: &CalBusSnapshot) {
        self.queue.clear();
        for env in &snapshot.queue {
            self.queue.insert((env.deliver_at, env.seq), env.clone());
        }
        self.next_seq = snapshot.next_seq;
        self.epoch = snapshot.epoch;
        self.stats = snapshot.stats;
    }

    /// Creates an independent forked bus from `snapshot`.
    #[must_use]
    pub fn fork(snapshot: &CalBusSnapshot) -> Self {
        let mut bus = Self::new();
        bus.restore(snapshot);
        bus
    }

    /// Returns cumulative bus counters.
    #[must_use]
    pub const fn stats(&self) -> CalBusStats {
        self.stats
    }

    /// Returns the number of queued envelopes waiting for delivery.
    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.queue.len()
    }

    /// Computes a deterministic SHA-256 content hash over queued envelopes, counters, and epoch.
    #[must_use]
    pub fn state_digest(&self) -> ContentHash {
        let mut hasher = DomainHasher::new(b"sim-oms/cal-bus/v1");
        hasher.write_u32(self.epoch);
        hasher.write_u64(self.next_seq);
        hasher.write_u64(self.stats.published);
        hasher.write_u64(self.stats.delivered);
        hasher.write_u64(self.stats.superseded_drops);
        hasher.write_u64(self.stats.stale_epoch_discards);
        hasher.write_u64(self.queue.len() as u64);
        for ((at, seq), env) in &self.queue {
            hasher.write_u128(at.ticks_u128());
            hasher.write_u64(*seq);
            hasher.write_bytes(env.topic.0.as_bytes());
            hasher.write_bytes(env.source.0.as_bytes());
            hasher.write_bytes(env.payload.topic_name().as_bytes());
        }
        hasher.finish()
    }
}

impl CalTransport for DeterministicCalBus {
    fn publish(&mut self, mut envelope: CalEnvelope) {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        envelope.seq = seq;
        envelope.epoch = self.epoch;
        let deliver_at = envelope.deliver_at;
        self.queue.insert((deliver_at, seq), envelope);
        self.stats.published = self.stats.published.wrapping_add(1);
    }

    fn drain_due(&mut self, now: SimInstant) -> Vec<CalEnvelope> {
        let mut due = Vec::new();
        while let Some(entry) = self.queue.first_entry() {
            let (deliver_at, _) = *entry.key();
            if deliver_at > now {
                break;
            }
            due.push(entry.remove());
        }
        if due.is_empty() {
            return due;
        }
        let mut seen_latest_topics: BTreeSet<CalTopic> = BTreeSet::new();
        let mut kept_reversed = Vec::with_capacity(due.len());
        for env in due.into_iter().rev() {
            if matches!(env.qos, CalQos::BestEffortLatest { depth: 1 })
                && !seen_latest_topics.insert(env.topic.clone())
            {
                self.stats.superseded_drops = self.stats.superseded_drops.wrapping_add(1);
                continue;
            }
            self.stats.delivered = self.stats.delivered.wrapping_add(1);
            kept_reversed.push(env);
        }
        kept_reversed.reverse();
        kept_reversed
    }

    fn timeline_epoch(&self) -> u32 {
        self.epoch
    }

    fn advance_epoch(&mut self) {
        let stale = self.queue.len() as u64;
        self.queue.clear();
        self.stats.stale_epoch_discards = self.stats.stale_epoch_discards.wrapping_add(stale);
        self.epoch = self.epoch.wrapping_add(1);
    }
}
