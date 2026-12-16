//! RF/Link emulator port, MORA VITA 49 / VITA 17.3 / RDMA descriptors, and analytical surrogate.

use serde::{Deserialize, Serialize};
use sim_spacetime::{SimInstant, sim_instant_serde};

use crate::{OmsError, OmsUri, ResourceExecutionTier};

const SPEED_OF_LIGHT_M_S: f64 = 299_792_458.0;

/// MORA / VITA 49 digitized IF/IQ stream descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VrtStreamDescriptor {
    /// VITA 49 32-bit stream identifier.
    pub stream_id: u32,
    /// Complex IQ sample rate in Hz.
    pub sample_rate_hz: u64,
    /// Tuned center frequency in Hz.
    pub center_freq_hz: u64,
    /// Analog/digital channel bandwidth in Hz.
    pub bandwidth_hz: u64,
    /// OMS transport endpoint (`udp://` or `rtp://`).
    pub endpoint_uri: OmsUri,
}

/// VITA 17.3 Serial FPDP / SPEAD high-speed optical sensor link descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeadChannelDescriptor {
    /// Physical optical lane count.
    pub lane_count: u8,
    /// Per-lane serial line rate in Gbps.
    pub line_rate_gbps: f64,
    /// Logical virtual channel identifier.
    pub channel_id: u16,
}

/// RDMA zero-copy host/FPGA memory ring descriptor (`rdma://<host>:<offset>:<size>/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RdmaBufferDescriptor {
    /// OMS RDMA URI specifying host, offset, and byte length.
    pub uri: OmsUri,
    /// Number of descriptor ring slots.
    pub ring_depth: u32,
    /// Byte size per slot.
    pub slot_bytes: u64,
}

/// Stimulus sent to an RF or tactical datalink channel emulator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkChannelRequest {
    /// Logical link identifier.
    pub link_id: String,
    /// Carrier frequency in Hz.
    pub carrier_freq_hz: f64,
    /// Slant range between transmitter and receiver in metres.
    pub range_m: f64,
    /// Transmitter output power in dBm.
    pub tx_power_dbm: f64,
    /// Transmit antenna gain in dBi.
    pub tx_gain_dbi: f64,
    /// Receive antenna gain in dBi.
    pub rx_gain_dbi: f64,
    /// Receiver noise figure in dB.
    pub noise_figure_db: f64,
    /// Signal bandwidth in Hz.
    pub bandwidth_hz: f64,
    /// Optional in-band jammer power at receiver input in dBm.
    pub jammer_power_dbm: Option<f64>,
    /// Evaluation timestamp on master simulation clock.
    #[serde(with = "sim_instant_serde")]
    pub at: SimInstant,
}

/// Channel propagation and impairment response from a link emulator or hardware probe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkChannelResponse {
    /// Free-space + environmental path loss in dB.
    pub path_loss_db: f64,
    /// Received desired signal power at receiver input in dBm.
    pub rx_power_dbm: f64,
    /// Signal-to-interference-plus-noise ratio in dB.
    pub sinr_db: f64,
    /// One-way propagation delay in nanoseconds.
    pub propagation_delay_ns: u64,
    /// Estimated packet/frame error rate in `[0.0, 1.0]`.
    pub packet_error_rate: f64,
    /// Whether link closes above demodulation threshold.
    pub link_up: bool,
    /// Execution fidelity tier that generated this response.
    pub tier: ResourceExecutionTier,
}

/// Transport-agnostic RF / network link emulator contract.
pub trait LinkEmulatorPort {
    /// Evaluates propagation delay, SNR/SINR, and packet error rate for `request`.
    fn evaluate_channel(
        &mut self,
        request: &LinkChannelRequest,
    ) -> Result<LinkChannelResponse, OmsError>;
}

/// Deterministic Friis + thermal-noise + optional-jammer analytical link emulator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalyticalLinkEmulator {
    /// Minimum SINR in dB required to keep link closed (default `8.0` dB).
    pub demod_threshold_db: f64,
}

impl Default for AnalyticalLinkEmulator {
    fn default() -> Self {
        Self {
            demod_threshold_db: 8.0,
        }
    }
}

impl LinkEmulatorPort for AnalyticalLinkEmulator {
    fn evaluate_channel(
        &mut self,
        req: &LinkChannelRequest,
    ) -> Result<LinkChannelResponse, OmsError> {
        if !req.carrier_freq_hz.is_finite()
            || !req.range_m.is_finite()
            || !req.bandwidth_hz.is_finite()
            || req.carrier_freq_hz <= 0.0
            || req.range_m <= 0.0
            || req.bandwidth_hz <= 0.0
        {
            return Err(OmsError::HardwareError {
                resource_id: req.link_id.clone(),
                detail: String::from(
                    "carrier_freq_hz, range_m, and bandwidth_hz must be positive finite values",
                ),
            });
        }
        let wavelength_m = SPEED_OF_LIGHT_M_S / req.carrier_freq_hz;
        let fspl_ratio = (4.0 * core::f64::consts::PI * req.range_m) / wavelength_m;
        let path_loss_db = 20.0 * fspl_ratio.log10();
        let rx_power_dbm = req.tx_power_dbm + req.tx_gain_dbi + req.rx_gain_dbi - path_loss_db;

        let thermal_noise_dbm = -174.0 + 10.0 * req.bandwidth_hz.log10() + req.noise_figure_db;
        let total_noise_mw =
            dbm_to_mw(thermal_noise_dbm) + req.jammer_power_dbm.map_or(0.0, dbm_to_mw);
        let noise_plus_jam_dbm = 10.0 * total_noise_mw.log10();
        let sinr_db = rx_power_dbm - noise_plus_jam_dbm;

        let propagation_delay_ns =
            ((req.range_m / SPEED_OF_LIGHT_M_S) * 1_000_000_000.0).round() as u64;
        let margin_db = sinr_db - self.demod_threshold_db;
        let packet_error_rate = (1.0 / (1.0 + (margin_db * 1.2).exp())).clamp(0.0, 1.0);

        Ok(LinkChannelResponse {
            path_loss_db,
            rx_power_dbm,
            sinr_db,
            propagation_delay_ns,
            packet_error_rate,
            link_up: margin_db >= 0.0,
            tier: ResourceExecutionTier::VirtualAnalytical,
        })
    }
}

fn dbm_to_mw(dbm: f64) -> f64 {
    10.0_f64.powf(dbm / 10.0)
}
