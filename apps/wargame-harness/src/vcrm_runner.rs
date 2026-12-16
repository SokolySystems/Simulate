use sim_oms::{
    ApertureAllocationRequest, ApertureCapability, ArchitectureElementKind, ComplianceTier, Csas,
    Csrc, ElementId, MissionPackageWorksheet, PackageElement, RfBandHz, SharedApertureCatalog,
    VcrmAuditInput, VcrmReport, run_vcrm_audit,
};
use sim_spacetime::SimInstant;

pub fn run_default_vcrm_check() -> VcrmReport {
    let package = sample_mission_package();
    let (aperture_catalog, aperture_requests) = sample_saif_setup();

    run_vcrm_audit(&VcrmAuditInput {
        package,
        uris: vec![
            String::from("tcp://10.10.1.2:4100/cal"),
            String::from("udp://239.20.0.5:50000/vita49"),
            String::from("https://10.10.1.10/products/sar_tile_01.nitf"),
            String::from("rdma://10.10.1.20:0:1048576/fpga_ring"),
        ],
        position_rates_milli_hz: vec![(1, false), (500, false), (1_000, false), (50_000, true)],
        aperture_catalog,
        aperture_requests,
    })
}

fn sample_mission_package() -> MissionPackageWorksheet {
    let mut pkg = MissionPackageWorksheet::new("multi-domain-taskforce-01", "2.5");
    pkg.elements = vec![
        PackageElement {
            id: String::from("air-platform"),
            name: String::from("Tactical Air Vehicle"),
            kind: ArchitectureElementKind::Platform,
            tier: Some(ComplianceTier::Tier2),
            csrc: Csrc::Moderate,
            csas: Csas::Tier2,
            status_period_sec: Some(5),
        },
        PackageElement {
            id: String::from("aesa-radar"),
            name: String::from("X-Band AESA Subsystem"),
            kind: ArchitectureElementKind::Subsystem,
            tier: Some(ComplianceTier::Tier2),
            csrc: Csrc::Moderate,
            csas: Csas::Tier2,
            status_period_sec: Some(2),
        },
        PackageElement {
            id: String::from("emso-pod"),
            name: String::from("Cognitive EW Pod"),
            kind: ArchitectureElementKind::Subsystem,
            tier: Some(ComplianceTier::Tier1),
            csrc: Csrc::High,
            csas: Csas::Tier3,
            status_period_sec: Some(1),
        },
        PackageElement {
            id: String::from("c2-router"),
            name: String::from("CAL Mission Service"),
            kind: ArchitectureElementKind::Service,
            tier: Some(ComplianceTier::Tier2),
            csrc: Csrc::Moderate,
            csas: Csas::Tier2,
            status_period_sec: Some(5),
        },
        PackageElement {
            id: String::from("cds-guard"),
            name: String::from("Cross-Domain Isolator"),
            kind: ArchitectureElementKind::Isolator,
            tier: None,
            csrc: Csrc::High,
            csas: Csas::Tier3,
            status_period_sec: None,
        },
    ];
    pkg
}

fn sample_saif_setup() -> (SharedApertureCatalog, Vec<ApertureAllocationRequest>) {
    let mut catalog = SharedApertureCatalog::new();
    catalog.register(ApertureCapability {
        aperture_id: String::from("AESA_FWD"),
        band: RfBandHz {
            min_hz: 8_000_000_000,
            max_hz: 12_000_000_000,
        },
        max_tx_power_dbm: 62.0,
        rx_noise_figure_db: 3.0,
        supports_jam_look_thru: true,
    });

    let requests = vec![
        ApertureAllocationRequest {
            requester: ElementId(String::from("aesa-radar")),
            aperture_id: String::from("AESA_FWD"),
            band: RfBandHz {
                min_hz: 9_600_000_000,
                max_hz: 10_000_000_000,
            },
            is_transmit: true,
            priority: 10,
            start_at: SimInstant::START,
            duration_us: 2_000,
        },
        ApertureAllocationRequest {
            requester: ElementId(String::from("emso-pod")),
            aperture_id: String::from("AESA_FWD"),
            band: RfBandHz {
                min_hz: 9_500_000_000,
                max_hz: 9_900_000_000,
            },
            is_transmit: false,
            priority: 5,
            start_at: SimInstant::START,
            duration_us: 2_000,
        },
    ];

    (catalog, requests)
}

#[cfg(test)]
mod tests {
    use sim_oms::ComplianceTier;

    use super::run_default_vcrm_check;

    #[test]
    fn default_vcrm_check_passes_and_rolls_up_tier1() {
        let report = run_default_vcrm_check();
        assert!(report.passed);
        assert_eq!(report.effective_tier, Some(ComplianceTier::Tier1));
        assert_eq!(report.checks.len(), 7);
    }
}
