//! Pure-Rust OMS Verification Cross Reference Matrix (VCRM) (§8) conformance checker.

use serde::{Deserialize, Serialize};
use sim_spacetime::{ContentHash, DomainHasher, SimInstant};

use crate::{
    ApertureAllocationRequest, ApertureArbiter, ArchitectureElementKind, ComplianceTier,
    MissionPackageWorksheet, OmsUri, ServiceState, ServiceStateMachine, SharedApertureCatalog,
    StatusPeriodSec, SubsystemState, SubsystemStateMachine, TransitionTrigger,
    is_valid_detailed_position_rate_mhz, is_valid_position_rate_mhz,
};

/// Compliance check severity inside an OMS VCRM audit report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VcrmSeverity {
    /// Normative OMS requirement (`STD-*`); failure fails the VCRM audit.
    Mandatory,
    /// Recommended best practice or advisory check.
    Advisory,
}

/// Result of verifying a single OMS Section 8 VCRM line item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VcrmCheckItem {
    /// Normative requirement identifier (e.g., `"STD-009208"`).
    pub requirement_id: String,
    /// Spec section reference.
    pub section: String,
    /// Concise summary of the requirement checked.
    pub description: String,
    /// Whether this check passed.
    pub passed: bool,
    /// Check severity.
    pub severity: VcrmSeverity,
    /// Diagnostic detail or failure explanation.
    pub detail: String,
}

/// Input bundle passed into [`run_vcrm_audit`].
#[derive(Debug, Clone)]
pub struct VcrmAuditInput {
    /// Mission Package Worksheet describing platform, subsystems, services, and isolators.
    pub package: MissionPackageWorksheet,
    /// Transport/product URIs declared by the package (`STD-005001/006938/006942`).
    pub uris: Vec<String>,
    /// Pairs of `(rate_milli_hz, is_detailed)` configured for `PositionReport*` (§6.5.6).
    pub position_rates_milli_hz: Vec<(u32, bool)>,
    /// Shared aperture catalog for SAIF arbitration validation.
    pub aperture_catalog: SharedApertureCatalog,
    /// Representative shared aperture allocation schedule to verify conflict-freeness.
    pub aperture_requests: Vec<ApertureAllocationRequest>,
}

/// Full OMS VCRM audit output with canonical digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VcrmReport {
    /// Audited package identifier.
    pub package_id: String,
    /// Declared OMS specification version.
    pub oms_version: String,
    /// Lowest-tier compliance rollup computed across non-isolator elements.
    pub effective_tier: Option<ComplianceTier>,
    /// `true` iff every `Mandatory` check passed.
    pub passed: bool,
    /// Individual VCRM line-item results.
    pub checks: Vec<VcrmCheckItem>,
    /// Canonical SHA-256 digest of all check verdicts.
    pub report_digest: ContentHash,
}

/// Runs deterministic OMS v2.5 VCRM conformance checks across state machines, MPW rollup,
/// status periodicity, URI grammar, position rates, and SAIF shared-aperture arbitration.
#[must_use]
pub fn run_vcrm_audit(input: &VcrmAuditInput) -> VcrmReport {
    let effective_tier = input.package.effective_tier();
    let checks = vec![
        check_service_state_machine(),
        check_subsystem_state_machine(),
        check_status_periods(&input.package),
        check_uris(&input.uris),
        check_tier_rollup(&input.package, effective_tier),
        check_position_rates(&input.position_rates_milli_hz),
        check_saif_arbitration(&input.aperture_catalog, &input.aperture_requests),
    ];
    let passed = checks
        .iter()
        .all(|c| c.passed || c.severity == VcrmSeverity::Advisory);
    let report_digest = digest_checks(&input.package.package_id, effective_tier, passed, &checks);

    VcrmReport {
        package_id: input.package.package_id.clone(),
        oms_version: input.package.oms_version.clone(),
        effective_tier,
        passed,
        checks,
        report_digest,
    }
}

