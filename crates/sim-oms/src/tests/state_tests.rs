use sim_spacetime::SimInstant;

use crate::{
    ArchitectureElementKind, ComplianceTier, Csas, Csrc, EraseStatus, MissionPackageWorksheet,
    OmsError, PackageElement, ServiceState, ServiceStateMachine, StatusPeriodSec,
    SubsystemEraseMode, SubsystemState, SubsystemStateMachine, TransitionTrigger,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn status_period_bounds_enforce_oms_range() {
    assert_eq!(
        StatusPeriodSec::new(0),
        Err(OmsError::InvalidStatusPeriod { period_sec: 0 })
    );
    assert!(StatusPeriodSec::new(1).is_ok());
    assert!(StatusPeriodSec::new(600).is_ok());
    assert_eq!(
        StatusPeriodSec::new(601),
        Err(OmsError::InvalidStatusPeriod { period_sec: 601 })
    );
}

#[test]
fn service_state_machine_enforces_pause_and_inoperable_sink() -> TestResult {
    let mut svc = ServiceStateMachine::new(SimInstant::START, StatusPeriodSec::new(5)?);
    assert_eq!(svc.state(), ServiceState::Initializing);

    // Commanded Init -> Normal is forbidden (must be Automatic in Fig 6.1-3).
    assert!(
        svc.transition(
            SimInstant::from_nanos(100),
            ServiceState::Normal,
            TransitionTrigger::Commanded,
        )
        .is_err()
    );

    // Pause while initializing, then resume back to Initializing.
    svc.transition(
        SimInstant::from_nanos(200),
        ServiceState::Paused,
        TransitionTrigger::Automatic,
    )?;
    svc.transition(
        SimInstant::from_nanos(300),
        ServiceState::Initializing,
        TransitionTrigger::Commanded,
    )?;

    // Enter Normal, then Pause, then verify resuming directly to Initializing is forbidden.
    svc.transition(
        SimInstant::from_nanos(400),
        ServiceState::Normal,
        TransitionTrigger::Automatic,
    )?;
    svc.transition(
        SimInstant::from_nanos(500),
        ServiceState::Paused,
        TransitionTrigger::Commanded,
    )?;
    assert!(
        svc.transition(
            SimInstant::from_nanos(600),
            ServiceState::Initializing,
            TransitionTrigger::Commanded,
        )
        .is_err()
    );
    svc.transition(
        SimInstant::from_nanos(700),
        ServiceState::Normal,
        TransitionTrigger::Commanded,
    )?;
    svc.transition(
        SimInstant::from_nanos(800),
        ServiceState::Inoperable,
        TransitionTrigger::Fault,
    )?;
    assert!(
        svc.transition(
            SimInstant::from_nanos(900),
            ServiceState::Normal,
            TransitionTrigger::Automatic,
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn subsystem_lifecycle_erase_and_power_cycle() -> TestResult {
    let mut sub = SubsystemStateMachine::new(
        SubsystemState::Off,
        SimInstant::START,
        StatusPeriodSec::new(1)?,
    );
    assert!(sub.request_erase(SubsystemEraseMode::Zeroize).is_ok());
    assert_eq!(sub.erase_status(), EraseStatus::Processing);
    sub.complete_erase(true);
    assert_eq!(sub.erase_status(), EraseStatus::Completed);

    sub.transition(
        SimInstant::from_nanos(100),
        SubsystemState::PreInitialization,
        TransitionTrigger::Commanded,
    )?;
    sub.transition(
        SimInstant::from_nanos(200),
        SubsystemState::Initialization,
        TransitionTrigger::Automatic,
    )?;
    sub.transition(
        SimInstant::from_nanos(300),
        SubsystemState::Standby,
        TransitionTrigger::Automatic,
    )?;
    sub.transition(
        SimInstant::from_nanos(400),
        SubsystemState::OperateTxOnly,
        TransitionTrigger::Commanded,
    )?;
    sub.transition(
        SimInstant::from_nanos(500),
        SubsystemState::Degraded,
        TransitionTrigger::Fault,
    )?;
    sub.transition(
        SimInstant::from_nanos(600),
        SubsystemState::Shutdown,
        TransitionTrigger::Commanded,
    )?;
    assert!(
        sub.transition(
            SimInstant::from_nanos(700),
            SubsystemState::Standby,
            TransitionTrigger::Commanded,
        )
        .is_err()
    );
    sub.power_cycle(SimInstant::from_nanos(800))?;
    assert_eq!(sub.state(), SubsystemState::Unpowered);
    Ok(())
}

#[test]
fn mission_package_effective_tier_takes_lowest_and_ignores_isolator() {
    let mut mpw = MissionPackageWorksheet::new("pkg-alpha", "2.5");
    mpw.elements.push(PackageElement {
        id: String::from("plat"),
        name: String::from("Air Vehicle"),
        kind: ArchitectureElementKind::Platform,
        tier: Some(ComplianceTier::Tier3),
        csrc: Csrc::Moderate,
        csas: Csas::Tier2,
        status_period_sec: Some(5),
    });
    mpw.elements.push(PackageElement {
        id: String::from("iso"),
        name: String::from("CDS Guard"),
        kind: ArchitectureElementKind::Isolator,
        tier: None,
        csrc: Csrc::High,
        csas: Csas::Tier3,
        status_period_sec: None,
    });
    mpw.elements.push(PackageElement {
        id: String::from("ew"),
        name: String::from("EW Pod"),
        kind: ArchitectureElementKind::Subsystem,
        tier: Some(ComplianceTier::Tier1),
        csrc: Csrc::High,
        csas: Csas::Tier2,
        status_period_sec: Some(1),
    });

    assert_eq!(mpw.effective_tier(), Some(ComplianceTier::Tier1));
    assert_eq!(mpw.highest_csrc(), Some(Csrc::High));
}
