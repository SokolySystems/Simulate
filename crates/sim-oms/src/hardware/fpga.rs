//! FPGA offload port contract and deterministic bit-exact software reference kernel.

use serde::{Deserialize, Serialize};
use sim_spacetime::{ContentHash, DomainHasher, SimInstant, sim_instant_serde};

use crate::{OmsError, ResourceExecutionTier};

/// Hardware-accelerated DSP / crypto / beamforming kernel categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FpgaKernelKind {
    /// Radar or EW matched filter correlation.
    MatchedFilter,
    /// Linear FM pulse compression.
    PulseCompression,
    /// Polyphase digital down-converter (DDC) channelizer.
    DdcChannelizer,
    /// Adaptive array beamforming weight application.
    BeamformingWeights,
    /// AES-GCM datalink framing/cryptographic offload.
    AesGcmLinkCrypto,
}

/// Deterministic offload job dispatched to an FPGA accelerator or software reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FpgaOffloadJob {
    /// Caller-assigned job sequence identifier.
    pub job_id: u64,
    /// Requested FPGA kernel.
    pub kernel: FpgaKernelKind,
    /// Dispatch timestamp on the master simulation clock.
    #[serde(with = "sim_instant_serde")]
    pub issued_at: SimInstant,
    /// Real/baseband input sample vector.
    pub input_samples: Vec<f64>,
    /// Linear kernel scale/gain factor.
    pub scale: f64,
}

/// Deterministic summary and digest returned by an [`FpgaOffloadPort`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FpgaOffloadResult {
    /// Echoed job identifier.
    pub job_id: u64,
    /// Executed kernel category.
    pub kernel: FpgaKernelKind,
    /// Peak output sample magnitude.
    pub peak_magnitude: f64,
    /// Total output L2 energy.
    pub energy: f64,
    /// Canonical SHA-256 digest of transformed output samples.
    pub digest: ContentHash,
    /// Measured or modeled pipeline latency in nanoseconds.
    pub latency_ns: u64,
    /// Execution fidelity tier that served the job.
    pub tier: ResourceExecutionTier,
}

/// Transport-agnostic contract for FPGA hardware or bit-exact software surrogates.
pub trait FpgaOffloadPort {
    /// Executes `job` and returns computed summary metrics and output digest.
    fn execute(&mut self, job: &FpgaOffloadJob) -> Result<FpgaOffloadResult, OmsError>;
}

/// Bit-exact deterministic software reference implementing [`FpgaOffloadPort`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SoftwareReferenceFpga;

impl SoftwareReferenceFpga {
    fn kernel_tag(kernel: FpgaKernelKind) -> (u8, f64, u64) {
        match kernel {
            FpgaKernelKind::MatchedFilter => (1, 1.0, 2_500),
            FpgaKernelKind::PulseCompression => (2, 1.25, 4_000),
            FpgaKernelKind::DdcChannelizer => (3, 0.85, 1_800),
            FpgaKernelKind::BeamformingWeights => (4, 1.10, 3_200),
            FpgaKernelKind::AesGcmLinkCrypto => (5, 1.0, 950),
        }
    }
}

impl FpgaOffloadPort for SoftwareReferenceFpga {
    fn execute(&mut self, job: &FpgaOffloadJob) -> Result<FpgaOffloadResult, OmsError> {
        if !job.scale.is_finite() || job.input_samples.iter().any(|x| !x.is_finite()) {
            return Err(OmsError::HardwareError {
                resource_id: format!("fpga/{:?}", job.kernel),
                detail: String::from("non-finite input sample or scale factor"),
            });
        }
        let (tag, coeff, latency_ns) = Self::kernel_tag(job.kernel);
        let mut hasher = DomainHasher::new(b"sim-oms/fpga-ref/v1");
        hasher.write_u8(tag);
        hasher.write_u64(job.job_id);
        hasher.write_f64_canonical(job.scale);

        let mut peak_magnitude = 0.0_f64;
        let mut energy = 0.0_f64;
        for (idx, sample) in job.input_samples.iter().enumerate() {
            let phase_bias = if idx % 2 == 0 { 1.0 } else { coeff };
            let out = sample * job.scale * phase_bias;
            peak_magnitude = peak_magnitude.max(out.abs());
            energy += out * out;
            hasher.write_f64_canonical(out);
        }

        Ok(FpgaOffloadResult {
            job_id: job.job_id,
            kernel: job.kernel,
            peak_magnitude,
            energy,
            digest: hasher.finish(),
            latency_ns,
            tier: ResourceExecutionTier::VirtualAnalytical,
        })
    }
}