fn check_service_state_machine() -> VcrmCheckItem {
    let mut svc = ServiceStateMachine::new(SimInstant::START, StatusPeriodSec::default());
    let ok = svc
        .transition(
            SimInstant::from_nanos(1_000),
            ServiceState::Normal,
            TransitionTrigger::Automatic,
        )
        .is_ok()
        && svc
            .transition(
                SimInstant::from_nanos(2_000),
                ServiceState::Paused,
                TransitionTrigger::Commanded,
            )
            .is_ok()
        && svc
            .transition(
                SimInstant::from_nanos(3_000),
                ServiceState::Normal,
                TransitionTrigger::Commanded,
            )
            .is_ok()
        && svc
            .transition(
                SimInstant::from_nanos(4_000),
                ServiceState::Inoperable,
                TransitionTrigger::Fault,
            )
            .is_ok()
        && svc
            .transition(
                SimInstant::from_nanos(5_000),
                ServiceState::Normal,
                TransitionTrigger::Commanded,
            )
            .is_err();

    VcrmCheckItem {
        requirement_id: String::from("STD-000872/000873"),
        section: String::from("6.1.2"),
        description: String::from(
            "Service state machine Figure 6.1-3 lifecycle and Inoperable sink",
        ),
        passed: ok,
        severity: VcrmSeverity::Mandatory,
        detail: if ok {
            String::from("Service Init -> Normal -> Paused -> Normal -> Inoperable verified")
        } else {
            String::from("Service lifecycle check failed")
        },
    }
}

fn check_subsystem_state_machine() -> VcrmCheckItem {
    let mut sub = SubsystemStateMachine::new(
        SubsystemState::Off,
        SimInstant::START,
        StatusPeriodSec::default(),
    );
    let ok = sub
        .transition(
            SimInstant::from_nanos(1_000),
            SubsystemState::PreInitialization,
            TransitionTrigger::Commanded,
        )
        .is_ok()
        && sub
            .transition(
                SimInstant::from_nanos(2_000),
                SubsystemState::Initialization,
                TransitionTrigger::Automatic,
            )
            .is_ok()
        && sub
            .transition(
                SimInstant::from_nanos(3_000),
                SubsystemState::Standby,
                TransitionTrigger::Automatic,
            )
            .is_ok()
        && sub
            .transition(
                SimInstant::from_nanos(4_000),
                SubsystemState::Operate,
                TransitionTrigger::Commanded,
            )
            .is_ok()
        && sub
            .transition(
                SimInstant::from_nanos(5_000),
                SubsystemState::Shutdown,
                TransitionTrigger::Commanded,
            )
            .is_ok()
        && sub
            .transition(
                SimInstant::from_nanos(6_000),
                SubsystemState::Standby,
                TransitionTrigger::Commanded,
            )
            .is_err();

    VcrmCheckItem {
        requirement_id: String::from("STD-000414/000415"),
        section: String::from("6.2.2"),
        description: String::from(
            "Subsystem state machine Figure 6.2-3 lifecycle and Shutdown sink",
        ),
        passed: ok,
        severity: VcrmSeverity::Mandatory,
        detail: if ok {
            String::from(
                "Subsystem Off -> PreInit -> Init -> Standby -> Operate -> Shutdown verified",
            )
        } else {
            String::from("Subsystem lifecycle check failed")
        },
    }
}

fn check_status_periods(pkg: &MissionPackageWorksheet) -> VcrmCheckItem {
    let invalid = pkg.invalid_status_periods();
    let passed = invalid.is_empty();
    VcrmCheckItem {
        requirement_id: String::from("STD-000321/008670"),
        section: String::from("6.1/6.2"),
        description: String::from("Status reporting periodicity within integer 1..=600 s"),
        passed,
        severity: VcrmSeverity::Mandatory,
        detail: if passed {
            String::from("All declared status periods within 1..=600 s")
        } else {
            format!("Invalid status periods on elements: {}", invalid.join(", "))
        },
    }
}

