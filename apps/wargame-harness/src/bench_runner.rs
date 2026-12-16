use std::collections::VecDeque;

use serde::Serialize;
use sim_core::{EndpointError, ExternalEndpoint, ExternalNodeBridge, HitlSyncMode};
use sim_oms::{
    AnalyticalLinkEmulator, ApertureAllocationRequest, ApertureArbiter, ApertureCapability,
    ElementId, FpgaKernelKind, FpgaOffloadJob, FpgaOffloadPort, FpgaOffloadResult,
    LinkChannelRequest, LinkChannelResponse, LinkEmulatorPort, RfBandHz, SharedApertureCatalog,
    SoftwareReferenceFpga,
};
use sim_spacetime::{ContentHash, DomainHasher, SimInstant, TickSpan};

use crate::HarnessError;
use crate::cli::SyncChoice;

#[derive(Debug, Serialize)]
pub struct BenchSummary {
    pub sync_mode: String,
    pub steps: u32,
    pub deterministic: bool,
    pub digest: String,
    pub fpga_delivered: u64,
    pub link_delivered: u64,
    pub fpga_stale_epoch_discards: u64,
    pub link_stale_epoch_discards: u64,
    pub saif_blanking_grants: usize,
}

struct FpgaEndpoint {
    inner: SoftwareReferenceFpga,
    queue: VecDeque<(SimInstant, FpgaOffloadResult)>,
    delay: TickSpan,
}

impl FpgaEndpoint {
    fn new(delay: TickSpan) -> Self {
        Self {
            inner: SoftwareReferenceFpga,
            queue: VecDeque::new(),
            delay,
        }
    }
}

impl ExternalEndpoint for FpgaEndpoint {
    type Stimulus = FpgaOffloadJob;
    type Response = FpgaOffloadResult;

    fn exchange_blocking(
        &mut self,
        _at: SimInstant,
        stimulus: &Self::Stimulus,
    ) -> Result<Self::Response, EndpointError> {
        self.inner.execute(stimulus).map_err(|e| EndpointError {
            detail: e.to_string(),
        })
    }

    fn post(&mut self, at: SimInstant, stimulus: &Self::Stimulus) -> Result<(), EndpointError> {
        let res = self.exchange_blocking(at, stimulus)?;
        self.queue.push_back((at.advanced(self.delay), res));
        Ok(())
    }

    fn try_receive(
        &mut self,
    ) -> Result<Option<sim_core::StampedResponse<Self::Response>>, EndpointError> {
        Ok(self
            .queue
            .pop_front()
            .map(|(deliver_at, response)| sim_core::StampedResponse {
                deliver_at,
                response,
            }))
    }
}

struct LinkEndpoint {
    inner: AnalyticalLinkEmulator,
    queue: VecDeque<(SimInstant, LinkChannelResponse)>,
    delay: TickSpan,
}

impl LinkEndpoint {
    fn new(delay: TickSpan) -> Self {
        Self {
            inner: AnalyticalLinkEmulator::default(),
            queue: VecDeque::new(),
            delay,
        }
    }
}

impl ExternalEndpoint for LinkEndpoint {
    type Stimulus = LinkChannelRequest;
    type Response = LinkChannelResponse;

    fn exchange_blocking(
        &mut self,
        _at: SimInstant,
        stimulus: &Self::Stimulus,
    ) -> Result<Self::Response, EndpointError> {
        self.inner
            .evaluate_channel(stimulus)
            .map_err(|e| EndpointError {
                detail: e.to_string(),
            })
    }

    fn post(&mut self, at: SimInstant, stimulus: &Self::Stimulus) -> Result<(), EndpointError> {
        let res = self.exchange_blocking(at, stimulus)?;
        self.queue.push_back((at.advanced(self.delay), res));
        Ok(())
    }

    fn try_receive(
        &mut self,
    ) -> Result<Option<sim_core::StampedResponse<Self::Response>>, EndpointError> {
        Ok(self
            .queue
            .pop_front()
            .map(|(deliver_at, response)| sim_core::StampedResponse {
                deliver_at,
                response,
            }))
    }
}

pub fn run_bench(sync: SyncChoice, steps: u32) -> Result<BenchSummary, HarnessError> {
    let first = execute_single_run(sync, steps)?;
    let second = execute_single_run(sync, steps)?;
    let deterministic = first.digest == second.digest;
    if sync == SyncChoice::Lockstep && !deterministic {
        return Err(HarnessError::BenchFailed(String::from(
            "lockstep runs produced mismatched digests",
        )));
    }
    if sync == SyncChoice::Realtime
        && (first.fpga_stale_epoch_discards == 0 || first.link_stale_epoch_discards == 0)
    {
        return Err(HarnessError::BenchFailed(String::from(
            "realtime epoch check did not discard stale in-flight replies",
        )));
    }
    Ok(BenchSummary {
        sync_mode: match sync {
            SyncChoice::Lockstep => String::from("lockstep"),
            SyncChoice::Realtime => String::from("realtime"),
        },
        steps,
        deterministic,
        digest: first.digest.to_hex(),
        fpga_delivered: first.fpga_delivered,
        link_delivered: first.link_delivered,
        fpga_stale_epoch_discards: first.fpga_stale_epoch_discards,
        link_stale_epoch_discards: first.link_stale_epoch_discards,
        saif_blanking_grants: first.saif_blanking_grants,
    })
}

struct SingleRunOutput {
    digest: ContentHash,
    fpga_delivered: u64,
    link_delivered: u64,
    fpga_stale_epoch_discards: u64,
    link_stale_epoch_discards: u64,
    saif_blanking_grants: usize,
}

