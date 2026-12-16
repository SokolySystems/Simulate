use sim_spacetime::SimInstant;

use crate::{
    AnalyticalLinkEmulator, ApertureAllocationRequest, ApertureArbiter, ApertureCapability,
    ArchitectureElementKind, ComplianceTier, Csas, Csrc, ElementId, FpgaKernelKind, FpgaOffloadJob,
    FpgaOffloadPort, LinkChannelRequest, LinkEmulatorPort, MissionPackageWorksheet, PackageElement,
    RfBandHz, SharedApertureCatalog, SoftwareReferenceFpga, VcrmAuditInput, run_vcrm_audit,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn saif_arbiter_resolves_jam_look_thru_and_rejects_equal_priority_tx() -> TestResult {
    let mut catalog = SharedApertureCatalog::new();
    catalog.register(ApertureCapability {
        aperture_id: String::from("AESA_FWD"),
        band: RfBandHz {
            min_hz: 8_000_000_000,
            max_hz: 12_000_000_000,
        },
        max_tx_power_dbm: 60.0,
        rx_noise_figure_db: 3.5,
        supports_jam_look_thru: true,
    });
    let arbiter = ApertureArbiter::new(catalog);

    let radar_tx = ApertureAllocationRequest {
        requester: ElementId(String::from("radar")),
        aperture_id: String::from("AESA_FWD"),
        band: RfBandHz {
            min_hz: 9_500_000_000,
            max_hz: 10_000_000_000,
        },
        is_transmit: true,
        priority: 10,
        start_at: SimInstant::START,
        duration_us: 1_000,
    };
    let esm_rx = ApertureAllocationRequest {
        requester: ElementId(String::from("esm")),
        aperture_id: String::from("AESA_FWD"),
        band: RfBandHz {
            min_hz: 9_400_000_000,
            max_hz: 9_800_000_000,
        },
        is_transmit: false,
        priority: 4,
        start_at: SimInstant::START,
        duration_us: 1_000,
    };

    let grants = arbiter.arbitrate(&[radar_tx.clone(), esm_rx])?;
    let first = grants.first().ok_or("expected first grant")?;
    assert!(first.blanking_required);
    assert_eq!(
        first.transmit_inhibit_targets,
        vec![ElementId(String::from("esm"))]
    );

    let radar_tx_2 = ApertureAllocationRequest {
        requester: ElementId(String::from("jammer")),
        is_transmit: true,
        priority: 10,
        ..radar_tx.clone()
    };
    assert!(arbiter.arbitrate(&[radar_tx, radar_tx_2]).is_err());
    Ok(())
}

#[test]
fn fpga_reference_and_link_emulator_are_deterministic_and_physics_consistent() -> TestResult {
    let mut fpga = SoftwareReferenceFpga;
    let job = FpgaOffloadJob {
        job_id: 7,
        kernel: FpgaKernelKind::PulseCompression,
        issued_at: SimInstant::START,
        input_samples: vec![0.5, -1.0, 0.25, 0.75],
        scale: 2.0,
    };
    let out1 = fpga.execute(&job)?;
    let out2 = fpga.execute(&job)?;
    assert_eq!(out1.digest, out2.digest);
    assert!(out1.energy > 0.0);

    let mut emu = AnalyticalLinkEmulator::default();
    let clear = emu.evaluate_channel(&LinkChannelRequest {
        link_id: String::from("cdl-1"),
        carrier_freq_hz: 15_000_000_000.0,
        range_m: 30_000.0,
        tx_power_dbm: 40.0,
        tx_gain_dbi: 18.0,
        rx_gain_dbi: 18.0,
        noise_figure_db: 4.0,
        bandwidth_hz: 10_000_000.0,
        jammer_power_dbm: None,
        at: SimInstant::START,
    })?;
    let jammed = emu.evaluate_channel(&LinkChannelRequest {
        link_id: String::from("cdl-1"),
        carrier_freq_hz: 15_000_000_000.0,
        range_m: 30_000.0,
        tx_power_dbm: 40.0,
        tx_gain_dbi: 18.0,
        rx_gain_dbi: 18.0,
        noise_figure_db: 4.0,
        bandwidth_hz: 10_000_000.0,
        jammer_power_dbm: Some(-50.0),
        at: SimInstant::START,
    })?;
    assert!(clear.link_up);
    assert!(!jammed.link_up);
    assert!(clear.sinr_db > jammed.sinr_db);
    Ok(())
}

#[test]
fn vcrm_audit_detects_pass_and_invalid_uri_failure() {
    let mut pkg = MissionPackageWorksheet::new("test-pkg", "2.5");
    pkg.elements.push(PackageElement {
        id: String::from("air-1"),
        name: String::from("Platform"),
        kind: ArchitectureElementKind::Platform,
        tier: Some(ComplianceTier::Tier2),
        csrc: Csrc::Moderate,
        csas: Csas::Tier2,
        status_period_sec: Some(5),
    });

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

    let pass_report = run_vcrm_audit(&VcrmAuditInput {
        package: pkg.clone(),
        uris: vec![
            String::from("https://host/file.nitf"),
            String::from("rdma://h:0:4096/"),
        ],
        position_rates_milli_hz: vec![(1_000, false), (50_000, true)],
        aperture_catalog: cat.clone(),
        aperture_requests: Vec::new(),
    });
    assert!(pass_report.passed);
    assert_eq!(pass_report.effective_tier, Some(ComplianceTier::Tier2));

    let fail_report = run_vcrm_audit(&VcrmAuditInput {
        package: pkg,
        uris: vec![String::from("https://host/file.nitf?bad=query")],
        position_rates_milli_hz: vec![(1_000, false)],
        aperture_catalog: cat,
        aperture_requests: Vec::new(),
    });
    assert!(!fail_report.passed);
}