fn check_uris(uris: &[String]) -> VcrmCheckItem {
    let mut bad = Vec::new();
    for raw in uris {
        if let Err(err) = OmsUri::parse(raw) {
            bad.push(format!("{raw}: {err}"));
        }
    }
    let passed = bad.is_empty();
    VcrmCheckItem {
        requirement_id: String::from("STD-005001/006938/006942"),
        section: String::from("6.3"),
        description: String::from(
            "OMS Table 6.3-7 URI compliance (including HTTP/HTTPS query/fragment prohibition)",
        ),
        passed,
        severity: VcrmSeverity::Mandatory,
        detail: if passed {
            format!("Validated {} URI(s)", uris.len())
        } else {
            bad.join("; ")
        },
    }
}

fn check_tier_rollup(
    pkg: &MissionPackageWorksheet,
    effective_tier: Option<ComplianceTier>,
) -> VcrmCheckItem {
    let has_non_isolator = pkg
        .elements
        .iter()
        .any(|e| e.kind != ArchitectureElementKind::Isolator);
    let passed = has_non_isolator && effective_tier.is_some();
    VcrmCheckItem {
        requirement_id: String::from("STD-009208/009210/009212"),
        section: String::from("7.5"),
        description: String::from(
            "Mission Package lowest-tier rollup across non-isolator elements",
        ),
        passed,
        severity: VcrmSeverity::Mandatory,
        detail: match effective_tier {
            Some(tier) => format!("Effective Mission Package tier resolved to {tier:?}"),
            None => String::from("Missing tier on one or more non-isolator package elements"),
        },
    }
}

fn check_position_rates(rates: &[(u32, bool)]) -> VcrmCheckItem {
    let mut bad = Vec::new();
    for &(mhz, detailed) in rates {
        let valid = if detailed {
            is_valid_detailed_position_rate_mhz(mhz)
        } else {
            is_valid_position_rate_mhz(mhz)
        };
        if !valid {
            bad.push(format!("{mhz}mHz(detailed={detailed})"));
        }
    }
    let passed = bad.is_empty();
    VcrmCheckItem {
        requirement_id: String::from("OMS-6.5.6-RATES"),
        section: String::from("6.5.6"),
        description: String::from(
            "PositionReport and PositionReportDetailed discrete rate compliance",
        ),
        passed,
        severity: VcrmSeverity::Mandatory,
        detail: if passed {
            format!("Validated {} position rate(s)", rates.len())
        } else {
            format!("Unsupported position rate(s): {}", bad.join(", "))
        },
    }
}

fn check_saif_arbitration(
    catalog: &SharedApertureCatalog,
    requests: &[ApertureAllocationRequest],
) -> VcrmCheckItem {
    let arbiter = ApertureArbiter::new(catalog.clone());
    match arbiter.arbitrate(requests) {
        Ok(grants) => VcrmCheckItem {
            requirement_id: String::from("OMS-SAIF-ARBITRATION"),
            section: String::from("6.3/SAIF"),
            description: String::from(
                "Shared aperture allocation and Jam Look-Thru blanking arbitration",
            ),
            passed: true,
            severity: VcrmSeverity::Mandatory,
            detail: format!(
                "Arbitrated {} aperture grant(s) without collision",
                grants.len()
            ),
        },
        Err(err) => VcrmCheckItem {
            requirement_id: String::from("OMS-SAIF-ARBITRATION"),
            section: String::from("6.3/SAIF"),
            description: String::from(
                "Shared aperture allocation and Jam Look-Thru blanking arbitration",
            ),
            passed: false,
            severity: VcrmSeverity::Mandatory,
            detail: err.to_string(),
        },
    }
}

fn digest_checks(
    package_id: &str,
    effective_tier: Option<ComplianceTier>,
    passed: bool,
    checks: &[VcrmCheckItem],
) -> ContentHash {
    let mut hasher = DomainHasher::new(b"sim-oms/vcrm-report/v1");
    hasher.write_bytes(package_id.as_bytes());
    hasher.write_u8(effective_tier.map_or(0, |t| t as u8));
    hasher.write_u8(u8::from(passed));
    hasher.write_u64(checks.len() as u64);
    for item in checks {
        hasher.write_bytes(item.requirement_id.as_bytes());
        hasher.write_u8(u8::from(item.passed));
        hasher.write_bytes(item.detail.as_bytes());
    }
    hasher.finish()
}