fn build_saif_arbiter() -> ApertureArbiter {
    let mut cat = SharedApertureCatalog::new();
    cat.register(ApertureCapability {
        aperture_id: String::from("AESA_FWD"),
        band: RfBandHz {
            min_hz: 8_000_000_000,
            max_hz: 12_000_000_000,
        },
        max_tx_power_dbm: 60.0,
        rx_noise_figure_db: 3.0,
        supports_jam_look_thru: true,
    });
    ApertureArbiter::new(cat)
}

fn execute_single_run(sync: SyncChoice, steps: u32) -> Result<SingleRunOutput, HarnessError> {
    let tick = TickSpan::MILLISECOND;
    let mode = match sync {
        SyncChoice::Lockstep => HitlSyncMode::LockstepBarrier {
            processing_delay: tick,
        },
        SyncChoice::Realtime => HitlSyncMode::RealTimeStamped,
    };
    let mut fpga_bridge = ExternalNodeBridge::new(FpgaEndpoint::new(tick), mode);
    let mut link_bridge = ExternalNodeBridge::new(LinkEndpoint::new(tick), mode);
    let arbiter = build_saif_arbiter();
    let mut hasher = DomainHasher::new(b"wargame-harness/bench-hardware/v1");
    let mut saif_blanking_grants = 0_usize;

    for step_idx in 0..steps {
        let now = SimInstant::START.advanced(TickSpan::from_ticks_u128(
            tick.ticks_u128().saturating_mul(u128::from(step_idx)),
        ));
        if sync == SyncChoice::Realtime && step_idx == steps / 2 {
            // Post an abandoned-timeline stimulus before rewinding/advancing epoch so
            // `ExternalNodeBridge` discards its in-flight reply on the next poll.
            fpga_bridge.stimulate(now, &sample_fpga_job(99_999, now))?;
            link_bridge.stimulate(now, &sample_link_request(step_idx, now))?;
            fpga_bridge.advance_epoch();
            link_bridge.advance_epoch();
        }
        let job = sample_fpga_job(u64::from(step_idx), now);
        let req = sample_link_request(step_idx, now);
        fpga_bridge.stimulate(now, &job)?;
        link_bridge.stimulate(now, &req)?;

        let grants = arbiter.arbitrate(&sample_aperture_requests(now))?;
        saif_blanking_grants = saif_blanking_grants
            .wrapping_add(grants.iter().filter(|g| g.blanking_required).count());

        let poll_at = now.advanced(tick);
        for item in fpga_bridge.poll(poll_at)? {
            hasher.write_hash(item.response.digest);
            hasher.write_f64_canonical(item.response.energy);
        }
        for item in link_bridge.poll(poll_at)? {
            hasher.write_f64_canonical(item.response.sinr_db);
            hasher.write_u8(u8::from(item.response.link_up));
        }
    }

    let f_stats = fpga_bridge.stats();
    let l_stats = link_bridge.stats();
    hasher.write_u64(f_stats.delivered);
    hasher.write_u64(l_stats.delivered);
    hasher.write_u64(f_stats.stale_epoch_discards);
    hasher.write_u64(l_stats.stale_epoch_discards);

    Ok(SingleRunOutput {
        digest: hasher.finish(),
        fpga_delivered: f_stats.delivered,
        link_delivered: l_stats.delivered,
        fpga_stale_epoch_discards: f_stats.stale_epoch_discards,
        link_stale_epoch_discards: l_stats.stale_epoch_discards,
        saif_blanking_grants,
    })
}

fn sample_fpga_job(step_idx: u64, at: SimInstant) -> FpgaOffloadJob {
    FpgaOffloadJob {
        job_id: step_idx,
        kernel: FpgaKernelKind::PulseCompression,
        issued_at: at,
        input_samples: vec![0.25, -0.5, 1.0, (step_idx as f64) * 0.1],
        scale: 1.5,
    }
}

fn sample_link_request(step_idx: u32, at: SimInstant) -> LinkChannelRequest {
    LinkChannelRequest {
        link_id: String::from("cdl-bench"),
        carrier_freq_hz: 15_000_000_000.0,
        range_m: 15_000.0 + f64::from(step_idx) * 500.0,
        tx_power_dbm: 42.0,
        tx_gain_dbi: 18.0,
        rx_gain_dbi: 18.0,
        noise_figure_db: 4.0,
        bandwidth_hz: 10_000_000.0,
        jammer_power_dbm: None,
        at,
    }
}

fn sample_aperture_requests(at: SimInstant) -> Vec<ApertureAllocationRequest> {
    vec![
        ApertureAllocationRequest {
            requester: ElementId(String::from("radar")),
            aperture_id: String::from("AESA_FWD"),
            band: RfBandHz {
                min_hz: 9_500_000_000,
                max_hz: 10_000_000_000,
            },
            is_transmit: true,
            priority: 10,
            start_at: at,
            duration_us: 500,
        },
        ApertureAllocationRequest {
            requester: ElementId(String::from("esm")),
            aperture_id: String::from("AESA_FWD"),
            band: RfBandHz {
                min_hz: 9_400_000_000,
                max_hz: 9_800_000_000,
            },
            is_transmit: false,
            priority: 4,
            start_at: at,
            duration_us: 500,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_lockstep_and_realtime_both_pass() -> Result<(), HarnessError> {
        let lockstep = run_bench(SyncChoice::Lockstep, 8)?;
        assert!(lockstep.deterministic);
        assert_eq!(lockstep.fpga_delivered, 8);

        let realtime = run_bench(SyncChoice::Realtime, 8)?;
        assert!(realtime.fpga_stale_epoch_discards >= 1);
        assert!(realtime.link_stale_epoch_discards >= 1);
        Ok(())
    }
}
