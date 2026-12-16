//! OMS Shared Aperture Interface Framework (SAIF) catalog and Jam Look-Thru arbitration.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim_spacetime::{SimInstant, TickSpan, sim_instant_serde};

use crate::{ElementId, OmsError};

/// Contiguous RF passband in hertz (`min_hz <= max_hz`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RfBandHz {
    /// Lower band edge in hertz.
    pub min_hz: u64,
    /// Upper band edge in hertz.
    pub max_hz: u64,
}

impl RfBandHz {
    /// Returns `true` if `self` is well-formed (`min_hz <= max_hz`).
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.min_hz <= self.max_hz
    }

    /// Returns `true` if `other` lies completely inside `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        other.is_valid()
            && self.is_valid()
            && other.min_hz >= self.min_hz
            && other.max_hz <= self.max_hz
    }

    /// Returns `true` if `self` and `other` share non-empty spectral overlap.
    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        self.is_valid()
            && other.is_valid()
            && self.min_hz <= other.max_hz
            && other.min_hz <= self.max_hz
    }
}

/// Physical capability declaration for a shared RF aperture or antenna face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApertureCapability {
    /// Unique shared aperture identifier (e.g., `"AESA_FWD"`).
    pub aperture_id: String,
    /// Supported instantaneous frequency range in hertz.
    pub band: RfBandHz,
    /// Maximum peak transmit ERP/power in dBm.
    pub max_tx_power_dbm: f64,
    /// Receiver front-end noise figure in dB.
    pub rx_noise_figure_db: f64,
    /// Whether hardware supports blanking / Jam Look-Thru coordination.
    pub supports_jam_look_thru: bool,
}

/// Request to reserve time/spectrum access on a shared aperture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApertureAllocationRequest {
    /// Requesting radar, EW, or datalink element.
    pub requester: ElementId,
    /// Target aperture identifier.
    pub aperture_id: String,
    /// Requested RF passband.
    pub band: RfBandHz,
    /// `true` for active transmission; `false` for receive-only / look-thru.
    pub is_transmit: bool,
    /// Arbitration priority (higher number preempts lower priority).
    pub priority: u8,
    /// Scheduled window start instant.
    #[serde(with = "sim_instant_serde")]
    pub start_at: SimInstant,
    /// Window duration in microseconds.
    pub duration_us: u64,
}

impl ApertureAllocationRequest {
    fn end_at(&self) -> SimInstant {
        let span = TickSpan::from_ticks_u128(
            TickSpan::MICROSECOND
                .ticks_u128()
                .saturating_mul(u128::from(self.duration_us)),
        );
        self.start_at.advanced(span)
    }

    fn overlaps_time(&self, other: &Self) -> bool {
        self.start_at < other.end_at() && other.start_at < self.end_at()
    }
}

/// Arbitration decision granting aperture access and required blanking/inhibit signals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApertureGrant {
    /// Granted allocation request.
    pub request: ApertureAllocationRequest,
    /// Whether SAIF [`crate::SpecialSignal::BlankingPulse`] coordination is required.
    pub blanking_required: bool,
    /// Lower-priority elements receiving [`crate::SpecialSignal::TransmitInhibit`] during this window.
    pub transmit_inhibit_targets: Vec<ElementId>,
}

/// Registry of shared apertures available on a platform or test bench.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SharedApertureCatalog {
    apertures: BTreeMap<String, ApertureCapability>,
}

impl SharedApertureCatalog {
    /// Creates an empty aperture catalog.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or updates a shared aperture capability entry.
    pub fn register(&mut self, capability: ApertureCapability) {
        self.apertures
            .insert(capability.aperture_id.clone(), capability);
    }

    /// Looks up capability metadata by `aperture_id`.
    #[must_use]
    pub fn get(&self, aperture_id: &str) -> Option<&ApertureCapability> {
        self.apertures.get(aperture_id)
    }
}

/// Deterministic OMS SAIF arbiter resolving time/band overlaps and Jam Look-Thru signals.
#[derive(Debug, Clone)]
pub struct ApertureArbiter {
    catalog: SharedApertureCatalog,
}

impl ApertureArbiter {
    /// Builds an arbiter backed by `catalog`.
    #[must_use]
    pub const fn new(catalog: SharedApertureCatalog) -> Self {
        Self { catalog }
    }

    /// Arbitrates a batch of [`ApertureAllocationRequest`] items against catalog constraints.
    pub fn arbitrate(
        &self,
        requests: &[ApertureAllocationRequest],
    ) -> Result<Vec<ApertureGrant>, OmsError> {
        let mut grants = Vec::with_capacity(requests.len());
        for req in requests {
            self.validate_request(req)?;
        }
        for (idx, req) in requests.iter().enumerate() {
            let grant = self.resolve_single(idx, req, requests)?;
            grants.push(grant);
        }
        Ok(grants)
    }

    fn validate_request(&self, req: &ApertureAllocationRequest) -> Result<(), OmsError> {
        let Some(cap) = self.catalog.get(&req.aperture_id) else {
            return Err(OmsError::ApertureConflict {
                aperture_id: req.aperture_id.clone(),
                reason: String::from("aperture not registered in SAIF catalog"),
            });
        };
        if req.duration_us == 0 {
            return Err(OmsError::ApertureConflict {
                aperture_id: req.aperture_id.clone(),
                reason: String::from("allocation duration must be > 0 us"),
            });
        }
        if !cap.band.contains(req.band) {
            return Err(OmsError::ApertureConflict {
                aperture_id: req.aperture_id.clone(),
                reason: format!(
                    "requested band [{}, {}] Hz exceeds capability [{}, {}] Hz",
                    req.band.min_hz, req.band.max_hz, cap.band.min_hz, cap.band.max_hz
                ),
            });
        }
        Ok(())
    }

    fn resolve_single(
        &self,
        idx: usize,
        req: &ApertureAllocationRequest,
        all: &[ApertureAllocationRequest],
    ) -> Result<ApertureGrant, OmsError> {
        let Some(cap) = self.catalog.get(&req.aperture_id) else {
            return Err(OmsError::ApertureConflict {
                aperture_id: req.aperture_id.clone(),
                reason: String::from("missing aperture capability"),
            });
        };
        let mut blanking_required = false;
        let mut inhibit_set = BTreeSet::new();
        for (other_idx, other) in all.iter().enumerate() {
            if other_idx == idx
                || other.aperture_id != req.aperture_id
                || !req.overlaps_time(other)
                || !req.band.overlaps(other.band)
            {
                continue;
            }
            if req.is_transmit && other.is_transmit && req.priority == other.priority {
                return Err(OmsError::ApertureConflict {
                    aperture_id: req.aperture_id.clone(),
                    reason: format!(
                        "equal-priority simultaneous transmit collision between `{}` and `{}`",
                        req.requester.0, other.requester.0
                    ),
                });
            }
            if req.is_transmit && !other.is_transmit && !cap.supports_jam_look_thru {
                return Err(OmsError::ApertureConflict {
                    aperture_id: req.aperture_id.clone(),
                    reason: String::from("Tx/Rx overlap requires SAIF Jam Look-Thru support"),
                });
            }
            blanking_required = true;
            if req.priority > other.priority {
                inhibit_set.insert(other.requester.clone());
            }
        }
        Ok(ApertureGrant {
            request: req.clone(),
            blanking_required,
            transmit_inhibit_targets: inhibit_set.into_iter().collect(),
        })
    }
}
