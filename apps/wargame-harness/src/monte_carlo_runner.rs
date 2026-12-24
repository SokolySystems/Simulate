use serde::Serialize;
use sim_airspace::{AirspaceEnv, DeferDeparture, seconds};
use sim_effects::{EffectsEngine, PlatformDamageRecord};
use sim_emso::EmsoWorld;
use sim_geo::Geodetic;
use sim_logistics::LogisticsState;
use sim_oms::{ComplianceTier, DeterministicCalBus};
use sim_spacetime::{ContentHash, DomainHasher, SimInstant, TickSpan};

use crate::monte_carlo_setup::{
    CampaignSnapshots, ORDNANCE_AAM, TURN_DT_S, build_baseline_snapshots, build_effects,
    look_thru_requests, make_shot, publish_status_heartbeat,
};
use crate::{HarnessError, vcrm_runner};

#[derive(Debug, Clone, Serialize)]
pub struct MonteCarloBranchSummary {
    pub branch_id: usize,
    pub blue_survived: bool,
    pub red_survived: bool,
    pub detection_lead_time_s: Option<f64>,
    pub jam_affected_turns: u32,
    pub gnss_outage_turns: u32,
    pub blue_ordnance_expended: u64,
    pub red_ordnance_expended: u64,
    pub blue_fuel_margin_fraction: f64,
    pub red_fuel_margin_fraction: f64,
    pub oms_degraded_count: u64,
    pub oms_shutdown_count: u64,
    pub oms_inoperable_count: u64,
    pub branch_digest: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonteCarloSummary {
    pub seed: u64,
    pub branch_count: usize,
    pub turn_count: u32,
    pub deterministic: bool,
    pub run1_digest: String,
    pub run2_digest: String,
    pub blue_survival_rate: f64,
    pub red_survival_rate: f64,
    pub mean_detection_lead_time_s: Option<f64>,
    pub total_jam_affected_turns: u64,
    pub total_gnss_outage_turns: u64,
    pub total_blanking_pulses: u64,
    pub total_transmit_inhibits: u64,
    pub blue_ordnance_expended: u64,
    pub red_ordnance_expended: u64,
    pub mean_blue_fuel_margin_fraction: f64,
    pub mean_red_fuel_margin_fraction: f64,
    pub oms_degraded_count: u64,
    pub oms_shutdown_count: u64,
    pub oms_inoperable_count: u64,
    pub vcrm_passed: bool,
    pub vcrm_effective_tier: Option<ComplianceTier>,
    pub vcrm_report_digest: String,
    pub branches: Vec<MonteCarloBranchSummary>,
}

pub fn run_monte_carlo(
    branches: usize,
    turns: u32,
    seed: u64,
) -> Result<MonteCarloSummary, HarnessError> {
    let (digest1, summary1) = execute_campaign(branches, turns, seed)?;
    let (digest2, _) = execute_campaign(branches, turns, seed)?;
    if digest1 != digest2 {
        return Err(HarnessError::MonteCarloFailed(format!(
            "Monte Carlo hashes diverged: {digest1} != {digest2}"
        )));
    }
    let mut out = summary1;
    out.deterministic = true;
    out.run1_digest = digest1.to_hex();
    out.run2_digest = digest2.to_hex();
    Ok(out)
}

fn execute_campaign(
    branches: usize,
    turns: u32,
    seed: u64,
) -> Result<(ContentHash, MonteCarloSummary), HarnessError> {
    let vcrm = vcrm_runner::run_default_vcrm_check();
    let snaps = build_baseline_snapshots(seed)?;

    let mut hasher = DomainHasher::new(b"wargame-harness/monte-carlo/v1");
    hasher.write_u64(seed);
    hasher.write_u64(branches as u64);
    hasher.write_u32(turns);
    hasher.write_hash(vcrm.report_digest);

    let mut branch_results = Vec::with_capacity(branches);
    let mut totals = CampaignTotals::default();
    for branch_id in 0..branches {
        let (summary, branch_hash, blanks, inhibits) =
            run_single_branch(branch_id, turns, seed, &snaps)?;
        hasher.write_hash(branch_hash);
        totals.record(&summary, blanks, inhibits);
        branch_results.push(summary);
    }
    Ok((
        hasher.finish(),
        totals.into_summary(seed, branches, turns, &vcrm, branch_results),
    ))
}

#[derive(Default)]
struct CampaignTotals {
    blue_survivors: u64,
    red_survivors: u64,
    lead_sum_s: f64,
    lead_samples: u64,
    jam_turns: u64,
    gnss_outage_turns: u64,
    blanking_pulses: u64,
    transmit_inhibits: u64,
    blue_ordnance: u64,
    red_ordnance: u64,
    blue_fuel_sum: f64,
    red_fuel_sum: f64,
    oms_degraded: u64,
    oms_shutdown: u64,
    oms_inoperable: u64,
}

impl CampaignTotals {
    fn record(&mut self, b: &MonteCarloBranchSummary, blanks: u64, inhibits: u64) {
        if b.blue_survived {
            self.blue_survivors = self.blue_survivors.wrapping_add(1);
        }
        if b.red_survived {
            self.red_survivors = self.red_survivors.wrapping_add(1);
        }
        if let Some(lead) = b.detection_lead_time_s {
            self.lead_sum_s += lead;
            self.lead_samples = self.lead_samples.wrapping_add(1);
        }
        self.jam_turns = self.jam_turns.wrapping_add(u64::from(b.jam_affected_turns));
        self.gnss_outage_turns = self
            .gnss_outage_turns
            .wrapping_add(u64::from(b.gnss_outage_turns));
        self.blanking_pulses = self.blanking_pulses.wrapping_add(blanks);
        self.transmit_inhibits = self.transmit_inhibits.wrapping_add(inhibits);
        self.blue_ordnance = self.blue_ordnance.wrapping_add(b.blue_ordnance_expended);
        self.red_ordnance = self.red_ordnance.wrapping_add(b.red_ordnance_expended);
        self.blue_fuel_sum += b.blue_fuel_margin_fraction;
        self.red_fuel_sum += b.red_fuel_margin_fraction;
        self.oms_degraded = self.oms_degraded.wrapping_add(b.oms_degraded_count);
        self.oms_shutdown = self.oms_shutdown.wrapping_add(b.oms_shutdown_count);
        self.oms_inoperable = self.oms_inoperable.wrapping_add(b.oms_inoperable_count);
    }

