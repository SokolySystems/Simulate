# OMS v2.5 & Hardware-in-the-Loop Resource Fabric

`sim-oms` (`crates/sim-oms`) and `wargame-harness` (`apps/wargame-harness`) establish
a deterministic, sans-IO Open Mission Systems (OMS) Standard v2.5 (`OMSC-STD-001 Rev M`)
and hardware-resource foundation inside `Simulate`, ready to integrate mission autonomy,
RF/EMSO apertures, link emulators, and FPGA accelerators without Python harnesses.

## 1. OMS Standard v2.5 Core (`sim-oms`)

`sim-oms` models the normative OMS building blocks on top of `sim-spacetime` and `sim-geo`
with zero network, thread, or filesystem I/O so the exact same code runs on native targets
and `wasm32-unknown-unknown`:

- **Service & Subsystem Lifecycles** (`crates/sim-oms/src/state.rs`):
  - `ServiceStateMachine` enforces Figure 6.1-3 transitions across `Initializing`, `Normal`,
    `Degraded`, `Paused`, and the terminal `Inoperable` state, including pause-origin tracking.
  - `SubsystemStateMachine` enforces Figure 6.2-3 transitions across `Unpowered`, `Off`,
    `PreInitialization`, `Initialization`, `Standby`, `Operate`, `OperateRxOnly`,
    `OperateTxOnly`, `Calibration`, `InitiatedBit`, `Maintenance`, `Degraded`, `Shutdown`,
    and `NotInstalled`, plus §6.2.3.1 `SubsystemEraseMode` (`ClassifiedDataErase`, `Zeroize`,
    `CdeAndZeroize`, `Disable`) and `StatusPeriodSec` (`1..=600` s per `STD-000321` / `STD-008670`).
- **Mission Package Compliance Rollup** (`crates/sim-oms/src/package.rs`):
  - `MissionPackageWorksheet` captures `Platform`, `Subsystem`, `Service`, and `Isolator`
    elements with `Csrc`, `Csas`, and `ComplianceTier`, computing the OMS §7.5 lowest-tier
    rollup across all non-isolator elements (`STD-009208` / `STD-009210` / `STD-009212`).
- **UCI Tier 1 & Tier 2 Contracts & Exchanges** (`crates/sim-oms/src/messages.rs`, `crates/sim-oms/src/exchange.rs`):
  - Typed Tier 1 (`ControlStatus`, `ServiceStatus`, `SubsystemStatus`, `PositionReport`,
    `PositionReportDetailed`, `RoutePlan`, `Task`, `Entity`, `SignalReport`, `ProductMetadata`)
    and Tier 2 (`ServiceSettingsCommand`, `Capability`, `Activity`, `Requirement`,
    `MissionPlan`, `ResourceAllocation`) payloads.
  - `OmsUri` validates all 11 OMS Table 6.3-7 URI schemes (`tcp`, `udp`, `ftp`, `ftps`,
    `http`, `https`, `nfs`, `tftp`, `jpip`, `rtp`, `rdma`), prohibiting HTTP/HTTPS queries
    and fragments (`STD-006938` / `STD-006942`) and validating `rdma` host/offset/size tuples.
- **Deterministic Common Abstraction Layer (`DeterministicCalBus`)** (`crates/sim-oms/src/cal.rs`):
  - `CalTransport` and `DeterministicCalBus` order messages by `(deliver_at, seq)` on
    `SimInstant`, enforce `BestEffortLatest` superseding drops, and support `snapshot`,
    `restore`, `fork`, and `advance_epoch` timeline isolation.
- **VCRM Audit** (`crates/sim-oms/src/vcrm.rs`):
  - `run_vcrm_audit` checks OMS state-machine invariants, status periods, URI compliance,
    lowest-tier rollup, §6.5.6 `PositionReport` rates, and SAIF aperture arbitration, emitting
    a hashed `VcrmReport`.

## 2. Hardware Resource Fabric (FPGA, RF Aperture, Link Emulator)

`crates/sim-oms/src/hardware.rs` defines transport-agnostic traits and descriptors designed
to bridge from analytical Rust surrogates (`VirtualAnalytical`) to emulated SIL (`EmulatedSil`)
and physical bench gear (`HardwareLoopback` / `LiveHardware`):

- **Time Synchronization & Execution Tiers**: `TimeSyncDiscipline` (`SimMasterClock`,
  `PtpIeee1588v2`, `OnePpsIrigB`, `PttiMilStd`, `Ntp`) and `ResourceSyncPolicy` align directly
  with `sim-core`'s `ExternalNodeBridge` (`LockstepBarrier` and `RealTimeStamped` with
  `advance_epoch` stale-reply discarding).
- **SAIF Shared Apertures**: `SharedApertureCatalog` and `ApertureArbiter` arbitrate overlapping
  RF passbands and windows, issuing `BlankingPulse` and `TransmitInhibit` targets for Jam
  Look-Thru or rejecting equal-priority simultaneous transmit collisions.
- **RF/Link Emulators & High-Speed Streams**: `LinkEmulatorPort` (with deterministic
  `AnalyticalLinkEmulator` implementing Friis path loss, thermal noise, jammer SINR, and
  propagation delay) alongside MORA VITA 49 (`VrtStreamDescriptor`), VITA 17.3
  (`SpeadChannelDescriptor`), and `RdmaBufferDescriptor`.
- **FPGA Offload**: `FpgaOffloadPort` and `SoftwareReferenceFpga` provide bit-exact
  reference digests across radar pulse compression, matched filtering, DDC channelization,
  beamforming weights, and link-layer cryptography.

## 3. Pure-Rust Fixed Harness (`wargame-harness`)

`apps/wargame-harness` provides fixed, reproducible regression and rollout workflows in pure
Rust with zero Python dependencies:

```sh
cargo run --locked -p wargame-harness -- vcrm-check
cargo run --locked -p wargame-harness -- bench-hardware --sync lockstep --steps 32
cargo run --locked -p wargame-harness -- bench-hardware --sync realtime --steps 32
cargo run --locked -p wargame-harness -- rollout --branches 4 --seed 42
```

As multi-domain simulation crates (`sim-land`, `sim-maritime`, `sim-emso`, `sim-cyber`, and
`sim-dis`) are added in subsequent sprints, each domain plugs into `DeterministicCalBus`,
SAIF `ApertureArbiter`, and `wargame-harness` without altering the deterministic master clock.
