use serde::Serialize;
use sim_airspace::{AirspaceEnv, DeferDeparture, Scenario, seconds};
use sim_oms::{
    CalEnvelope, CalQos, CalTopic, CalTransport, DeterministicCalBus, ElementId, OmsMessage, Task,
};
use sim_spacetime::{ContentHash, DomainHasher, SimInstant, TickSpan};

use crate::HarnessError;

#[derive(Debug, Serialize)]
pub struct BranchSummary {
    pub branch_id: usize,
    pub hold_seconds: u64,
    pub event_digest: String,
    pub cal_digest: String,
}

#[derive(Debug, Serialize)]
pub struct RolloutSummary {
    pub seed: u64,
    pub branch_count: usize,
    pub deterministic: bool,
    pub run1_digest: String,
    pub run2_digest: String,
    pub branches: Vec<BranchSummary>,
}

pub fn run_rollout(branches: usize, seed: u64) -> Result<RolloutSummary, HarnessError> {
    let (digest1, summaries1) = execute_rollout_once(branches, seed)?;
    let (digest2, _) = execute_rollout_once(branches, seed)?;
    if digest1 != digest2 {
        return Err(HarnessError::RolloutFailed(format!(
            "rollout hashes diverged: {digest1} != {digest2}"
        )));
    }
    Ok(RolloutSummary {
        seed,
        branch_count: branches,
        deterministic: true,
        run1_digest: digest1.to_hex(),
        run2_digest: digest2.to_hex(),
        branches: summaries1,
    })
}

fn execute_rollout_once(
    branches: usize,
    seed: u64,
) -> Result<(ContentHash, Vec<BranchSummary>), HarnessError> {
    let mut parent = AirspaceEnv::new(Scenario::two_flights()?)?;
    let initial = parent.reset(seed)?;
    let air_snapshot = parent.snapshot()?;

    let mut parent_cal = DeterministicCalBus::new();
    parent_cal.publish(CalEnvelope {
        seq: 0,
        epoch: 0,
        topic: CalTopic(String::from("uci.Task")),
        source: ElementId(String::from("mission-planner")),
        sent_at: SimInstant::START,
        deliver_at: SimInstant::START.advanced(TickSpan::SECOND),
        qos: CalQos::ReliableOrdered { depth: 8 },
        payload: OmsMessage::Task(Task {
            task_id: String::from("baseline-dispatch"),
            assignee: ElementId(String::from("air-ops")),
            task_kind: String::from("SORTIE_RELEASE"),
            priority: 5,
        }),
    });
    let cal_snapshot = parent_cal.snapshot();

    let mut global_hasher = DomainHasher::new(b"wargame-harness/rollout/v1");
    let mut summaries = Vec::with_capacity(branches);

    for idx in 0..branches {
        let mut child_env = AirspaceEnv::fork(&air_snapshot)?;
        let mut child_cal = DeterministicCalBus::fork(&cal_snapshot);
        let hold_s = (idx as u64).saturating_mul(30);
        if hold_s > 0 {
            let cmd = DeferDeparture::new(
                &format!("hold-branch-{idx}"),
                initial.at,
                "A",
                seconds(hold_s),
            );
            let _step = child_env.step(&[cmd])?;
        } else {
            let _step = child_env.step(&[])?;
        }

        let branch_time = child_env.now();
        child_cal.publish(CalEnvelope {
            seq: 0,
            epoch: 0,
            topic: CalTopic(String::from("uci.Task")),
            source: ElementId(format!("branch-{idx}")),
            sent_at: branch_time,
            deliver_at: branch_time,
            qos: CalQos::BestEffortLatest { depth: 1 },
            payload: OmsMessage::Task(Task {
                task_id: format!("branch-task-{idx}"),
                assignee: ElementId(String::from("flight-a")),
                task_kind: String::from("COUNTERFACTUAL_HOLD"),
                priority: (idx % 10) as u8,
            }),
        });
        let drained = child_cal.drain_due(branch_time);
        global_hasher.write_u64(idx as u64);
        global_hasher.write_bytes(child_env.event_digest().as_bytes());
        global_hasher.write_hash(child_cal.state_digest());
        global_hasher.write_u64(drained.len() as u64);

        summaries.push(BranchSummary {
            branch_id: idx,
            hold_seconds: hold_s,
            event_digest: child_env.event_digest(),
            cal_digest: child_cal.state_digest().to_hex(),
        });
    }

    Ok((global_hasher.finish(), summaries))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_branch_rollout_is_bit_exact_repeatable() -> Result<(), HarnessError> {
        let summary = run_rollout(4, 42)?;
        assert!(summary.deterministic);
        assert_eq!(summary.run1_digest, summary.run2_digest);
        assert_eq!(summary.branches.len(), 4);
        Ok(())
    }
}