    fn into_summary(
        self,
        seed: u64,
        branches: usize,
        turns: u32,
        vcrm: &sim_oms::VcrmReport,
        branch_results: Vec<MonteCarloBranchSummary>,
    ) -> MonteCarloSummary {
        let denom = branches.max(1) as f64;
        let mean_lead =
            (self.lead_samples > 0).then_some(self.lead_sum_s / (self.lead_samples as f64));
        MonteCarloSummary {
            seed,
            branch_count: branches,
            turn_count: turns,
            deterministic: false,
            run1_digest: String::new(),
            run2_digest: String::new(),
            blue_survival_rate: (self.blue_survivors as f64) / denom,
            red_survival_rate: (self.red_survivors as f64) / denom,
            mean_detection_lead_time_s: mean_lead,
            total_jam_affected_turns: self.jam_turns,
            total_gnss_outage_turns: self.gnss_outage_turns,
            total_blanking_pulses: self.blanking_pulses,
            total_transmit_inhibits: self.transmit_inhibits,
            blue_ordnance_expended: self.blue_ordnance,
            red_ordnance_expended: self.red_ordnance,
            mean_blue_fuel_margin_fraction: self.blue_fuel_sum / denom,
            mean_red_fuel_margin_fraction: self.red_fuel_sum / denom,
            oms_degraded_count: self.oms_degraded,
            oms_shutdown_count: self.oms_shutdown,
            oms_inoperable_count: self.oms_inoperable,
            vcrm_passed: vcrm.passed,
            vcrm_effective_tier: vcrm.effective_tier,
            vcrm_report_digest: vcrm.report_digest.to_hex(),
            branches: branch_results,
        }
    }
}

struct BranchRuntime {
    air: AirspaceEnv,
    cal: DeterministicCalBus,
    emso: EmsoWorld,
    log: LogisticsState,
    effects: EffectsEngine,
    counters: BranchCounters,
}

#[derive(Default)]
struct BranchCounters {
    first_detect_s: Option<f64>,
    jam_affected_turns: u32,
    gnss_outage_turns: u32,
    blue_ordnance: u64,
    red_ordnance: u64,
    blanking_pulses: u64,
    transmit_inhibits: u64,
}

fn run_single_branch(
    branch_id: usize,
    turns: u32,
    seed: u64,
    snaps: &CampaignSnapshots,
) -> Result<(MonteCarloBranchSummary, ContentHash, u64, u64), HarnessError> {
    let mut rt = BranchRuntime {
        air: AirspaceEnv::fork(&snaps.air)?,
        cal: DeterministicCalBus::fork(&snaps.cal),
        emso: EmsoWorld::fork(&snaps.emso),
        log: LogisticsState::fork(&snaps.logistics),
        effects: build_effects(seed, branch_id as u64)?,
        counters: BranchCounters::default(),
    };
    let hold_s = ((branch_id % 4) as u64).saturating_mul(10);
    if hold_s > 0 {
        let cmd = DeferDeparture::new(
            &format!("mc-hold-{branch_id}"),
            rt.air.now(),
            "A",
            seconds(hold_s),
        );
        let _ = rt.air.step(&[cmd])?;
    } else {
        let _ = rt.air.step(&[])?;
    }
    for turn in 0..turns {
        step_branch_turn(&mut rt, branch_id, turn)?;
    }
    finalize_branch(branch_id, turns, &rt)
}

fn step_branch_turn(
    rt: &mut BranchRuntime,
    branch_id: usize,
    turn: u32,
) -> Result<(), HarnessError> {
    let at = SimInstant::START.advanced(TickSpan::from_ticks_u128(
        TickSpan::SECOND
            .ticks_u128()
            .saturating_mul(u128::from(turn) * (TURN_DT_S as u128)),
    ));
    let shift = f64::from(turn) * 0.02;
    let blue_pos = Geodetic::from_degrees(38.00 + shift, -75.00, 8_000.0);
    let red_pos = Geodetic::from_degrees((38.40 - shift).max(38.02), -75.00, 7_500.0);
    rt.emso.set_emitter_position("blue-radar", blue_pos)?;
    rt.emso.set_emitter_position("blue-jammer", blue_pos)?;
    rt.emso.set_receiver_position("blue-1", blue_pos)?;
    rt.emso.set_emitter_position("red-radar", red_pos)?;
    rt.emso.set_receiver_position("red-1", red_pos)?;

    let emso_rep = rt
        .emso
        .step(at, &look_thru_requests(at), Some(&mut rt.cal))?;
    record_emso_metrics(&mut rt.counters, &emso_rep, turn);
    let _b_log = rt.log.step_entity("blue-1", at, TURN_DT_S, 450.0, 20.0)?;
    let _r_log = rt.log.step_entity("red-1", at, TURN_DT_S, 420.0, 20.0)?;
    resolve_turn_engagements(rt, branch_id, turn, blue_pos, red_pos, at)?;
    publish_status_heartbeat(&mut rt.cal, at);
    Ok(())
}

fn record_emso_metrics(c: &mut BranchCounters, rep: &sim_emso::EmsoStepReport, turn: u32) {
    c.blanking_pulses = c.blanking_pulses.wrapping_add(rep.blanking_pulses_issued);
    c.transmit_inhibits = c
        .transmit_inhibits
        .wrapping_add(rep.transmit_inhibits_issued);
    if rep
        .radar_observations
        .iter()
        .any(|o| o.js_ratio_db.is_some())
    {
        c.jam_affected_turns = c.jam_affected_turns.wrapping_add(1);
    }
    if rep.gnss_impairments.iter().any(|g| g.outage_recommended) {
        c.gnss_outage_turns = c.gnss_outage_turns.wrapping_add(1);
    }
    if c.first_detect_s.is_none() && rep.radar_observations.iter().any(|o| o.detected) {
        c.first_detect_s = Some(f64::from(turn) * TURN_DT_S);
    }
}

fn resolve_turn_engagements(
    rt: &mut BranchRuntime,
    branch_id: usize,
    turn: u32,
    blue_pos: Geodetic,
    red_pos: Geodetic,
    at: SimInstant,
) -> Result<(), HarnessError> {
    let blue_alive = !rt
        .effects
        .platform("blue-1")
        .is_some_and(PlatformDamageRecord::is_killed);
    let red_alive = !rt
        .effects
        .platform("red-1")
        .is_some_and(PlatformDamageRecord::is_killed);
    let jam_deg = if rt.counters.jam_affected_turns > 0 {
        0.3
    } else {
        0.05
    };
    if blue_alive && red_alive && turn >= 1 {
        if rt
            .log
            .consume_ordnance("blue-1", ORDNANCE_AAM, 1)?
            .is_empty()
        {
            rt.counters.blue_ordnance = rt.counters.blue_ordnance.wrapping_add(1);
            let req = make_shot(
                branch_id, turn, "blue-1", "red-1", blue_pos, red_pos, at, jam_deg,
            );
            let _bda = rt.effects.evaluate_engagement(&req)?;
        }
        let red_still = !rt
            .effects
            .platform("red-1")
            .is_some_and(PlatformDamageRecord::is_killed);
        if red_still
            && rt
                .log
                .consume_ordnance("red-1", ORDNANCE_AAM, 1)?
                .is_empty()
        {
            rt.counters.red_ordnance = rt.counters.red_ordnance.wrapping_add(1);
            let req = make_shot(
                branch_id, turn, "red-1", "blue-1", red_pos, blue_pos, at, jam_deg,
            );
            let _bda = rt.effects.evaluate_engagement(&req)?;
        }
    }
    Ok(())
}

fn finalize_branch(
    branch_id: usize,
    turns: u32,
    rt: &BranchRuntime,
) -> Result<(MonteCarloBranchSummary, ContentHash, u64, u64), HarnessError> {
    let (sub_deg, sub_down, svc_deg, svc_inop) = rt.effects.oms_damage_counts();
    let blue_end = rt.log.estimate_endurance("blue-1", 450.0)?;
    let red_end = rt.log.estimate_endurance("red-1", 420.0)?;
    let mut h = DomainHasher::new(b"wargame-harness/mc-branch/v1");
    h.write_u64(branch_id as u64);
    h.write_bytes(rt.air.event_digest().as_bytes());
    h.write_hash(rt.cal.state_digest());
    h.write_hash(rt.emso.state_digest());
    h.write_hash(rt.effects.state_digest());
    h.write_hash(rt.log.state_digest());
    let branch_hash = h.finish();
    let summary = MonteCarloBranchSummary {
        branch_id,
        blue_survived: !rt
            .effects
            .platform("blue-1")
            .is_some_and(PlatformDamageRecord::is_killed),
        red_survived: !rt
            .effects
            .platform("red-1")
            .is_some_and(PlatformDamageRecord::is_killed),
        detection_lead_time_s: rt
            .counters
            .first_detect_s
            .map(|t| (f64::from(turns) * TURN_DT_S - t).max(0.0)),
        jam_affected_turns: rt.counters.jam_affected_turns,
        gnss_outage_turns: rt.counters.gnss_outage_turns,
        blue_ordnance_expended: rt.counters.blue_ordnance,
        red_ordnance_expended: rt.counters.red_ordnance,
        blue_fuel_margin_fraction: blue_end.fuel_margin_fraction,
        red_fuel_margin_fraction: red_end.fuel_margin_fraction,
        oms_degraded_count: sub_deg.wrapping_add(svc_deg),
        oms_shutdown_count: sub_down,
        oms_inoperable_count: svc_inop,
        branch_digest: branch_hash.to_hex(),
    };
    Ok((
        summary,
        branch_hash,
        rt.counters.blanking_pulses,
        rt.counters.transmit_inhibits,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monte_carlo_campaign_is_bit_identical_for_same_seed() -> Result<(), HarnessError> {
        let a = run_monte_carlo(8, 6, 42)?;
        let b = run_monte_carlo(8, 6, 42)?;
        assert!(a.deterministic);
        assert!(a.vcrm_passed);
        assert_eq!(a.run1_digest, a.run2_digest);
        assert_eq!(a.run1_digest, b.run1_digest);
        assert_eq!(a.branches.len(), 8);

        let c = run_monte_carlo(8, 6, 99)?;
        assert_ne!(a.run1_digest, c.run1_digest);
        Ok(())
    }
}
