import CoreGraphics
import Foundation
import IndicateAppleDisplay
import Observation
import QuartzCore
import simd
import flightdeck_ffiFFI
#if os(iOS)
import UIKit
#endif

/// Thread-safe scene buffer mailbox feeding `IndicateAppleDisplay` background render workers.
final class SceneMailbox: @unchecked Sendable {
    private let lock = NSLock()
    private var generation: UInt32 = 0
    private var pfd: [UInt8] = []
    private var hsi: [UInt8] = []
    private var hud: [UInt8] = []
    private var hwdOverlay: [UInt8] = []
    private var terrainVolume: [UInt8] = []

    func publish(scenes: InstrumentSceneSet, generation: UInt32) {
        lock.lock()
        self.generation = generation
        self.pfd = scenes.pfdScene
        self.hsi = scenes.hsiScene
        self.hud = scenes.hudScene
        self.hwdOverlay = scenes.hwdOverlayScene
        self.terrainVolume = scenes.terrainVolumeScene
        lock.unlock()
    }

    func pfdFrame() -> SceneFrame {
        lock.lock()
        defer { lock.unlock() }
        return SceneFrame(bytes: pfd, generation: generation)
    }

    func hsiFrame() -> SceneFrame {
        lock.lock()
        defer { lock.unlock() }
        return SceneFrame(bytes: hsi, generation: generation)
    }

    func hudFrame() -> SceneFrame {
        lock.lock()
        defer { lock.unlock() }
        return SceneFrame(bytes: hud, generation: generation)
    }

    func hwdOverlayFrame() -> SceneFrame {
        lock.lock()
        defer { lock.unlock() }
        return SceneFrame(bytes: hwdOverlay, generation: generation)
    }

    func terrainVolumeFrame() -> VolumeFrame {
        lock.lock()
        defer { lock.unlock() }
        return VolumeFrame(bytes: terrainVolume, generation: generation)
    }
}

/// Thread-safe lock wrapper around the Rust `FlightDeckSession` pointer so `PanelDisplay` background
/// workers can re-emit the conformal HUD at the exact requested `designFrame` without data races.
final class FfiSessionHandle: @unchecked Sendable {
    private let lock = NSLock()
    private let ptr: OpaquePointer?
    private var generation: UInt32 = 1
    private var telemetrySeq: UInt64 = 0
    private var lastBgStatusDispatchMediaTime: CFTimeInterval = -100.0
    private var lastGdl90ModeNotifyMediaTime: CFTimeInterval = -100.0
    private var lastXPlaneNotifyMediaTime: CFTimeInterval = -100.0
    private var lastXPlaneAcceptedSeen: Bool = false
    private var lastLiveUdpPacketMediaTime: CFTimeInterval = -100.0
    private var cockpitFeedEmitter: CockpitFeedUdpEmitter?

    func setCockpitFeedEmitter(_ emitter: CockpitFeedUdpEmitter?) {
        lock.lock()
        cockpitFeedEmitter = emitter
        lock.unlock()
    }

    func emitCockpitFeedStateIfActive(nowMonoUs: UInt64) {
        let out: (Data, CockpitFeedUdpEmitter)? = {
            lock.lock()
            defer { lock.unlock() }
            guard let ptr, let emitter = cockpitFeedEmitter else { return nil }
            var buf = [UInt8](repeating: 0, count: 128)
            let written = buf.withUnsafeMutableBufferPointer { raw in
                flightdeck_session_cockpit_feed_encode_state(ptr, nowMonoUs, raw.baseAddress, raw.count)
            }
            guard written > 0 else { return nil }
            return (Data(buf.prefix(written)), emitter)
        }()
        if let (data, emitter) = out {
            emitter.sendDatagram(data)
        }
    }

    func emitCockpitFeedTrafficIfActive(nowMonoUs: UInt64) {
        let out: (Data, CockpitFeedUdpEmitter)? = {
            lock.lock()
            defer { lock.unlock() }
            guard let ptr, let emitter = cockpitFeedEmitter else { return nil }
            let buf = flightdeck_session_cockpit_feed_encode_traffic(ptr, nowMonoUs)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let outPtr = buf.ptr, buf.len > 0 else { return nil }
            return (Data(bytes: outPtr, count: buf.len), emitter)
        }()
        if let (data, emitter) = out {
            emitter.sendDatagram(data)
        }
    }

    func ingestCockpitFeedDatagram(_ data: Data, nowMonoUs: UInt64, nowMs: UInt64) -> UInt8 {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr, !data.isEmpty else { return 0 }
        return data.withUnsafeBytes { rawBuf in
            let base = rawBuf.bindMemory(to: UInt8.self).baseAddress
            return flightdeck_session_cockpit_feed_ingest_datagram(ptr, base, data.count, nowMonoUs, nowMs)
        }
    }

    init(ptr: OpaquePointer?) {
        self.ptr = ptr
    }

    deinit {
        if let ptr {
            flightdeck_session_free(ptr)
        }
    }

    func withSession<R>(_ body: (OpaquePointer) -> R) -> R? {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr else { return nil }
        return body(ptr)
    }

    func setGeneration(_ gen: UInt32) {
        lock.lock()
        generation = max(gen, 1)
        lock.unlock()
    }

    func ingestConnextBackground(
        _ data: Data,
        nowMs: UInt64,
        nowMedia: CFTimeInterval
    ) -> (writes: [[UInt8]], shouldRefreshStatus: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr else { return ([], false) }
        telemetrySeq &+= 1
        let rxMonoUs = cockpitFeedNowMonoUs()
        let revision = flightdeck_session_guidance_revision(ptr)
        let fisB = flightdeck_session_fisb_revision(ptr)
        flightdeck_session_cockpit_feed_note_panel_rx(ptr, rxMonoUs)
        let writes: [[UInt8]] = data.withUnsafeBytes { rawBuf in
            let base = rawBuf.bindMemory(to: UInt8.self).baseAddress
            let outBuf = flightdeck_session_ingest_connext(ptr, base, data.count, nowMs)
            defer { flightdeck_byte_buffer_free(outBuf) }
            guard let outPtr = outBuf.ptr, outBuf.len > 0 else { return [] }
            return decodeWriteBatch(UnsafeBufferPointer(start: outPtr, count: outBuf.len))
        }
        var feedPayload: (Data, CockpitFeedUdpEmitter)?
        if let emitter = cockpitFeedEmitter {
            var buf = [UInt8](repeating: 0, count: 128)
            let txMonoUs = cockpitFeedNowMonoUs()
            let written = buf.withUnsafeMutableBufferPointer { raw in
                flightdeck_session_cockpit_feed_encode_state(ptr, txMonoUs, raw.baseAddress, raw.count)
            }
            if written > 0 {
                feedPayload = (Data(buf.prefix(written)), emitter)
            }
        }
        let shouldRefresh = revision != flightdeck_session_guidance_revision(ptr)
            || fisB != flightdeck_session_fisb_revision(ptr)
            || !writes.isEmpty || (nowMedia - lastBgStatusDispatchMediaTime) >= 0.50
        if shouldRefresh {
            lastBgStatusDispatchMediaTime = nowMedia
        }
        if let (payload, emitter) = feedPayload {
            emitter.sendDatagram(payload)
        }
        return (writes, shouldRefresh)
    }

    func ingestGdl90Background(_ data: Data, nowMs: UInt64, nowMedia: CFTimeInterval) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr else { return false }
        telemetrySeq &+= 1
        let fisB = flightdeck_session_fisb_revision(ptr)
        let nowUtcS = Int64(Date().timeIntervalSince1970)
        let rxMonoUs = cockpitFeedNowMonoUs()
        flightdeck_session_cockpit_feed_note_panel_rx(ptr, rxMonoUs)
        data.withUnsafeBytes { rawBuf in
            let base = rawBuf.bindMemory(to: UInt8.self).baseAddress
            flightdeck_session_ingest_gdl90_at(ptr, base, data.count, nowUtcS, nowMs)
        }
        if let emitter = cockpitFeedEmitter {
            var buf = [UInt8](repeating: 0, count: 128)
            let txMonoUs = cockpitFeedNowMonoUs()
            let written = buf.withUnsafeMutableBufferPointer { raw in
                flightdeck_session_cockpit_feed_encode_state(ptr, txMonoUs, raw.baseAddress, raw.count)
            }
            if written > 0 {
                emitter.sendDatagram(Data(buf.prefix(written)))
            }
        }
        guard data.count >= 6 && data.contains(0x7E) else { return false }
        lastLiveUdpPacketMediaTime = nowMedia
        if fisB != flightdeck_session_fisb_revision(ptr) || (nowMedia - lastGdl90ModeNotifyMediaTime) >= 0.50 {
            lastGdl90ModeNotifyMediaTime = nowMedia
            return true
        }
        return false
    }

    func noteLiveUdpPacket(nowMedia: CFTimeInterval = CACurrentMediaTime()) {
        lock.lock()
        lastLiveUdpPacketMediaTime = nowMedia
        lock.unlock()
    }

    func resetLiveUdpPacket() {
        lock.lock()
        lastLiveUdpPacketMediaTime = -100.0
        lock.unlock()
    }

    func hasRecentLiveUdpPacket(nowMedia: CFTimeInterval = CACurrentMediaTime(), windowSec: CFTimeInterval = 5.0) -> Bool {
        lock.lock()
        let delta = nowMedia - lastLiveUdpPacketMediaTime
        lock.unlock()
        return delta >= 0.0 && delta < windowSec
    }

    func ingestXPlaneUdpBackground(
        _ data: Data,
        nowMs: UInt64,
        nowMedia: CFTimeInterval
    ) -> (accepted: UInt32, shouldNotifyUi: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr else { return (0, false) }
        let accepted = data.withUnsafeBytes { rawBuf in
            let base = rawBuf.bindMemory(to: UInt8.self).baseAddress
            return flightdeck_session_ingest_xplane_udp(ptr, base, data.count, nowMs)
        }
        guard accepted > 0 else { return (0, false) }
        telemetrySeq &+= UInt64(accepted)
        lastLiveUdpPacketMediaTime = nowMedia
        let shouldNotify = !lastXPlaneAcceptedSeen || (nowMedia - lastXPlaneNotifyMediaTime) >= 0.50
        if shouldNotify {
            lastXPlaneAcceptedSeen = true
            lastXPlaneNotifyMediaTime = nowMedia
        }
        return (accepted, shouldNotify)
    }

    func padScene(_ expected: UInt32, fieldOfView: Float) -> SceneFrame? {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr, expected == generation, fieldOfView.isFinite else { return nil }
        flightdeck_session_set_hud_fov(ptr, fieldOfView)
        let size = HudRegistration.designFrame
        let buf = flightdeck_session_emit_hud(ptr, Float(size.width), Float(size.height))
        defer { flightdeck_byte_buffer_free(buf) }
        guard let base = buf.ptr, buf.len > 0, buf.len <= SceneBudget.maxSceneBytes else { return nil }
        return SceneFrame(bytes: Array(UnsafeBufferPointer(start: base, count: buf.len)), generation: expected)
    }

    func emitHudFrame(designFrame: CGRect, fallback: SceneFrame) -> SceneFrame {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr else { return fallback }
        let w = Float(min(max(designFrame.width, 390.0), 2560.0))
        let h = Float(min(max(designFrame.height, 390.0), 1600.0))
        let buf = flightdeck_session_emit_hud(ptr, w, h)
        defer { flightdeck_byte_buffer_free(buf) }
        guard let base = buf.ptr, buf.len > 0 else { return fallback }
        let bytes = Array(UnsafeBufferPointer(start: base, count: buf.len))
        return SceneFrame(bytes: bytes, generation: max(generation, fallback.generation))
    }

    func stepXrFrame(nowMs: UInt64, headPose: PilotHeadPose?) -> FlightDeckFrame? {
        lock.lock()
        defer { lock.unlock() }
        guard let ptr else { return nil }
        if let headPose {
            flightdeck_session_set_head_pose(ptr, headPose.yawRad, headPose.pitchRad, headPose.rollRad)
        }
        generation &+= 1
        let gen = max(generation, 1)
        let renderMonoUs = cockpitFeedNowMonoUs()
        flightdeck_session_cockpit_feed_set_render_mono_us(ptr, renderMonoUs)
        let buf = flightdeck_session_render_frame(ptr, nowMs)
        defer { flightdeck_byte_buffer_free(buf) }
        guard let outPtr = buf.ptr, buf.len > 0 else { return nil }
        return try? decodeFlightDeckFrame(
            UnsafeBufferPointer(start: outPtr, count: buf.len),
            generation: gen
        )
    }
}

/// Operating mode for the Vision Pro spatial flight-deck display.
public enum XrOperatingMode: String, CaseIterable, Identifiable, Sendable {
    /// Live aircraft cockpit backed by encrypted `CockpitFeed` (Panel / GDL-90 fallback).
    case liveCockpit
    /// Desktop / immersive simulator link (`Simulate`, X-Plane, MSFS via UDP discovery & `:49002` / GDL-90).
    case simulator

    public var id: String { rawValue }

    /// Concise pilot-facing display title for the operating mode picker.
    public var title: String {
        switch self {
        case .liveCockpit: "Live Cockpit"
        case .simulator: "Simulator"
        }
    }
}

/// Contextual, dismissible cockpit prompt surfaced when flight-plan or flight-phase events occur.
public enum CockpitFplPhasePrompt: Equatable, Identifiable, Sendable {
    case sarOverdue(planId: String, routeTitle: String, suggestedAirport: String?)
    case activateVfrOnTakeoff(planId: String, routeTitle: String)
    case closeVfrOnLanding(planId: String, routeTitle: String, suggestedAirport: String?)
    case atcAmendmentReceived(planId: String, label: String, diffSummary: [String])
    case unfiledLocalChanges(planId: String, canAmendRemotely: Bool, diffSummary: [String])
    case sendRouteToPanel(routeSummary: String)

    public var id: String {
        switch self {
        case let .sarOverdue(planId, _, _): "sarOverdue:\(planId)"
        case let .activateVfrOnTakeoff(planId, _): "activateVfrOnTakeoff:\(planId)"
        case let .closeVfrOnLanding(planId, _, _): "closeVfrOnLanding:\(planId)"
        case let .atcAmendmentReceived(planId, _, _): "atcAmendmentReceived:\(planId)"
        case let .unfiledLocalChanges(planId, _, _): "unfiledLocalChanges:\(planId)"
        case let .sendRouteToPanel(routeSummary): "sendRouteToPanel:\(routeSummary)"
        }
    }

    internal var fingerprint: String {
        switch self {
        case let .sarOverdue(planId, routeTitle, apt):
            "sarOverdue|\(planId)|\(routeTitle)|\(apt ?? "")"
        case let .activateVfrOnTakeoff(planId, routeTitle):
            "activateVfrOnTakeoff|\(planId)|\(routeTitle)"
        case let .closeVfrOnLanding(planId, routeTitle, apt):
            "closeVfrOnLanding|\(planId)|\(routeTitle)|\(apt ?? "")"
        case let .atcAmendmentReceived(planId, label, diff):
            "atcAmendmentReceived|\(planId)|\(label)|\(diff.joined(separator: ";"))"
        case let .unfiledLocalChanges(planId, canAmend, diff):
            "unfiledLocalChanges|\(planId)|\(canAmend)|\(diff.joined(separator: ";"))"
        case let .sendRouteToPanel(routeSummary):
            "sendRouteToPanel|\(routeSummary)"
        }
    }

    internal var priority: Int {
        switch self {
        case .sarOverdue: 100
        case .closeVfrOnLanding: 90
        case .activateVfrOnTakeoff: 80
        case .atcAmendmentReceived: 70
        case .unfiledLocalChanges: 50
        case .sendRouteToPanel: 40
        }
    }
}

/// Main-actor observable state & FFI session coordinator for the iPadOS EFB/GCS & Vision Pro flight-deck apps.
@MainActor
@Observable
public final class FlightDeckController {
    /// The same touch hold duration that the desktop simulator uses.
    public static var glanceHold: Duration {
        .milliseconds(Int64(flightdeck_glance_hold_ms()))
    }

    /// Explicitly declared celestial body and vertical datum (`WGS-84 / EGM96`, `WGS-84 HAE`, `Moon IAU`, `Mars IAU`).
    public private(set) var celestialBody: CelestialBody
    /// Physical ellipsoid, render radius, and gravity queried from `sim-geo` for `celestialBody`.
    public private(set) var bodyParameters: CelestialBodyParameters

    /// Active telemetry feed (`ConnextLiveTcp`, `Gdl90LiveUdp`, or `KmlReplay`).
    public var sourceMode: TelemetrySourceMode = .gdl90LiveUdp {
        didSet {
            guard sourceMode != oldValue else { return }
            applySourceMode(sourceMode)
        }
    }

    /// Digital Crown virtual/reality blend (`0.0` = 100% real outside passthrough;
    /// `1.0` = 85% synthetic terrain + **15% real outside passthrough floor**).
    public var crownTurn: Float = 0.55 {
        didSet {
            let clamped = crownTurn.isFinite ? min(max(crownTurn, 0.0), 1.0) : 0.0
            if clamped != crownTurn {
                crownTurn = clamped
                return
            }
            guard abs(clamped - oldValue) > 1e-5 else { return }
            _ = sessionHandle.withSession { flightdeck_session_set_crown_turn($0, clamped) }
            publishXrRenderSnapshot()
        }
    }

    /// Currently designated ADS-B `trackId` for HUD target lock cues (`nil` = automatic TA/RA).
    public var designatedTrackId: UInt64? {
        didSet {
            let hasTrack = designatedTrackId != nil
            let trackVal = designatedTrackId ?? 0
            _ = sessionHandle.withSession {
                flightdeck_session_set_designated_track($0, hasTrack, trackVal)
            }
            publishXrRenderSnapshot()
        }
    }

    /// Hostname or IP of an `avionics-link` Connext TCP bridge.
    public var connextHost: String = "127.0.0.1"
    /// TCP port of an `avionics-link` Connext TCP bridge.
    public var connextPort: UInt16 = 5760
    /// UDP port for portable GDL-90 ADS-B/AHRS receivers (`4000` standard).
    public var gdl90Port: UInt16 = 4000
    /// UDP port for X-Plane 11/12 & MSFS bridge ForeFlight-protocol datagrams (`49002` standard).
    public var xplaneUdpPort: UInt16 = flightdeck_xplane_udp_port()

    /// Live transport status text.
    public private(set) var transportStatus: String = "Ready"
    /// Whether the Connext TCP client is connected.
    public internal(set) var isConnextConnected: Bool = false {
        didSet {
            followSimulatorPairing()
            if oldValue != isConnextConnected { panelConnectionChanged() }
        }
    }
    /// Whether the simulator on the panel link takes flight plans from this device.
    public internal(set) var simulatorPairing: SimulatorPairing = .notAsked
    /// Whether the GDL-90 UDP listener is active.
    public private(set) var isGdl90Listening: Bool = false
    /// Whether the X-Plane / MSFS ForeFlight UDP (`:49002`) listener is active.
    public internal(set) var isXPlaneUdpListening: Bool = false
    /// Simulator label advertised by incoming UDP `:49002` telemetry (e.g. `"X-Plane 12"`, `"MSFS"`).
    public private(set) var externalSimLabel: String? = nil
    /// Count of decoded messages received on UDP `:49002`.
    public private(set) var externalSimPacketsReceived: UInt64 = 0
    /// Simulators currently discovered via cross-platform UDP `:63093` beacons.
    public internal(set) var discoveredSimulators: [DiscoveredSimulatorPanel] = []
    /// Automatically attach Connext TCP + GDL-90 UDP when an unambiguous simulator appears on Wi-Fi.
    public var autoConnectSimulator: Bool = true
    /// Human-readable label for the active Wi-Fi discovered simulator connection.
    public internal(set) var connectedSimulatorLabel: String? = nil
    /// ExternalAccessory protocol identifier for Garmin panels (`com.garmin.connext` default).
    public var garminProtocolIdentifier: String = "com.garmin.connext"
    /// Whether direct iPadOS `ExternalAccessory` attachment is enabled.
    public var garminAccessoryEnabled: Bool = true
    /// Whether a physical Garmin Connext `EASession` stream is currently open.
    public var isGarminAccessoryConnected: Bool = false {
        didSet { if oldValue != isGarminAccessoryConnected { panelConnectionChanged() } }
    }
    /// Connected physical Garmin accessory name/status summary.
    public private(set) var connectedAccessorySummary: String = "Waiting for a panel"
    /// UserDefaults key persisting the pilot's Internet ADS-B toggle across launches.
    public static let internetAdsbEnabledDefaultsKey = "sokoly.flightdeck.internetAdsbEnabled"

    /// Whether community Internet ADS-B (`adsb.lol` / `opendata.adsb.fi`) polling is enabled.
    public var internetAdsbEnabled: Bool = false
    /// Search radius (`15...250 NM`) for Internet ADS-B queries around ownship or map center.
    public var internetAdsbRadiusNm: Int = 60 {
        didSet {
            let clamped = min(max(internetAdsbRadiusNm, 15), 250)
            if clamped != internetAdsbRadiusNm {
                internetAdsbRadiusNm = clamped
                return
            }
            syncInternetAdsbQueryCenterIfEnabled()
        }
    }
    /// Whole width of the corridor around the planned path, one of ``PlanCorridor/widthsNm``.
    public var planCorridorWidthNm = PlanCorridor.savedWidthNm() {
        didSet { PlanCorridor.save(widthNm: planCorridorWidthNm) }
    }
    /// Whether traffic arrives from the internet.
    public internal(set) var internetTraffic = InternetTrafficState.off
    /// Optional custom readsb relay URL persisted across launches.
    public var internetAdsbRelayURL: String = ""
    /// Active `Airmass` weather provenance & product summary from Rust `WeatherStore`.
    public var airmassSummary: AirmassSummaryModel = AirmassSummaryModel()
    /// Monotonic revision bumped when Airmass GeoJSON weather features refresh.
    public var airmassOverlayRevision: UInt64 = 1
    /// Currently active `Flight` record (`1 Flight ↔ 1 Briefing`).
    public var activeFlightRecord: FlightRecordModel?
    /// Whether ownship's own Mode-S / N-number ADS-B shadow is omitted from 2D/3D displays (default `true`).
    public var omitOwnshipAdsb: Bool = true
    /// Optional manual 6-hex ICAO24 (`"AD99B0"`) or US N-number (`"N9758H"`) ownship filter override.
    public var manualOwnshipFilter: String = ""
    /// Published as a unit with the rendered tape, independently of the 2 Hz receiver poll.
    public private(set) var hudAltimetry: HudAltimetry?
    @ObservationIgnored private var altimetryRevision: UInt64?
    /// Multi-source `world-surveillance` statistics, detected ownship identity, and Garmin panel status.
    public var panelStatus: PanelAndSurveillanceStatus = PanelAndSurveillanceStatus()
    /// UserDefaults key persisting the one-way panel-to-device auto-sync toggle.
    public static let autoSyncPanelRouteDefaultsKey = "com.sokolysystems.flightdeck.autoSyncPanelRoute.v1"
    /// Automatically imports route & Direct-To updates pushed from a connected Garmin panel
    /// (strictly one-way: panel → device; never sends local edits to the panel automatically).
    public var autoSyncPanelRoute: Bool = UserDefaults.standard.object(
        forKey: FlightDeckController.autoSyncPanelRouteDefaultsKey
    ) as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(autoSyncPanelRoute, forKey: Self.autoSyncPanelRouteDefaultsKey)
        }
    }
    /// Dev/staging-gated Connext wire logger (no-op in production builds).
    public let connextDevLogger: ConnextDevWireLogger
    /// Dev/staging-gated ground-test probe runner (persists across view navigation; no-op in production builds).
    public let connextGroundProbe: ConnextDevGroundProbeRunner
    /// Status banner note for `Get Plan from Panel` / `Send Plan to Panel` actions.
    public var panelSyncNote: String = ""
    /// Latest auto-synced panel Direct-To / route notification message for cockpit banner toasts.
    public var lastAutoSyncedBanner: String?
    /// Monotonic counter incremented when `lastAutoSyncedBanner` refreshes.
    public var lastAutoSyncedBannerGeneration: UInt64 = 0
    /// Clutter-control filter for 3D XR / Synthetic Vision traffic targets (AC 25-11B default `.relevant`).
    public var xrDeclutterMode: TrafficXrDeclutterMode = .relevant
    /// Whether 3D XR traffic targets render vertical co-altitude reference stems to ownship's flight level.
    public var showCoAltitudeStems: Bool = false
    /// Whether off-boresight (`> 28°` off head gaze) `TA`/`RA`/designated targets show 3D HWD perimeter locators.
    public var showOffAxisTargetCues: Bool = true
    /// Latest pilot head orientation relative to aircraft forward cockpit axes.
    public private(set) var headPose: PilotHeadPose = PilotHeadPose()
    /// Pilot-selectable Synthetic Vision attitude & heading fusion policy (`Auto`, `Panel + Gyro`, `Own IMU`).
    public var attitudeFusionMode: SvsAttitudeFusionMode = .autoPanelThenImu {
        didSet {
            guard attitudeFusionMode != oldValue else { return }
            _ = sessionHandle.withSession {
                flightdeck_session_set_attitude_fusion_mode($0, attitudeFusionMode.rawValue)
            }
            syncDeviceSensorsActivation()
            refreshPanelAndSurveillanceStatus()
        }
    }
    /// Whether internal device GPS + Barometer (`CoreLocation` + `CMAltimeter`) is permitted when external Garmin/GDL-90 GNSS is offline.
    public var allowDeviceGnssFallback: Bool = true {
        didSet {
            guard allowDeviceGnssFallback != oldValue else { return }
            _ = sessionHandle.withSession {
                flightdeck_session_set_allow_device_gnss($0, allowDeviceGnssFallback)
            }
            syncDeviceSensorsActivation()
            refreshPanelAndSurveillanceStatus()
        }
    }
    /// Vision Pro operating mode (`.liveCockpit` suppresses Internet ADS-B in XR and stops sim discovery on visionOS).
    public var xrOperatingMode: XrOperatingMode = .liveCockpit {
        didSet {
            guard xrOperatingMode != oldValue else { return }
            applyXrOperatingMode(xrOperatingMode)
        }
    }
    /// Whether high-latency community Internet ADS-B tracks may overlay conformal XR symbology.
    /// Defaults to `false` in `.liveCockpit`.
    public var overlayInternetAdsbInXr: Bool = false {
        didSet {
            guard overlayInternetAdsbInXr != oldValue else { return }
            syncSuppressInternetAdsbInXr()
            publishXrRenderSnapshot()
        }
    }
    /// UserDefaults key persisting the horizontal XR boresight yaw trim offset (`degrees`).
    public static let boresightTrimYawDegDefaultsKey = "sokoly.flightdeck.xr.boresightTrimYawDeg"
    /// UserDefaults key persisting the vertical XR boresight pitch trim offset (`degrees`).
    public static let boresightTrimPitchDegDefaultsKey = "sokoly.flightdeck.xr.boresightTrimPitchDeg"
    /// UserDefaults key persisting the XR boresight roll trim offset (`degrees`).
    public static let boresightTrimRollDegDefaultsKey = "sokoly.flightdeck.xr.boresightTrimRollDeg"
    /// Maximum magnitude (`degrees`) allowed for manual XR optical boresight trim offsets.
    private static let maxBoresightTrimDeg: Float = 15.0

    /// Vision Pro optical see-through reference-frame alignment (`Cabin Windshield` vs. `Gravity Horizon`).
    public var xrReferenceFrameMode: XrReferenceFrameMode = .cabinWindshield {
        didSet {
            guard xrReferenceFrameMode != oldValue else { return }
            publishXrRenderSnapshot()
        }
    }
    /// Calibrated 3-DoF cockpit boresight (`qArkitFromCabin`, including persisted trim offsets).
    public var cockpitBoresightQuat: simd_quatf = simd_quatf(ix: 0, iy: 0, iz: 0, r: 1) {
        didSet {
            guard !isUpdatingBoresight else { return }
            let normalized = Self.safeNormalizedQuat(cockpitBoresightQuat)
            if simd_length(normalized.vector - cockpitBoresightQuat.vector) > 1e-5 {
                isUpdatingBoresight = true
                cockpitBoresightQuat = normalized
                isUpdatingBoresight = false
            }
            baseBoresightQuat = Self.safeNormalizedQuat(cockpitBoresightQuat * boresightTrimQuat().inverse)
        }
    }
    /// Persisted yaw trim offset (`degrees`) composed on top of the aligned XR boresight.
    public var boresightTrimYawDeg: Float = 0.0
    /// Persisted pitch trim offset (`degrees`) composed on top of the aligned XR boresight.
    public var boresightTrimPitchDeg: Float = 0.0
    /// Persisted roll trim offset (`degrees`) composed on top of the aligned XR boresight.
    public var boresightTrimRollDeg: Float = 0.0
    /// Backwards-compatible horizontal yaw angle (`radians`) derived from ``cockpitBoresightQuat``.
    public var cockpitBoresightYawRad: Float {
        get {
            let forward = cockpitBoresightQuat.act(SIMD3<Float>(0, 0, -1))
            return atan2(forward.x, -forward.z)
        }
        set {
            guard newValue.isFinite else { return }
            baseBoresightQuat = simd_quatf(angle: -newValue, axis: SIMD3<Float>(0, 1, 0))
            recomputeCockpitBoresightQuat()
        }
    }
    /// Latest raw headset transform (`originFromHead`) in `ImmersiveSpace` coordinates.
    public var rawHeadTransform: simd_float4x4? {
        didSet {
            if let m = rawHeadTransform {
                let forward = simd_normalize(SIMD3<Float>(-m.columns.2.x, -m.columns.2.y, -m.columns.2.z))
                if forward.x.isFinite, forward.z.isFinite {
                    rawHeadYawRad = atan2(forward.x, -forward.z)
                }
            }
        }
    }
    /// Latest raw headset yaw (`radians`) in `ImmersiveSpace` coordinates before subtracting `cockpitBoresightYawRad`.
    public var rawHeadYawRad: Float = 0.0
    @ObservationIgnored var baseBoresightQuat: simd_quatf = simd_quatf(ix: 0, iy: 0, iz: 0, r: 1)
    @ObservationIgnored var isUpdatingBoresight: Bool = false
    /// Live onboard `CMMotionManager` (`60 Hz` gyro + specific force), `CMAltimeter` pressure altitude, and `CLLocationManager` fallback bridge.
    @ObservationIgnored public let deviceSensors = DeviceSensorBridge()

    /// Latest decoded `FDKF` frame snapshot (throttled to ~15 Hz for SwiftUI readouts).
    public private(set) var latestFrame: FlightDeckFrame?
    /// Deduplicated airborne flag (`groundVectorValid && groundSpeedKt > 40 kt`), updated only on
    /// state transitions so root SwiftUI views do not subscribe to 15 Hz `latestFrame` ticks.
    public private(set) var isOwnshipAirborne: Bool = false
    /// Unthrottled latest frame snapshot used by the `60-120 Hz` Metal & SVS overlay render loop.
    @ObservationIgnored public private(set) var liveRenderFrame: FlightDeckFrame?
    /// Whether live external panel, GDL-90, or simulator telemetry is actively streaming.
    public var isLiveTelemetryActive: Bool {
        (sourceMode == .connextLiveTcp || sourceMode == .gdl90LiveUdp)
            && (isConnextConnected || isGarminAccessoryConnected || sessionHandle.hasRecentLiveUdpPacket(windowSec: 5.0))
    }
    /// Active KML / GPX preview state and track polyline.
    public private(set) var kmlPlayback: TrackPlaybackState = TrackPlaybackState()
    /// Authoritative state-machine model for the active Flight Plan (`FPL`).
    public internal(set) var flightPlanState: FlightPlanState = FlightPlanState() {
        didSet {
            guard connextDevLogger.isEnabled, oldValue.routeRevision != flightPlanState.routeRevision else { return }
            connextDevLogger.state.route_revision = flightPlanState.routeRevision
            connextDevLogger.state.route_cause = recordingRouteCause
            connextDevLogger.recordState()
        }
    }
    @ObservationIgnored var recordingRouteCause = "local"
    /// Active EFB / GCS flight plan waypoints (`FPL`), kept in lock-step with `flightPlanState`.
    public var flightPlanWaypoints: [FlightPlanWaypoint] = [] {
        didSet {
            if recordingRouteCause == "local", oldValue != flightPlanWaypoints { panelPlanEdited() }
        }
    }
    /// Index of the active Direct-To / next waypoint in `flightPlanWaypoints`.
    public var activeWaypointIndex: Int = 0
    /// Counts the pilot's route edits that the map has something to show for.
    public internal(set) var routeEditRevision: UInt64 = 0
    @ObservationIgnored internal var unshownRouteEdit: UnshownRouteEdit?
    /// Monotonic structural route revision incremented on every `flightPlanState` transition.
    public var routeRevision: UInt64 { flightPlanState.routeRevision }
    /// Selected destination runway designator (`"22"`, `"04"`, `"18L"`).
    public var destinationRunway: String?
    /// Planned cruise true airspeed (`KTAS`) used for `ETE`/`FUEL` when live `GS` is below `25 kt`.
    public var plannedCruiseKtas: Double = 125.0
    /// Planned aircraft fuel burn (`US gal/hr`) used for `FUEL` estimates on Earth.
    public var plannedFuelFlowGph: Double = 9.5
    /// Planned cruise altitude (`feet`) used for NavLog & EFB flight planning (note: Connext `FPN/RI` omits altitude).
    public var plannedCruiseAltitudeFt: Int = 5_500
    /// Pilot-managed aircraft fleet for EFB flight planning & Flight Service briefings.
    public var aircraftFleet: [UserAircraftProfile] = []
    /// Currently selected aircraft profile ID for planning and briefings.
    public var selectedAircraftId: UUID?
    /// Canonical user-bound Pilot Profile persisted in Rust `JsonDirStore` (H-01).
    public internal(set) var pilotProfile: PilotProfile = PilotProfile(userId: "local-draft-user")
    /// Canonical user-bound aircraft fleet persisted in Rust `JsonDirStore` (A-02, A-03, H-04).
    public internal(set) var userVehicles: [UserVehicle] = []
    /// Canonical user-bound ICAO flight plans persisted in Rust `JsonDirStore` (Groups A-I).
    public internal(set) var flightPlanRecords: [FlightPlanRecord] = []
    /// Pre-computed Flight Plan List ViewModel projection from Rust `icao-fpl` (F-01..F-04).
    public internal(set) var flightPlanListView: FlightPlanListView = FlightPlanListView(items: [])
    /// Single authoritative `FlightPlanRecord` driving the active Earth route, standby slot, alternates, and ICAO form.
    public internal(set) var authoritativePlanRecord: FlightPlanRecord?
    /// ID of the `FlightPlanRecord` currently bound to the active Earth route (`nil` when unbound).
    public var activeFlightPlanRecordId: String?
    /// Pure compiled multi-slot projection derived from `authoritativePlanRecord`.
    public internal(set) var compiledFlightPlan: CompiledFlightPlan?
    /// Active editing slot selected inside the unified flight-plan drawer.
    public var activeFplEditingSlot: PlanSlotId = .active
    /// Derived preview waypoints for the active record's `standby` slot.
    public var standbyPreviewWaypoints: [FlightPlanWaypoint] = []
    /// Toggle for overlaying `compiledFlightPlan.standby` on the moving map.
    public var showStandbyOnMap: Bool = true
    /// Toggle for overlaying `compiledFlightPlan.alternate1` and `.alternate2` on the moving map.
    public var showAlternatesOnMap: Bool = true
    /// Alias kept for callers checking standby map preview visibility.
    public var isPreviewingStandbySlot: Bool {
        get { showStandbyOnMap }
        set { showStandbyOnMap = newValue }
    }
    /// Unified Earth undo/redo history stacks over `FlightPlanRecord`.
    @ObservationIgnored internal var authoritativeUndoStack: [FlightPlanRecord] = []
    @ObservationIgnored internal var authoritativeRedoStack: [FlightPlanRecord] = []
    /// Re-entrancy guard preventing `commitAuthoritativePlan` from recursing through `applyFlightPlanAction`.
    @ObservationIgnored internal var isApplyingAuthoritativeCommit: Bool = false

    /// The open plan. Without one, the saved plan between the ends of the route on the map.
    public var activeFlightPlanRecord: FlightPlanRecord? {
        if let auth = authoritativePlanRecord {
            return auth
        }
        if let id = activeFlightPlanRecordId,
           let match = flightPlanRecords.first(where: { $0.id == id }) {
            return match
        }
        return savedPlanBetweenRouteEnds()
    }
    /// Root filesystem directory for per-user Rust `JsonDirStore` persistence.
    @ObservationIgnored public let fplStoreBaseDir: String
    @ObservationIgnored let startingPlan: StartingPlan
    /// Test hook overriding live OIDC `authSessionGate` in deterministic unit tests.
    @ObservationIgnored public var filingAuthGateOverride: AuthSessionGate?
    /// Relay URL, pilot `webUserName`, and Flight Service briefing defaults.
    public var briefingSettings: BriefingRelaySettings = BriefingRelaySettings()
    /// Most recently fetched route or area Leidos briefing bundle (`PDF` + structured hazards).
    public var activeBriefing: LeidosBriefingBundle? {
        didSet {
            if activeBriefing?.id != oldValue?.id {
                isBriefingBarDismissed = false
            }
        }
    }
    /// True when the pilot dismissed the floating briefing result bar for the current `activeBriefing`.
    public var isBriefingBarDismissed: Bool = false
    /// Active contextual cockpit prompt (SAR overdue, VFR takeoff/landing, ATC amendment, unfiled edits, panel push).
    public var activeCockpitFplPrompt: CockpitFplPhasePrompt?
    /// Fingerprints of prompts explicitly dismissed by the pilot (cleared when state fingerprint changes).
    @ObservationIgnored internal var dismissedCockpitPromptFingerprints: Set<String> = []
    /// Tracks a recent airborne->ground transition while decelerating below 20 kt for VFR close prompting.
    @ObservationIgnored internal var pendingLandingVfrClose: Bool = false
    /// Periodic background Flight Service sync loop handle.
    @ObservationIgnored internal var flightPlanBackgroundSyncTask: Task<Void, Never>?
    /// Last active route summary already surfaced to a connected Garmin Connext panel.
    @ObservationIgnored internal var lastPanelPromptedRouteSummary: String?
    /// Tracks an active Direct-To target UUID so off-route targets survive authoritative commits even without GPS origin.
    @ObservationIgnored internal var activeDirectToWaypointId: UUID?
    /// True while a briefing fetch against `leidos-relay` is in flight.
    public var isFetchingBriefing: Bool = false
    /// Where the SVS camera currently sits (set by the renderer, rounded to the label's precision).
    public internal(set) var svsViewpoint: SvsViewpoint?
    /// True while the official PDF for `activeBriefing` is still downloading (the map is already drawn).
    public var isFetchingBriefingPdf: Bool = false
    /// Last PDF download error for `activeBriefing`; the structured briefing stays valid.
    public var briefingPdfErrorMessage: String?
    /// Last briefing fetch or validation error surfaced to the pilot.
    public var briefingErrorMessage: String?
    /// True when Leidos rejected a retained briefing because the pilot hasn't authorized our Vendor ID on 1800wxbrief.
    public var briefingNeedsLeidosVendorAuth: Bool = false
    /// Master toggle for rendering TFRs & special security airspace independently of route briefing clutter.
    public var tfrOverlayVisible: Bool = true
    /// Current `CockpitFeed` operating role (`.off`, `.emitting` on iOS, `.receiving` on visionOS).
    public var cockpitFeedRole: CockpitFeedRole = .off
    /// Latest decoded `CockpitFeed` link status (source label, packet rate Hz, latency ms, rejections).
    public var cockpitFeedSummary: CockpitFeedSummary = .empty
    /// Count of active peer-to-peer Vision Pro / direct UDP receivers connected to the emitter.
    public var cockpitFeedPeerCount: Int = 0
    /// Pilot toggle enabling automatic encrypted `CockpitFeed` streaming to Vision Pro on iPhone/iPad.
    public var cockpitFeedStreamEnabled: Bool = true
    /// `UserDefaults` key storing the `CockpitFeed` emitter toggle.
    public static let cockpitFeedEnabledDefaultsKey = "sokoly.efb.cockpitFeed.enabled.v1"
    var cachedNoticeOverlay: NoticeTfrOverlay?
    @ObservationIgnored var lastFisBRevision: UInt64 = 0
    var cachedNoticeStatus: NoticeStatusSummary?
    /// Counts every answer about notices, also one that only confirms what is here.
    public internal(set) var noticeAnswerRevision: UInt64 = 0
    var inspectedNoticeFacility: String?
    @ObservationIgnored var immediateNoticeSyncTask: Task<Void, Never>?
    @ObservationIgnored var noticesOnline: Bool = false
    /// Triggers an update of open inspector rows and selected notices when the painted feed changes.
    public internal(set) var graphicTfrRevision: UInt64 = 0
    /// Unified FAA TFR + NMS freshness status for the iPad layer controls.
    public internal(set) var graphicTfrStatus = "Checking for flight restrictions"
    /// True when cloud `doc-sync` holds encrypted data under a key not present on this device.
    public internal(set) var docSyncNeedsKeyImport: Bool = false
    /// Public 8-byte hex `key_id` fingerprint advertised by the cloud when import is required.
    public internal(set) var docSyncRemoteKeyId: String?
    /// Concise user-facing cloud sync status rendered on the Account page.
    public internal(set) var docSyncUiState: DocSyncUiState = .signedOut
    @ObservationIgnored var docSyncDebounceTask: Task<Void, Never>?
    @ObservationIgnored var isDocSyncCycleInFlight: Bool = false
    @ObservationIgnored var docSyncNeedsTrailingRun: Bool = false
    @ObservationIgnored var docSyncLoadedUserId: String?
    @ObservationIgnored var docSyncLoadedKeyData: Data?
    @ObservationIgnored var oidcSessionObserver: DocSyncObserverToken?
    /// Master toggle for rendering Leidos briefing NOTAMs, UAS areas, and obstacles on the live moving map.
    public var briefingOverlayVisible: Bool = true
    /// Hazard category groups visible on both the side panel and MapLibre overlay.
    public var briefingVisibleCategories: Set<BriefingFilterGroup> = Set(BriefingFilterGroup.allCases)
    /// Panel filter chips (design-briefing-map §5.3); filters the panel and the map alike.
    public var briefingItemFilters: Set<BriefingItemFilter> = Set(BriefingItemFilter.allCases)
    /// Briefing item selected in the panel; highlighted on the map.
    public internal(set) var briefingSelectedItemId: String?
    /// In-cluster sub-item pulsed on the map without moving a North-Up overview camera.
    public var briefingSubSelectedItemId: String?
    /// Device checks only (`--runway-closures-any-time`): draw runway closures whatever their time.
    public var briefingShowAllRunwayClosures = false
    /// Monotonic revision bumped when `activeBriefing`, `briefingOverlayVisible`, or filters change.
    public var briefingOverlayRevision: UInt64 = 1
    /// Grounded guided tour generated by AI/Rust for `activeBriefing`.
    public var activeBriefingTour: BriefingFlightTour?
    /// Route-projected items with surveyed runway anchors and deterministic factual badges.
    public var briefingProjectedItems: [BriefingProjectedItem] = []
    /// Model-agnostic short-key prompt & Draft 2020-12 JSON Schema bundle prepared in Rust.
    public var briefingPromptBundle: BriefingPlanPromptBundle?
    /// Active stop index within `activeBriefingTour`.
    public var briefingTourStopIndex: Int = 0
    /// Whether the bottom guided tour strip is expanded on Map view.
    public var isBriefingTourExpanded: Bool = false
    /// Whether `Auto` timed tour cruise is playing.
    public var isBriefingTourAutoPlaying: Bool = false
    /// Whether `AVSpeechSynthesizer` English narration is enabled for tour stops.
    public var isBriefingTourSpeechEnabled: Bool = false
    /// True while an on-device or external LLM is refining the tour stops.
    public var isGeneratingBriefingTour: Bool = false
    /// Q&A message history with the interactive Briefing Copilot.
    public var briefingAssistantMessages: [BriefingAssistantMessage] = []
    /// True while the Briefing Copilot is answering a pilot question.
    public var isBriefingAssistantThinking: Bool = false
    /// Optional external/local OpenAI-compatible LLM endpoint configuration.
    public var briefingExternalLLMConfig: BriefingExternalLLMConfig = BriefingExternalLLMStore().load()
    /// Currently loaded departure (`SID`) selection, if any.
    public var activeDepartureProcedure: LoadedProcedureSelection?
    /// Currently loaded arrival (`STAR`) selection, if any.
    public var activeArrivalProcedure: LoadedProcedureSelection?
    /// Currently loaded instrument approach selection, if any (`VTF` or `IAF/Feeder`).
    public var activeApproachProcedure: LoadedProcedureSelection?
    /// Live pre-commit procedure preview rendered on the map & vertical profile strip.
    public var procedurePreview: ProcedurePreviewState? {
        didSet {
            if procedurePreview != oldValue {
                routeOverlayRevision &+= 1
            }
        }
    }
    /// Inbound leg the pilot is setting up to cross a point on a bearing.
    public internal(set) var crossingPreview: CrossBearingLeg? {
        didSet { routeOverlayRevision &+= 1 }
    }
    /// Guidance to the next time on target, and the state of every timed point of the route.
    public internal(set) var timeOnTarget: TimeOnTargetSolution = .none
    /// The last crossing of a timed point since the pilot chose the active leg.
    @ObservationIgnored internal var totCrossing: TimeOnTargetCrossing?
    @ObservationIgnored internal var lastTimeOnTargetMediaTime: CFTimeInterval = 0
    @ObservationIgnored internal var coordinateOptionsCache: [CoordinateKey: [CoordinateOption]] = [:]
    /// Selected vertical guidance mode (`ILS / LPV (GS)` vs `LOC / LNAV (Step-down)`).
    public var approachGuidanceMode: ApproachVerticalGuidanceMode = .precisionGlideslope {
        didSet {
            if approachGuidanceMode != oldValue {
                routeOverlayRevision &+= 1
            }
        }
    }
    /// Whether the 3D elevated approach corridor (`fill-extrusion` + `line-elevation`) is rendered on Earth.
    public var show3dApproachCorridor: Bool = true {
        didSet {
            if show3dApproachCorridor != oldValue {
                routeOverlayRevision &+= 1
            }
        }
    }
    /// Latest DEM terrain elevation profile (`distanceNm`, `elevationFt`) sampled along the active corridor.
    public var verticalProfileTerrainSamples: [VerticalProfileTerrainSample] = []
    /// Waypoint identifier currently focused from the vertical profile strip.
    public var highlightedProfileWaypointIdent: String?
    /// Garmin Connext `FPN/RI` transfer encoding mode (`Fixes Only` vs. `GFP Procedures`).
    public var panelTransferMode: PanelFlightPlanTransferMode = .enrouteFixesOnly
    /// Multi-provider terminal procedure & chart service registry (`FAA AeroNav` active + `Jeppesen`/`Lido`/`EUROCONTROL`/`Navigraph` stubs).
    public var chartProviders: ChartProviderRegistry = ChartProviderRegistry()
    /// Active georeferenced procedure plate draped onto the 2D/3D moving map (`nil` when none pinned).
    public var pinnedMapPlate: PinnedMapPlate? {
        didSet {
            if pinnedMapPlate != oldValue {
                syncPinnedPlateQuadToSsi()
            }
        }
    }
    /// Whether `pinnedMapPlate` is currently visible on the moving map.
    public var pinnedPlateVisible: Bool = true {
        didSet {
            guard pinnedPlateVisible != oldValue else { return }
            plateOverlayRevision &+= 1
        }
    }
    /// Opacity (`0.25...1.0`) of `pinnedMapPlate` on the moving map.
    public var pinnedPlateOpacity: Double = 0.84 {
        didSet {
            let clamped = min(max(pinnedPlateOpacity, 0.25), 1.0)
            if clamped != pinnedPlateOpacity {
                pinnedPlateOpacity = clamped
                return
            }
            guard abs(pinnedPlateOpacity - oldValue) > 0.001 else { return }
            plateOverlayRevision &+= 1
        }
    }
    /// Whether `pinnedMapPlate` renders in dark-cockpit color-inverted mode on the moving map.
    public var pinnedPlateInverted: Bool = false {
        didSet {
            guard !suppressPlateInvertRefresh, pinnedPlateInverted != oldValue else { return }
            refreshPinnedPlateForColorMode()
        }
    }
    /// Why the last `pinPlateToMap` placed no chart, `nil` when it did.
    public internal(set) var platePinProblem: PlatePinProblem?
    @ObservationIgnored internal var suppressPlateInvertRefresh: Bool = false
    /// `Sokoly-App`-aligned receiver family & GCS control-lease state.
    public var gcsState: GcsControlState = GcsControlState()
    /// Offline aeronautical chart, 3D airspace, and NASR cycle store (`v99n62` + `Flightbag`).
    public let dataPackStore: AeroDataPackStore
    @ObservationIgnored let fleetStore: AircraftFleetStore
    @ObservationIgnored let briefingSettingsStore: BriefingSettingsStore
    @ObservationIgnored let routeSnapshotStore: RouteSnapshotStore
    /// Monotonic revision bumped when typed `FPL` waypoints, active leg, or KML route polylines change.
    public private(set) var routeOverlayRevision: UInt64 = 1
    /// Monotonic revision bumped when airport runway geometry, destination runway, or celestial body changes.
    public private(set) var runwayOverlayRevision: UInt64 = 1
    /// Monotonic revision bumped when `pinnedMapPlate`, its visibility, or its opacity changes.
    public private(set) var plateOverlayRevision: UInt64 = 1
    /// Monotonic revision bumped when fused `world-surveillance` traffic targets change.
    public private(set) var trafficOverlayRevision: UInt64 = 1
    /// Undo/Redo history stacks for flight-plan edits (`Ctrl-Z` / `Cmd-Z`).
    public internal(set) var flightPlanUndoStack: [FlightPlanUndoSnapshot] = []
    public internal(set) var flightPlanRedoStack: [FlightPlanUndoSnapshot] = []
    @ObservationIgnored internal var isApplyingFlightPlanUndoRedo: Bool = false

    public var canUndoFlightPlan: Bool {
        if primaryBody == .earth, !authoritativeUndoStack.isEmpty {
            return true
        }
        return !flightPlanUndoStack.isEmpty
    }

    public var canRedoFlightPlan: Bool {
        if primaryBody == .earth, !authoritativeRedoStack.isEmpty {
            return true
        }
        return !flightPlanRedoStack.isEmpty
    }

    /// Primary celestial body (`Earth`, `Moon`, `Mars`) without duplicating vertical datums.
    public var primaryBody: PrimaryCelestialBody {
        celestialBody.primaryBody
    }

    /// Active vertical height datum when `primaryBody == .earth`.
    public var earthVerticalDatum: EarthVerticalDatum {
        celestialBody.earthVerticalDatum
    }

    /// Whether an AirDrop / Open-In KML or GPX track preview is currently active.
    public var isPreviewingTrack: Bool {
        sourceMode == .kmlReplay && kmlPlayback.hasTrack
    }

    /// Verified `Indicate` bitmap font atlas shared across all 2D displays.
    public let glyphAtlas: InstrumentGlyphAtlas
    /// Alias exposing the verified Rust `PANEL_GLYPHS` atlas for the visionOS Metal Pass 3 renderer.
    public var instrumentGlyphAtlas: InstrumentGlyphAtlas { glyphAtlas }
    /// Lock-protected mailbox providing the latest ``XrRenderInputSnapshot`` to the 90 Hz render thread.
    @ObservationIgnored public let xrRenderSnapshotBox = XrRenderSnapshotBox()
    /// Persistent `IndicateAppleDisplay` Primary Flight Display (`480 x 360`).
    public let pfdDisplay: PanelDisplay
    /// Persistent `IndicateAppleDisplay` Horizontal Situation Indicator (`480 x 360`).
    public let hsiDisplay: PanelDisplay
    /// Persistent `IndicateAppleDisplay` conformal 2D HUD (pure transparent overlay).
    public let hudDisplay: PanelDisplay
    /// Persistent `IndicateAppleDisplay` 2D HWD peripheral/glance overlay (`1200 x 600`, pure transparent).
    public let hwdOverlayDisplay: PanelDisplay
    /// Persistent `IndicateAppleDisplay` 3D Volumetric Terrain display (`terrain-volume`).
    public let terrainVolumeDisplay: VolumeDisplay

    @ObservationIgnored let sessionHandle: FfiSessionHandle
    /// Wind, weather, terrain and fuel for the planned routes.
    @ObservationIgnored public internal(set) var planning: FlightPlanningModel
    /// Time en route that was calculated rather than entered, and the plan it is in.
    @ObservationIgnored var estimatedTimeEnRoute: (planId: String, time: DurationHm)?
    /// Weather radar on the map.
    public let radar: WeatherRadarModel
    /// Airport reports and advisories for the map.
    public let mapReports = MapReports()
    @ObservationIgnored private let mailbox = SceneMailbox()
    @ObservationIgnored private var frameGeneration: UInt32 = 0
    @ObservationIgnored private var lastHudFovRad: Float = -1.0
    @ObservationIgnored var lastAirportRouteSignature: String = ""
    @ObservationIgnored var mapReferenceLatitudeDeg: Double = 40.6925
    @ObservationIgnored var mapReferenceLongitudeDeg: Double = -74.1687
    @ObservationIgnored var pendingPanelImportBaselineRx: UInt64?
    @ObservationIgnored var pendingPanelImportDeadlineMediaTime: CFTimeInterval = 0
    @ObservationIgnored var pendingPanelImportRetriedPoll: Bool = false
    var panelTransfer = PanelTransferState()
    var panelComparison: PanelRouteComparison?
    @ObservationIgnored var panelWaitTask: Task<Void, Never>?
    @ObservationIgnored var panelFlightEnd: UInt64 = 0
    @ObservationIgnored var lastPanelSyncRx: UInt64?
    @ObservationIgnored nonisolated(unsafe) var pendingPanelSendFollowUpPollTask: Task<Void, Never>?
    @ObservationIgnored private var lastTrafficSignature: Int = -1
    @ObservationIgnored private var lastPanelStatusPollMs: UInt64 = 0
    @ObservationIgnored private var lastConnextTickMs: UInt64 = 0
    @ObservationIgnored private var lastUiFramePublishMediaTime: CFTimeInterval = -100.0
    @ObservationIgnored internal var syncedNavdataPackPath: String?
    @ObservationIgnored internal var syncedNavdataEffectiveDate: String?
    @ObservationIgnored internal var syncedAirspacePmTilesPath: String?
    @ObservationIgnored var briefingPdfTask: Task<Void, Never>?
    /// Inputs to download the active briefing's PDF again (`retryBriefingPdf`).
    @ObservationIgnored var briefingPdfRetry: (plan: LeidosBriefingClient.BriefingRequestPlan, bundleId: UUID)?
    /// Bumped by every briefing request and by Clear; a response from an older one is dropped.
    @ObservationIgnored var briefingFetchGeneration: UInt64 = 0
    @ObservationIgnored var briefingTourTask: Task<Void, Never>?
    @ObservationIgnored let externalBriefingStore = BriefingExternalLLMStore()
    @ObservationIgnored nonisolated(unsafe) var demoSurveillanceTask: Task<Void, Never>?
    @ObservationIgnored nonisolated(unsafe) var connextClient: ConnextTcpClient?
    @ObservationIgnored nonisolated(unsafe) var gdl90Listener: Gdl90UdpListener?
    @ObservationIgnored nonisolated(unsafe) var xplaneUdpListener: XPlaneForeFlightUdpListener?
    @ObservationIgnored nonisolated(unsafe) var garminAccessoryClient: GarminAccessoryClient?
    @ObservationIgnored nonisolated(unsafe) var internetAdsbPoller: InternetAdsbPoller?
    @ObservationIgnored nonisolated(unsafe) var simulatorBeaconReceiver: SimulatorBeaconReceiver?
    @ObservationIgnored nonisolated(unsafe) var foreflightPresenceBroadcaster: ForeFlightPresenceBroadcaster?
    @ObservationIgnored nonisolated(unsafe) var cockpitFeedEmitter: CockpitFeedUdpEmitter?
    @ObservationIgnored nonisolated(unsafe) var cockpitFeedListener: CockpitFeedUdpListener?
    @ObservationIgnored var cockpitFeedHeartbeatTask: Task<Void, Never>?
    @ObservationIgnored var simulatorPairingClient = SimulatorPairingClient()
    @ObservationIgnored var simulatorPairingTask: Task<Void, Never>?
    /// The end of the panel link that `simulatorPairing` is about.
    @ObservationIgnored var simulatorPairingLink: String?
    @ObservationIgnored var userManuallyDisconnectedSimulator: Bool = false
    @ObservationIgnored var isConnextConnecting: Bool = false
    @ObservationIgnored var lastAutoConnectAttemptMediaTime: CFTimeInterval = -100.0
    @ObservationIgnored var lastAutoConnectEndpoint: String = ""
    @ObservationIgnored var lastDiscoveryPruneMediaTime: CFTimeInterval = -100.0
    @ObservationIgnored var lastConnextStatusRefreshMediaTime: CFTimeInterval = -100.0

    /// Creates a controller explicitly bound to `body` (no implicit Earth or `WGS-84` default).
    public init(
        body: CelestialBody,
        dataPackStore: AeroDataPackStore? = nil,
        fleetStore: AircraftFleetStore = AircraftFleetStore(),
        briefingSettingsStore: BriefingSettingsStore = BriefingSettingsStore(),
        routeSnapshotStore: RouteSnapshotStore = RouteSnapshotStore(),
        fplStoreBaseDir: String? = nil,
        startingPlan: StartingPlan = .example
    ) {
        UserDefaults.standard.removeObject(forKey: "com.sokolysystems.flightdeck.panelWaypointMetadataCache.v1")
        let logger = ConnextDevWireLogger()
        connextDevLogger = logger
        connextGroundProbe = ConnextDevGroundProbeRunner(logger: logger)
        let sessionPtr = flightdeck_session_new_on(body.rawValue)
        let handle = FfiSessionHandle(ptr: sessionPtr)
        self.sessionHandle = handle
        self.planning = FlightPlanningModel(session: handle)
        self.radar = WeatherRadarModel()
        self.celestialBody = body
        self.bodyParameters = Self.queryBodyParameters(handle: handle, fallback: body)
        let resolvedPackStore = dataPackStore ?? AeroDataPackStore()
        self.dataPackStore = resolvedPackStore
        self.fleetStore = fleetStore
        self.briefingSettingsStore = briefingSettingsStore
        self.routeSnapshotStore = routeSnapshotStore
        self.fplStoreBaseDir = fplStoreBaseDir ?? resolvedPackStore.fplSubdirectoryPath
        self.startingPlan = startingPlan

        let loadedFleet = fleetStore.load()
        self.aircraftFleet = loadedFleet
        if let defaultAc = loadedFleet.first(where: { $0.isDefault }) ?? loadedFleet.first {
            self.selectedAircraftId = defaultAc.id
            self.plannedCruiseKtas = defaultAc.cruiseKtas
            self.plannedFuelFlowGph = defaultAc.fuelFlowGph
            self.plannedCruiseAltitudeFt = defaultAc.defaultCruiseAltitudeFt
        } else {
            self.selectedAircraftId = nil
        }
        self.briefingSettings = briefingSettingsStore.loadSettings()

        let pack = Self.loadVerifiedGlyphPack()
        let atlas = InstrumentGlyphAtlas(pack: pack)
        self.glyphAtlas = atlas

        let box = self.mailbox
        let panelSize = CGSize(width: 480, height: 360)
        // The range of `Indicate`'s `HUD_SCREEN_DESCRIPTOR`.
        let hudMinSize = CGSize(width: 390, height: 390)
        let hudMaxSize = CGSize(width: 2560, height: 1600)
        let hwdSize = CGSize(width: 1200, height: 600)

        let pfdReq = PanelRequirements(
            id: "flightdeck.pfd",
            title: "Primary Flight Display",
            criticalLayers: [],
            frameMin: panelSize,
            frameMax: panelSize,
            canonicalFrame: panelSize,
            preferredFramesPerSecond: 30
        )
        let hsiReq = PanelRequirements(
            id: "flightdeck.hsi",
            title: "Horizontal Situation Indicator",
            criticalLayers: [],
            frameMin: panelSize,
            frameMax: panelSize,
            canonicalFrame: panelSize,
            preferredFramesPerSecond: 30
        )
        let hudReq = PanelRequirements(
            id: "flightdeck.hud",
            title: "Conformal HUD",
            criticalLayers: [],
            frameMin: hudMinSize,
            frameMax: hudMaxSize,
            canonicalFrame: HudRegistration.designFrame,
            preferredFramesPerSecond: 60
        )
        let hwdReq = PanelRequirements(
            id: "flightdeck.hwd",
            title: "HWD Glance Symbology",
            criticalLayers: [],
            frameMin: hwdSize,
            frameMax: hwdSize,
            canonicalFrame: hwdSize,
            preferredFramesPerSecond: 60
        )
        let volReq = VolumeRequirements(
            id: "flightdeck.terrain.volume",
            title: "3D Terrain Situation Volume",
            requiredBands: [],
            extentMin: Extent3D(widthMeters: 0.20, heightMeters: 0.14, depthMeters: 0.20),
            extentMax: Extent3D(widthMeters: 1.20, heightMeters: 0.90, depthMeters: 1.20),
            canonicalExtent: Extent3D(widthMeters: 0.42, heightMeters: 0.28, depthMeters: 0.42),
            underlay: .volumetricTerrain3D,
            preferredFramesPerSecond: 30
        )

        let nowMs = CACurrentMediaTime() * 1000.0
        self.pfdDisplay = PanelDisplay(
            requirements: pfdReq,
            producer: ClosureSceneProducer { _ in box.pfdFrame() },
            atlas: atlas,
            background: CGColor(red: 0.04, green: 0.06, blue: 0.09, alpha: 0.94),
            nowMs: nowMs
        )
        self.hsiDisplay = PanelDisplay(
            requirements: hsiReq,
            producer: ClosureSceneProducer { _ in box.hsiFrame() },
            atlas: atlas,
            background: CGColor(red: 0.04, green: 0.06, blue: 0.09, alpha: 0.94),
            nowMs: nowMs
        )
        // Without a background, the view ahead shows through.
        self.hudDisplay = PanelDisplay(
            requirements: hudReq,
            producer: ClosureSceneProducer { designFrame in
                handle.emitHudFrame(designFrame: designFrame, fallback: box.hudFrame())
            },
            atlas: atlas,
            background: nil,
            nowMs: nowMs
        )
        self.hwdOverlayDisplay = PanelDisplay(
            requirements: hwdReq,
            producer: ClosureSceneProducer { _ in box.hwdOverlayFrame() },
            atlas: atlas,
            background: nil,
            nowMs: nowMs
        )
        self.terrainVolumeDisplay = VolumeDisplay(
            requirements: volReq,
            producer: ClosureVolumeProducer { _, _ in box.terrainVolumeFrame() },
            nowMs: nowMs
        )

        let initMode = sourceMode.rawValue
        let initCrown = crownTurn
        let initFusionMode = attitudeFusionMode.rawValue
        let initAllowGnss = allowDeviceGnssFallback
        loadPersistedBoresightTrim()
        _ = handle.withSession { session in
            flightdeck_session_set_source_mode(session, initMode)
            flightdeck_session_set_crown_turn(session, initCrown)
            flightdeck_session_set_attitude_fusion_mode(session, initFusionMode)
            flightdeck_session_set_allow_device_gnss(session, initAllowGnss)
        }
        setupTransports()
        #if os(visionOS)
        syncXrModeTransports(for: xrOperatingMode)
        syncSuppressInternetAdsbInXr()
        #endif
        syncNavdataPackToRust()
        openNoticeCacheStore()
        openUserStore()
        reloadUserFilingStore(allowLegacyFleetMigration: true)
        oidcSessionObserver = DocSyncObserverToken(
            NotificationCenter.default.addObserver(
                forName: .oidcSessionDidChange,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.handleOidcSessionChanged()
                }
            }
        )
        planning.onActiveEvaluation = { [weak self] in self?.adoptPlannedTimeEnRoute(seconds: $0.log.eteS) }
        if body.isEarthWgs84 { openStartingPlan() }
        if let savedFeed = UserDefaults.standard.object(forKey: Self.cockpitFeedEnabledDefaultsKey) as? Bool {
            cockpitFeedStreamEnabled = savedFeed
        } else {
            cockpitFeedStreamEnabled = true
        }
        configureCockpitFeedSession()
        #if os(iOS)
        if cockpitFeedStreamEnabled, !ProcessInfo.processInfo.arguments.contains("--offline") {
            startCockpitFeedEmitter()
        }
        #endif
        _ = stepFrame(nowMs: UInt64(max(nowMs, 0)))
    }

    deinit {
        demoSurveillanceTask?.cancel()
        cockpitFeedHeartbeatTask?.cancel()
        cockpitFeedEmitter?.stop()
        cockpitFeedListener?.stop()
        connextClient?.disconnect()
        gdl90Listener?.stop()
        xplaneUdpListener?.stop()
        simulatorBeaconReceiver?.stop()
        foreflightPresenceBroadcaster?.stop()
        internetAdsbPoller?.stop()
    }

    /// Switches the primary celestial body (`Earth`, `Moon`, `Mars`), preserving Earth's active vertical datum.
    public func setPrimaryBody(_ primary: PrimaryCelestialBody) {
        let resolved = CelestialBody.resolve(primary: primary, earthVerticalDatum: earthVerticalDatum)
        setCelestialBody(resolved)
    }

    /// Switches Earth's vertical datum (`MSL` vs. `HAE`) while keeping `Earth (WGS-84)` active.
    public func setEarthVerticalDatum(_ datum: EarthVerticalDatum) {
        guard celestialBody.isEarthWgs84 else { return }
        setCelestialBody(CelestialBody.resolve(primary: .earth, earthVerticalDatum: datum))
    }

    /// Explicitly re-declares the active celestial body and vertical datum.
    public func setCelestialBody(_ body: CelestialBody) {
        guard body != celestialBody else { return }
        let wasEarth = celestialBody.isEarthWgs84
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let ok = sessionHandle.withSession { flightdeck_session_set_body($0, body.rawValue, nowMs) } ?? false
        guard ok else { return }
        celestialBody = body
        bodyParameters = Self.queryBodyParameters(handle: sessionHandle, fallback: body)
        _ = applyFlightPlanAction(.setBodyRadiusMeters(bodyParameters.renderRadiusMeters), recordUndo: false)
        if !body.isEarthWgs84 {
            clearPinnedMapPlate()
            clearFlightPlan()
        } else if !wasEarth && flightPlanWaypoints.isEmpty {
            openStartingPlan()
        } else {
            syncFlightPlanToSession()
        }
        routeOverlayRevision &+= 1
        runwayOverlayRevision &+= 1
        trafficOverlayRevision &+= 1
        if internetAdsbEnabled {
            setInternetAdsbEnabled(true)
        }
        resetDisplays()
        if sourceMode == .kmlReplay {
            refreshKmlTrackSummary()
            refreshKmlStatus()
        }
        _ = stepFrame(nowMs: nowMs)
        transportStatus = "\(body.badgeLabel) • \(body.geodesySummary)"
    }

    /// Updates the conformal HUD vertical field of view (`radians`) to match the inset viewport over the 3D scene.
    public func setHudFieldOfView(radians: Float) {
        guard radians.isFinite, abs(radians - lastHudFovRad) > 0.002 else { return }
        lastHudFovRad = radians
        _ = sessionHandle.withSession { flightdeck_session_set_hud_fov($0, radians) }
    }

    /// Synchronizes the exact outside-scene camera pose (`FPV` or `Chase`; `active: false` in `Globe` orbit)
    /// and optional onboard DEM sample (`m` above datum) so HUD horizon, velocity vector, and runway align 1:1.
    /// Publishes the SVS camera position; only changes at label precision update observers.
    public func publishSvsViewpoint(_ viewpoint: SvsViewpoint?) {
        let rounded = viewpoint?.displayRounded
        if rounded != svsViewpoint {
            svsViewpoint = rounded
        }
    }

    public func setCameraViewPose(
        active: Bool,
        latitudeDeg: Double = 0.0,
        longitudeDeg: Double = 0.0,
        altitudeDatumM: Double = 0.0,
        trueHeadingDeg: Double = 0.0,
        pitchDeg: Double = 0.0,
        rollDeg: Double = 0.0,
        demDatumM: Double? = nil
    ) {
        let hasDem = demDatumM?.isFinite == true
        let demVal = demDatumM ?? 0.0
        _ = sessionHandle.withSession { session in
            flightdeck_session_set_camera_view(
                session,
                active,
                latitudeDeg,
                longitudeDeg,
                altitudeDatumM,
                trueHeadingDeg,
                pitchDeg,
                rollDeg,
                hasDem,
                demVal
            )
        }
    }

    /// Sets the atomic FPV look offset (`yawDeg`, `pitchDeg`) when active in EFB SVS FPV mode so
    /// the HUD stays locked to the 3D scene camera without single-frame attitude/camera tearing.
    public func setFpvLookOffset(
        active: Bool,
        yawDeg: Double = 0.0,
        pitchDeg: Double = 0.0
    ) {
        _ = sessionHandle.withSession { session in
            flightdeck_session_set_fpv_look_offset(session, active, yawDeg, pitchDeg)
        }
    }

    /// Publishes the latest `@MainActor` controller state into ``xrRenderSnapshotBox`` for 90 Hz reads.
    public func publishXrRenderSnapshot(frameOverride: FlightDeckFrame? = nil) {
        let connected = isLiveTelemetryActive
            || (cockpitFeedRole == .receiving && cockpitFeedSummary.rxPackets > 0)
        xrRenderSnapshotBox.publish(
            XrRenderInputSnapshot(
                frame: frameOverride ?? liveRenderFrame ?? latestFrame,
                cockpitBoresightQuat: cockpitBoresightQuat,
                xrReferenceFrameMode: xrReferenceFrameMode,
                crownTurn: crownTurn,
                designatedTrackId: designatedTrackId,
                xrOperatingMode: xrOperatingMode,
                overlayInternetAdsbInXr: overlayInternetAdsbInXr,
                isConnected: connected,
                transportStatus: transportStatus
            )
        )
    }

    /// Reads the latest ``XrRenderInputSnapshot`` without blocking on `@MainActor`.
    nonisolated public func latestXrRenderSnapshot() -> XrRenderInputSnapshot? {
        xrRenderSnapshotBox.load()
    }

    /// Thread-safe 90 Hz frame step callable from the `CompositorServices` render thread.
    ///
    /// Optionally updates the session's cabin-relative `headPose`, renders a fresh `FDKF` snapshot
    /// under `FfiSessionHandle`'s lock, and updates ``xrRenderSnapshotBox`` in place without blocking
    /// on `@MainActor`.
    @discardableResult
    nonisolated public func stepXrFrame(
        nowMs: UInt64,
        headPose: PilotHeadPose? = nil
    ) -> FlightDeckFrame? {
        guard let decoded = sessionHandle.stepXrFrame(nowMs: nowMs, headPose: headPose) else {
            return nil
        }
        xrRenderSnapshotBox.updateFrame(decoded)
        return decoded
    }

    /// Builds an offline-first MapLibre v8 style JSON for the visionOS Pass 1 SVS & Pass 2 SSI renderers.
    ///
    /// Mirrors `EarthStyleBuilder.swift`'s working `AeroChartTileProxy` setup:
    /// Builds the Vision Pro XR MapLibre v8 Earth style JSON by delegating all basemap,
    /// Mapterhorn 512px Terrarium DEM, airport surface, and canonical Flightbag airspace layer
    /// generation directly to Rust (`flightdeck_map_xr_style_json`) so XR matches iPad 1:1.
    public func buildXrMapLibreStyleJson() -> String {
        let proxy = AeroChartTileProxy.shared
        proxy.startIfNeeded()
        let resolvedPacks = dataPackStore.resolvedPackSet()
        proxy.configureActivePacks(resolvedPacks)
        let terrainPaths = dataPackStore.installedTerrainPaths()
        if !terrainPaths.isEmpty {
            proxy.terrainTiles.configure(paths: terrainPaths)
        }
        let basemapPath = Bundle.main.path(forResource: "world_basemap", ofType: "pmtiles")
        let hasBundledBasemap = basemapPath.map { FileManager.default.fileExists(atPath: $0) } ?? false
        if let basemapPath, hasBundledBasemap {
            proxy.configureBasemapArchive(filePath: basemapPath)
        }
        let bundledFontsUrl = Bundle.main.resourceURL?.appendingPathComponent("fonts", isDirectory: true)
        let hasBundledFonts = bundledFontsUrl.map { FileManager.default.fileExists(atPath: $0.path) } ?? false
        if let bundledFontsUrl, hasBundledFonts {
            proxy.configureBundledFontsDirectory(bundledFontsUrl)
        }

        let hasBasemap = hasBundledBasemap
        var config: [String: Any] = [
            "name": "FlightDeckXR",
            "terrain_exaggeration": 1.0,
            "include_land_background": hasBasemap,
            "airspace_style": [
                "source_id": "airspace",
                "paper": false,
                "ifr_deemphasis": false,
                "high_altitude_sua_only": false,
                "include_labels": true,
                "class_g": false,
                "transition": false,
                "restricted": true,
                "military": true,
                "cap_enabled": false,
                "opacity_scale": 1.0,
            ],
        ]
        if let glyphsUrl = hasBundledFonts ? proxy.glyphsTemplateUrl() : nil {
            config["glyphs_url"] = glyphsUrl
        }
        let hasLocalTerrain = !terrainPaths.isEmpty || !proxy.terrainTiles.isEmpty
        if (hasLocalTerrain || proxy.isNetworkReachable),
           let template = proxy.terrainTileTemplateUrl() {
            let maxZoom = min(12, max(proxy.terrainMaxZoom(), 0))
            config["terrain"] = [
                "url": template,
                "is_tile_template": true,
                "min_zoom": 0,
                "max_zoom": maxZoom,
            ]
        }
        if hasBasemap {
            let omtMaxZoom = proxy.isNetworkReachable
                ? 12
                : max(proxy.maxAvailableOfflineBasemapZoom(), 5)
            if let offlineBasemapUrl = proxy.basemapTileTemplateUrl() {
                config["basemap"] = [
                    "url": offlineBasemapUrl,
                    "is_tile_template": true,
                    "min_zoom": 0,
                    "max_zoom": omtMaxZoom,
                    "bounds": [-180.0, -85.051129, 180.0, 85.051129],
                ]
            } else if let basemapPath {
                config["basemap"] = [
                    "url": "pmtiles://file://\(basemapPath)",
                    "is_tile_template": false,
                    "min_zoom": 0,
                    "max_zoom": 5,
                ]
            }
        }
        let airspacePack = resolvedPacks.airspace
        let airspacePath = airspacePack?.filePath
            ?? Bundle.main.path(forResource: "airspace", ofType: "pmtiles")
        if let airspacePath, FileManager.default.fileExists(atPath: airspacePath) {
            var airSrc: [String: Any] = [
                "url": "pmtiles://file://\(airspacePath)",
                "is_tile_template": false,
                "min_zoom": airspacePack?.minZoom ?? 2,
                "max_zoom": airspacePack?.maxZoom ?? 10,
            ]
            if let bounds = airspacePack?.bounds, bounds.count == 4 {
                airSrc["bounds"] = bounds
            }
            config["airspace"] = airSrc
        }
        if let surfPack = resolvedPacks.airportSurface,
           FileManager.default.fileExists(atPath: surfPack.filePath) {
            config["airport_surface"] = [
                "url": "pmtiles://file://\(surfPack.filePath)",
                "is_tile_template": false,
                "min_zoom": surfPack.minZoom,
                "max_zoom": surfPack.maxZoom,
            ]
        }

        let fallback = #"{"layers":[{"id":"background","paint":{"background-color":"rgba(0, 0, 0, 0)","background-opacity":0},"type":"background"}],"name":"FlightDeckXR","sources":{},"version":8}"#
        guard let configData = try? JSONSerialization.data(withJSONObject: config, options: []) else {
            return fallback
        }
        let result: String? = configData.withUnsafeBytes { raw in
            let ptr = raw.bindMemory(to: UInt8.self).baseAddress
            let buf = flightdeck_map_xr_style_json(ptr, raw.count)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let outPtr = buf.ptr, buf.len > 0 else { return nil }
            return String(bytes: UnsafeBufferPointer(start: outPtr, count: buf.len), encoding: .utf8)
        }
        return result ?? fallback
    }

    /// Returns the shared HWD/SSI placement, declutter limits, off-axis cue specs, and ownship
    /// silhouette from Rust `flightdeck_session_hwd_config_json` (falling back to safe defaults).
    nonisolated public func hwdCockpitConfig() -> XrHwdCockpitConfig {
        guard let data: Data = sessionHandle.withSession({ session in
            let buf = flightdeck_session_hwd_config_json(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        }) ?? nil else {
            return XrHwdCockpitConfig()
        }
        return (try? JSONDecoder().decode(XrHwdCockpitConfig.self, from: data)) ?? XrHwdCockpitConfig()
    }

    /// Returns a `@Sendable` closure that queries surveyed airport runway GeoJSON off the main actor.
    public func makeRunwaysQuery(
        centerLatitudeDeg: Double,
        centerLongitudeDeg: Double,
        radiusKm: Double = 95.0
    ) -> @Sendable () -> String {
        let handle = sessionHandle
        return {
            handle.withSession { session in
                let buf = flightdeck_session_runways_geojson(
                    session,
                    centerLatitudeDeg,
                    centerLongitudeDeg,
                    radiusKm
                )
                defer { flightdeck_byte_buffer_free(buf) }
                guard let ptr = buf.ptr, buf.len > 0 else {
                    return "{\"type\":\"FeatureCollection\",\"features\":[]}"
                }
                let data = Data(bytes: ptr, count: buf.len)
                return String(data: data, encoding: .utf8)
                    ?? "{\"type\":\"FeatureCollection\",\"features\":[]}"
            } ?? "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
    }

    /// Queries Surveyed airport runway GeoJSON (`FeatureCollection`) around `(centerLatitudeDeg, centerLongitudeDeg)`
    /// on `WGS-84` Earth (prioritizing destination/route airports; empty on non-Earth bodies).
    public func runwaysGeoJson(
        centerLatitudeDeg: Double,
        centerLongitudeDeg: Double,
        radiusKm: Double = 95.0
    ) -> String {
        makeRunwaysQuery(
            centerLatitudeDeg: centerLatitudeDeg,
            centerLongitudeDeg: centerLongitudeDeg,
            radiusKm: radiusKm
        )()
    }

    /// Evaluates ephemeris-driven Sun, Moon, atmosphere, and Johnson-V starfield on `celestialBody`.
    public func evaluateSky(
        utcUnixSeconds: Double,
        fallbackLatitudeDeg: Double,
        fallbackLongitudeDeg: Double,
        fallbackAltitudeDatumM: Double
    ) -> CelestialSkySnapshot {
        guard let raw = sessionHandle.withSession({ session in
            flightdeck_session_evaluate_sky(
                session,
                utcUnixSeconds,
                fallbackLatitudeDeg,
                fallbackLongitudeDeg,
                fallbackAltitudeDatumM
            )
        }) else {
            return CelestialSkySnapshot(
                hasSun: false,
                sunDirectionFixed: SIMD3<Double>(1, 0, 0),
                sunAngularRadiusDeg: 0.266,
                hasMoon: false,
                moonDirectionFixed: SIMD3<Double>(0, 1, 0),
                moonAngularRadiusDeg: 0.0,
                nightBrightness: 0.65,
                atmosphere: celestialBody.isEarthWgs84,
                starsUpdated: false,
                starCount: 0
            )
        }
        return CelestialSkySnapshot(
            hasSun: raw.has_sun,
            sunDirectionFixed: SIMD3<Double>(raw.sun_fixed_x, raw.sun_fixed_y, raw.sun_fixed_z),
            sunAngularRadiusDeg: raw.sun_angular_radius_deg,
            hasMoon: raw.has_moon,
            moonDirectionFixed: SIMD3<Double>(raw.moon_fixed_x, raw.moon_fixed_y, raw.moon_fixed_z),
            moonAngularRadiusDeg: raw.moon_angular_radius_deg,
            nightBrightness: raw.night_brightness,
            atmosphere: raw.atmosphere,
            starsUpdated: raw.stars_updated,
            starCount: raw.star_count
        )
    }

    /// Borrows the packed `[dir_x, dir_y, dir_z, v_mag, r, g, b]` `f32` star buffer from the latest `evaluateSky`.
    public func withPackedStarBuffer<R>(_ callback: (UnsafePointer<Float>?, UInt32) -> R) -> R {
        sessionHandle.withSession { session in
            var starCount: UInt32 = 0
            let ptr = flightdeck_session_stars_f32(session, &starCount)
            return callback(ptr, starCount)
        } ?? callback(nil, 0)
    }

    /// Updates pilot headset orientation (`radians`) relative to aircraft cockpit nose.
    public func updateHeadPose(yawRad: Float, pitchRad: Float, rollRad: Float) {
        headPose = PilotHeadPose(yawRad: yawRad, pitchRad: pitchRad, rollRad: rollRad)
        _ = sessionHandle.withSession { flightdeck_session_set_head_pose($0, yawRad, pitchRad, rollRad) }
    }

    /// Toggles designation of a traffic target on the HUD and XR display.
    public func toggleDesignatedTrack(_ trackId: UInt64) {
        if designatedTrackId == trackId {
            designatedTrackId = nil
        } else {
            designatedTrackId = trackId
        }
    }

    /// Connects or disconnects the Connext TCP bridge.
    public func toggleConnextConnection() {
        if isConnextConnected || isConnextConnecting {
            userManuallyDisconnectedSimulator = true
            isConnextConnecting = false
            connectedSimulatorLabel = nil
            connextClient?.disconnect()
            isConnextConnected = false
            transportStatus = "Panel link disconnected"
        } else {
            userManuallyDisconnectedSimulator = false
            isConnextConnecting = true
            sourceMode = .connextLiveTcp
            connextClient?.connect(host: connextHost, port: connextPort)
        }
    }

    /// Starts or stops the GDL-90 UDP `:4000` listener (concurrently aggregating with Panel & Internet ADS-B).
    public func toggleGdl90Listener() {
        if isGdl90Listening {
            gdl90Listener?.stop()
            isGdl90Listening = false
            sessionHandle.resetLiveUdpPacket()
            transportStatus = "GDL-90 UDP stopped"
        } else {
            if !isConnextConnected && !isGarminAccessoryConnected && !isPreviewingTrack {
                sourceMode = .gdl90LiveUdp
            }
            gdl90Listener?.start(port: gdl90Port)
            foreflightPresenceBroadcaster?.updateGdl90Port(gdl90Port)
        }
    }

    /// Ingests raw Connext bytes directly (used by ExternalAccessory, TCP relay, and tests), returning outbound writes.
    @discardableResult
    public func ingestConnextBytes(_ data: Data, nowMs: UInt64) -> [[UInt8]] {
        let rxMonoUs = cockpitFeedNowMonoUs()
        connextDevLogger.recordInbound(data)
        var guidanceChanged = false
        let writes: [[UInt8]] = sessionHandle.withSession { session in
            let revision = flightdeck_session_guidance_revision(session)
            defer { guidanceChanged = revision != flightdeck_session_guidance_revision(session) }
            flightdeck_session_cockpit_feed_note_panel_rx(session, rxMonoUs)
            return data.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                let outBuf = flightdeck_session_ingest_connext(session, ptr, data.count, nowMs)
                defer { flightdeck_byte_buffer_free(outBuf) }
                guard let outPtr = outBuf.ptr, outBuf.len > 0 else { return [] }
                return decodeWriteBatch(UnsafeBufferPointer(start: outPtr, count: outBuf.len))
            }
        } ?? []
        sessionHandle.emitCockpitFeedStateIfActive(nowMonoUs: cockpitFeedNowMonoUs())
        dispatchConnextWrites(writes)
        refreshFisBNotices()
        checkRunningSweep()
        let nowMedia = CACurrentMediaTime()
        if guidanceChanged || !writes.isEmpty
            || pendingPanelImportBaselineRx != nil
            || (nowMedia - lastConnextStatusRefreshMediaTime) >= 0.50 {
            refreshPanelAndSurveillanceStatus(includeDiscovery: false)
        }
        return writes
    }

    /// Ingests raw GDL-90 UDP bytes directly.
    public func ingestGdl90Bytes(_ data: Data, nowMs: UInt64) {
        let nowUtcS = Int64(Date().timeIntervalSince1970)
        _ = sessionHandle.withSession { session in
            data.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                flightdeck_session_ingest_gdl90_at(session, ptr, data.count, nowUtcS, nowMs)
            }
        }
        if data.count >= 6 && data.contains(0x7E) {
            sessionHandle.noteLiveUdpPacket()
        }
        refreshFisBNotices()
    }

    /// Ingests raw X-Plane / MSFS bridge ForeFlight-protocol UDP (`:49002`) datagram bytes (`XGPS`,
    /// `XATT`, `XTRA`, `XTRAFFIC`), returning the number of decoded messages applied.
    @discardableResult
    public func ingestXPlaneUdpBytes(_ data: Data, nowMs: UInt64) -> UInt32 {
        let prefixLabel = Self.extractExternalSimPrefix(from: data)
        if prefixLabel != nil,
           !isConnextConnected,
           !isGarminAccessoryConnected,
           !isPreviewingTrack,
           !userManuallyDisconnectedSimulator,
           sourceMode != .gdl90LiveUdp {
            sourceMode = .gdl90LiveUdp
        }
        let accepted: UInt32 = sessionHandle.withSession { session in
            data.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                return flightdeck_session_ingest_xplane_udp(session, ptr, data.count, nowMs)
            }
        } ?? 0
        guard accepted > 0 else { return 0 }
        sessionHandle.noteLiveUdpPacket()
        externalSimPacketsReceived &+= UInt64(accepted)
        let label = prefixLabel ?? "External Sim"
        if externalSimLabel != label {
            externalSimLabel = label
        }
        if !isConnextConnected && !isGarminAccessoryConnected && !isPreviewingTrack {
            transportStatus = "Live · \(label) UDP :\(xplaneUdpPort)"
        }
        return accepted
    }

    nonisolated static func extractExternalSimPrefix(from data: Data) -> String? {
        guard let text = String(data: data, encoding: .utf8) else { return nil }
        for line in text.split(whereSeparator: \.isNewline) {
            let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
            for prefix in ["XGPS", "XATT", "XTRAFFIC", "XTRA"] where trimmed.hasPrefix(prefix) {
                let rest = trimmed.dropFirst(prefix.count)
                if let comma = rest.firstIndex(of: ",") {
                    let name = String(rest[..<comma]).trimmingCharacters(in: .whitespacesAndNewlines)
                    if !name.isEmpty {
                        return name
                    }
                }
            }
        }
        return nil
    }

    /// Loads KML (`<gx:Track>`, `<LineString>`) or GPX (`<trkpt>`) flight track data into Preview mode.
    @discardableResult
    public func loadKmlData(_ data: Data, sourceName: String = "KML") -> Bool {
        guard !data.isEmpty else { return false }
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let ok: Bool = sessionHandle.withSession { session in
            data.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                return flightdeck_session_load_kml(session, ptr, data.count, nowMs)
            }
        } ?? false
        guard ok else {
            transportStatus = "Failed to parse \(sourceName)"
            return false
        }
        sourceMode = .kmlReplay
        refreshKmlTrackSummary()
        refreshKmlStatus()
        routeOverlayRevision &+= 1
        runwayOverlayRevision &+= 1
        trafficOverlayRevision &+= 1
        if internetAdsbEnabled {
            setInternetAdsbEnabled(true)
        }
        resetDisplays()
        _ = stepFrame(nowMs: nowMs)
        let cs = kmlPlayback.callsign.isEmpty ? sourceName : kmlPlayback.callsign
        let rt = kmlPlayback.route.isEmpty ? "" : " (\(kmlPlayback.route))"
        transportStatus = "Previewing \(cs)\(rt) • \(kmlPlayback.pointCount) pts"
        return true
    }

    /// Loads a KML or GPX file from an AirDrop or Open-In security-scoped URL into Preview mode.
    @discardableResult
    public func loadKmlFile(at url: URL) -> Bool {
        let scoped = url.startAccessingSecurityScopedResource()
        defer {
            if scoped {
                url.stopAccessingSecurityScopedResource()
            }
        }
        guard let data = try? Data(contentsOf: url) else {
            transportStatus = "Unable to read \(url.lastPathComponent)"
            return false
        }
        return loadKmlData(data, sourceName: url.lastPathComponent)
    }

    /// Exits KML / GPX Preview mode cleanly and restores default telemetry state.
    public func closeKmlPreview() {
        _ = sessionHandle.withSession { flightdeck_session_clear_kml($0) }
        kmlPlayback = TrackPlaybackState()
        sourceMode = .gdl90LiveUdp
        routeOverlayRevision &+= 1
        runwayOverlayRevision &+= 1
        trafficOverlayRevision &+= 1
        if internetAdsbEnabled {
            setInternetAdsbEnabled(true)
        }
        resetDisplays()
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        _ = stepFrame(nowMs: nowMs)
        transportStatus = "Ready"
    }

    /// Sets KML preview pause state and playback speed multiplier (`0.25x..=30x`).
    public func setKmlPlayback(paused: Bool, speedMultiplier: Float) {
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        _ = sessionHandle.withSession {
            flightdeck_session_set_kml_playback($0, paused, speedMultiplier, nowMs)
        }
        refreshKmlStatus()
    }

    /// Seeks KML preview cursor to normalized `fraction` (`0.0...1.0`).
    public func seekKml(fraction: Double) {
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        _ = sessionHandle.withSession { flightdeck_session_seek_kml($0, fraction, nowMs) }
        refreshKmlStatus()
        _ = stepFrame(nowMs: nowMs)
    }

    /// Advances the Rust `FlightDeckSession` to `nowMs`, updates all `Indicate` producers, and returns ``FlightDeckFrame``.
    @discardableResult
    public func stepFrame(nowMs: UInt64? = nil) -> FlightDeckFrame? {
        let timestampMs = nowMs ?? UInt64(max(CACurrentMediaTime() * 1000.0, 0))

        if isConnextConnected || isGarminAccessoryConnected {
            let writes: [[UInt8]] = sessionHandle.withSession { session in
                let tickBuf = flightdeck_session_tick_connext(session, timestampMs)
                defer { flightdeck_byte_buffer_free(tickBuf) }
                guard let ptr = tickBuf.ptr, tickBuf.len > 0 else { return [] }
                return decodeWriteBatch(UnsafeBufferPointer(start: ptr, count: tickBuf.len))
            } ?? []
            dispatchConnextWrites(writes)
        }

        frameGeneration &+= 1
        let gen = max(frameGeneration, 1)
        let renderMonoUs = cockpitFeedNowMonoUs()
        var altimeter: AltimetryUpdate?
        guard let decoded: FlightDeckFrame = sessionHandle.withSession({ session -> FlightDeckFrame? in
            flightdeck_session_cockpit_feed_set_render_mono_us(session, renderMonoUs)
            let buf = flightdeck_session_render_frame(session, timestampMs)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            altimeter = AltimetryUpdate(session, previous: altimetryRevision)
            return try? decodeFlightDeckFrame(
                UnsafeBufferPointer(start: ptr, count: buf.len),
                generation: gen
            )
        }) ?? nil else {
            return nil
        }

        if let altimeter {
            altimetryRevision = altimeter.revision
            hudAltimetry = altimeter.tape
        }
        sessionHandle.setGeneration(gen)
        mailbox.publish(scenes: decoded.instruments, generation: gen)
        liveRenderFrame = decoded
        checkRunningSweep()
        latestFrame = decoded
        publishXrRenderSnapshot(frameOverride: decoded)
        updateOwnshipAirborneState(ownship: decoded.ownship)
        lastUiFramePublishMediaTime = CACurrentMediaTime()
        let sig = Self.computeTrafficSignature(decoded.traffic)
        if sig != lastTrafficSignature {
            lastTrafficSignature = sig
            trafficOverlayRevision &+= 1
        }
        if timestampMs >= lastPanelStatusPollMs + 500 || pendingPanelImportBaselineRx != nil || lastPanelStatusPollMs == 0 {
            lastPanelStatusPollMs = max(timestampMs, 1)
            refreshPanelAndSurveillanceStatus()
            refreshCockpitFeedStatus(nowMs: timestampMs)
        }
        if internetAdsbEnabled {
            syncInternetAdsbQueryCenterIfEnabled(ownshipOverride: decoded.ownship)
        }
        advanceWaypointSequencingIfNeeded(ownship: decoded.ownship)
        refreshTimeOnTarget(ownship: decoded.ownship)
        enforcePinnedPlateValidity()
        if decoded.sourceMode == .kmlReplay {
            refreshKmlStatus()
        }
        return decoded
    }

    #if os(iOS)
    /// Read the window that owns the Metal drawable, including after screen changes.
    public func updateSensorGeometry(_ scene: UIWindowScene, opening: Bool) {
        deviceSensors.updateGeometry(scene, opening: opening) { [sessionHandle] turn in
            _ = sessionHandle.withSession { flightdeck_session_device_view_changed($0, turn) }
        }
    }
    #endif

    /// Emit only the currently stepped pad frame after its camera is final. Never reuse the mailbox.
    public func padHudFrame(generation: UInt32, fieldOfView: Float) -> SceneFrame? {
        guard generation == liveRenderFrame?.generation else { return nil }
        return sessionHandle.padScene(generation, fieldOfView: fieldOfView)
    }

    /// Lightweight `60-120 Hz` step path for iPad EFB/SVS (`render_pad_frame` without 3D mesh/Vision Pro encode)
    /// that decouples Metal/HUD rendering (`liveRenderFrame`) from `15 Hz` SwiftUI `@Observable` updates (`latestFrame`).
    @discardableResult
    public func stepPadFrame(
        nowMs: UInt64? = nil,
        presentationMs: UInt64? = nil,
        forcePublishUi: Bool = false
    ) -> FlightDeckFrame? {
        let nowMedia = CACurrentMediaTime()
        let timestampMs = nowMs ?? UInt64(max(nowMedia * 1000.0, 0))

        if (isConnextConnected || isGarminAccessoryConnected),
           (lastConnextTickMs == 0 || timestampMs >= lastConnextTickMs + 50) {
            lastConnextTickMs = max(timestampMs, 1)
            let writes: [[UInt8]] = sessionHandle.withSession { session in
                let tickBuf = flightdeck_session_tick_connext(session, timestampMs)
                defer { flightdeck_byte_buffer_free(tickBuf) }
                guard let ptr = tickBuf.ptr, tickBuf.len > 0 else { return [] }
                return decodeWriteBatch(UnsafeBufferPointer(start: ptr, count: tickBuf.len))
            } ?? []
            dispatchConnextWrites(writes)
        }

        frameGeneration &+= 1
        let gen = max(frameGeneration, 1)
        let renderMonoUs = cockpitFeedNowMonoUs()
        var altimeter: AltimetryUpdate?
        guard let decoded: FlightDeckFrame = sessionHandle.withSession({ session -> FlightDeckFrame? in
            flightdeck_session_cockpit_feed_set_render_mono_us(session, renderMonoUs)
            let buf = flightdeck_session_pad_presentation(session, timestampMs, presentationMs ?? timestampMs)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            altimeter = AltimetryUpdate(session, previous: altimetryRevision)
            return try? decodeFlightDeckFrame(
                UnsafeBufferPointer(start: ptr, count: buf.len),
                generation: gen
            )
        }) ?? nil else {
            return nil
        }

        if let altimeter {
            altimetryRevision = altimeter.revision
            hudAltimetry = altimeter.tape
        }
        sessionHandle.setGeneration(gen)
        liveRenderFrame = decoded
        checkRunningSweep()
        let previous = latestFrame?.readings
        let availabilityChanged = previous?.speed != decoded.readings.speed || previous?.track != decoded.readings.track
            || previous?.height != decoded.readings.height || previous?.position != decoded.readings.position
            || previous?.approximate != decoded.readings.approximate
        if forcePublishUi || availabilityChanged || (nowMedia - lastUiFramePublishMediaTime) >= (1.0 / 15.0) {
            lastUiFramePublishMediaTime = nowMedia
            latestFrame = decoded
            updateOwnshipAirborneState(ownship: decoded.ownship)
            let sig = Self.computeTrafficSignature(decoded.traffic)
            if sig != lastTrafficSignature {
                lastTrafficSignature = sig
                trafficOverlayRevision &+= 1
            }
            if internetAdsbEnabled {
                syncInternetAdsbQueryCenterIfEnabled(ownshipOverride: decoded.ownship)
            }
            advanceWaypointSequencingIfNeeded(ownship: decoded.ownship)
            refreshTimeOnTarget(ownship: decoded.ownship)
            enforcePinnedPlateValidity()
            if decoded.sourceMode == .kmlReplay {
                refreshKmlStatus()
            }
        }
        if timestampMs >= lastPanelStatusPollMs + 500 || pendingPanelImportBaselineRx != nil || lastPanelStatusPollMs == 0 {
            lastPanelStatusPollMs = max(timestampMs, 1)
            refreshPanelAndSurveillanceStatus()
            refreshCockpitFeedStatus(nowMs: timestampMs)
        }
        return decoded
    }

    func bumpTrafficOverlayRevision() {
        trafficOverlayRevision &+= 1
    }

    func bumpRouteOverlayRevision() {
        routeOverlayRevision &+= 1
    }

    func bumpRunwayOverlayRevision() {
        runwayOverlayRevision &+= 1
    }

    func bumpPlateOverlayRevision() {
        plateOverlayRevision &+= 1
    }

    internal func updateOwnshipAirborneState(ownship: OwnshipSnapshot) {
        let wasAirborne = isOwnshipAirborne
        let airborne = ownship.groundVectorValid && (ownship.groundSpeedKt ?? 0.0) > 40.0
        if airborne != isOwnshipAirborne {
            isOwnshipAirborne = airborne
            if airborne {
                pendingLandingVfrClose = false
                evaluateCockpitFplPhasePrompts(ownship: ownship, wasAirborne: wasAirborne)
            } else if wasAirborne {
                pendingLandingVfrClose = true
            }
        }
        if pendingLandingVfrClose, !isOwnshipAirborne, (ownship.groundSpeedKt ?? 0.0) < 20.0 {
            pendingLandingVfrClose = false
            evaluateCockpitFplPhasePrompts(ownship: ownship, wasAirborne: true)
        }
    }

    private func resetDisplays() {
        let nowMs = CACurrentMediaTime() * 1000.0
        pfdDisplay.reset(nowMs: nowMs)
        hsiDisplay.reset(nowMs: nowMs)
        hudDisplay.reset(nowMs: nowMs)
        hwdOverlayDisplay.reset(nowMs: nowMs)
        terrainVolumeDisplay.reset(nowMs: nowMs)
    }

    private func refreshKmlStatus() {
        guard let st = sessionHandle.withSession({ flightdeck_session_kml_status($0) }) else { return }
        kmlPlayback.hasTrack = st.has_track
        kmlPlayback.paused = st.paused
        kmlPlayback.speedMultiplier = st.speed_multiplier
        kmlPlayback.elapsedSeconds = st.elapsed_s
        kmlPlayback.durationSeconds = st.duration_s
        kmlPlayback.pointCount = Int(st.point_count)
    }

    private func refreshKmlTrackSummary() {
        let jsonData: Data? = sessionHandle.withSession { session in
            let buf = flightdeck_session_kml_track_json(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
        guard let data = jsonData,
              let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return
        }
        kmlPlayback.callsign = (obj["callsign"] as? String) ?? ""
        kmlPlayback.route = (obj["route"] as? String) ?? ""
        kmlPlayback.title = (obj["title"] as? String) ?? ""
        if let rawCoords = obj["coordinates"] as? [[Double]] {
            kmlPlayback.hasAltitudeProfile = !rawCoords.isEmpty && rawCoords.allSatisfy { $0.count >= 3 }
            kmlPlayback.coordinates = rawCoords.compactMap { arr in
                guard arr.count >= 2 else { return nil }
                return SIMD3<Double>(arr[0], arr[1], arr.count >= 3 ? arr[2] : 0)
            }
        }
    }

    private func applySourceMode(_ mode: TelemetrySourceMode) {
        if mode != .connextLiveTcp {
            demoSurveillanceTask?.cancel()
            demoSurveillanceTask = nil
        }
        _ = sessionHandle.withSession { flightdeck_session_set_source_mode($0, mode.rawValue) }
        syncDeviceSensorsActivation()
        routeOverlayRevision &+= 1
        runwayOverlayRevision &+= 1
        trafficOverlayRevision &+= 1
        if internetAdsbEnabled {
            setInternetAdsbEnabled(true)
        }
        resetDisplays()
        transportStatus = mode.subtitle
    }

    private nonisolated static func makeImuSampleHandler(
        handle: FfiSessionHandle
    ) -> @Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void {
        return { gx, gy, gz, fx, fy, fz, magDeg, nowMs in
            let hasMag = magDeg?.isFinite == true
            let magVal = magDeg ?? 0.0
            _ = handle.withSession { session in
                flightdeck_session_ingest_device_imu(
                    session,
                    gx, gy, gz,
                    fx, fy, fz,
                    hasMag, magVal,
                    nowMs
                )
            }
        }
    }

    private func panelConnectionChanged() {
        comparePanelRoute()
        if isConnextConnected || isGarminAccessoryConnected {
            connextDevLogger.panelConnected()
        } else {
            connextGroundProbe.stopAutoSweep(controller: self)
            connextDevLogger.panelDisconnected()
        }
        syncDeviceSensorsActivation()
    }

    func checkRunningSweep() {
        if connextGroundProbe.isRunningAutoSweep && !canProbePanel {
            connextGroundProbe.stopAutoSweep(controller: self)
        }
    }

    private func setupTransports() {
        let recordingEnabled = connextDevLogger.isEnabled
        connextClient = ConnextTcpClient(
            onStateChange: { [weak self] connected, status in
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    if self.isConnextConnected != connected {
                        self.isConnextConnected = connected
                    }
                    self.isConnextConnecting = false
                    if self.transportStatus != status {
                        self.transportStatus = status
                    }
                }
            },
            onResetSession: { [weak self] in
                Task { @MainActor [weak self] in
                    self?.resetConnextSession()
                }
            },
            onBytes: { [weak self] data in
                guard let self else { return }
                let nowMedia = CACurrentMediaTime()
                let nowMs = UInt64(max(nowMedia * 1000.0, 0))
                let res = self.sessionHandle.ingestConnextBackground(
                    data,
                    nowMs: nowMs,
                    nowMedia: nowMedia
                )
                if !res.writes.isEmpty {
                    self.connextClient?.send(res.writes)
                }
                if recordingEnabled {
                    Task { @MainActor [weak self] in
                        self?.connextDevLogger.recordInbound(data)
                        self?.connextDevLogger.recordOutbound(res.writes)
                        self?.checkRunningSweep()
                    }
                }
                if res.shouldRefreshStatus {
                    Task { @MainActor [weak self] in
                        self?.refreshFisBNotices()
                        self?.refreshPanelAndSurveillanceStatus(includeDiscovery: false)
                    }
                }
            }
        )
        gdl90Listener = Gdl90UdpListener(
            onStateChange: { [weak self] listening, status in
                Task { @MainActor [weak self] in
                    self?.isGdl90Listening = listening
                    if self?.isConnextConnected != true {
                        self?.transportStatus = status
                    }
                }
            },
            onDatagram: { [weak self] data in
                guard let self else { return }
                let nowMedia = CACurrentMediaTime()
                let nowMs = UInt64(max(nowMedia * 1000.0, 0))
                if self.sessionHandle.ingestGdl90Background(data, nowMs: nowMs, nowMedia: nowMedia) {
                    Task { @MainActor [weak self] in
                        guard let self else { return }
                        self.refreshFisBNotices()
                        if !self.isConnextConnected,
                           !self.isConnextConnecting,
                           !self.isGarminAccessoryConnected,
                           !self.isPreviewingTrack,
                           !self.userManuallyDisconnectedSimulator,
                           self.sourceMode != .gdl90LiveUdp,
                           self.sourceMode != .connextLiveTcp {
                            self.sourceMode = .gdl90LiveUdp
                        }
                    }
                }
            }
        )
        gdl90Listener?.start(port: gdl90Port)
        garminAccessoryClient = GarminAccessoryClient(
            protocolIdentifier: garminProtocolIdentifier,
            onStateChange: { [weak self] connected, summary in
                guard let self else { return }
                self.isGarminAccessoryConnected = connected
                self.connectedAccessorySummary = summary
                if (connected || summary.hasPrefix("Opening ")), !self.isPreviewingTrack {
                    if self.sourceMode != .connextLiveTcp {
                        self.sourceMode = .connextLiveTcp
                    }
                    self.transportStatus = summary
                } else if !connected {
                    self.refreshPanelAndSurveillanceStatus()
                }
            },
            onResetSession: { [weak self] in
                self?.resetConnextSession()
            },
            onBytes: { [weak self] data in
                guard let self else { return }
                let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
                _ = self.ingestConnextBytes(data, nowMs: nowMs)
            }
        )
        internetAdsbPoller = InternetAdsbPoller(
            onRequestEnd: { [weak self] isAnswered in
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    self.internetTraffic = self.internetTraffic.afterRequest(isAnswered: isAnswered, at: Date())
                }
            },
            onJsonPayload: { [weak self] data in
                Task { @MainActor [weak self] in
                    let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
                    _ = self?.ingestInternetAdsbJson(data, nowMs: nowMs)
                }
            }
        )
        restoreSavedFlightStoreIfPresent()
        simulatorBeaconReceiver = SimulatorBeaconReceiver { [weak self] data, senderHost in
            Task { @MainActor [weak self] in
                let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
                _ = self?.ingestDiscoveryBeacon(data, senderAddress: senderHost, nowMs: nowMs)
            }
        }
        simulatorBeaconReceiver?.start(port: flightdeck_discovery_beacon_port())
        xplaneUdpListener = XPlaneForeFlightUdpListener(
            onStateChange: { [weak self] listening, _ in
                Task { @MainActor [weak self] in
                    self?.isXPlaneUdpListening = listening
                }
            },
            onDatagram: { [weak self] data in
                guard let self else { return }
                let nowMedia = CACurrentMediaTime()
                let nowMs = UInt64(max(nowMedia * 1000.0, 0))
                let res = self.sessionHandle.ingestXPlaneUdpBackground(
                    data,
                    nowMs: nowMs,
                    nowMedia: nowMedia
                )
                guard res.accepted > 0 else { return }
                if res.shouldNotifyUi {
                    let prefixLabel = Self.extractExternalSimPrefix(from: data)
                    Task { @MainActor [weak self] in
                        guard let self else { return }
                        self.externalSimPacketsReceived &+= UInt64(res.accepted)
                        let label = prefixLabel ?? "External Sim"
                        if self.externalSimLabel != label {
                            self.externalSimLabel = label
                        }
                        if !self.isConnextConnected,
                           !self.isConnextConnecting,
                           !self.isGarminAccessoryConnected,
                           !self.isPreviewingTrack,
                           !self.userManuallyDisconnectedSimulator {
                            if self.sourceMode != .gdl90LiveUdp {
                                self.sourceMode = .gdl90LiveUdp
                            }
                            self.transportStatus = "Live · \(label) UDP :\(self.xplaneUdpPort)"
                        }
                    }
                }
            }
        )
        xplaneUdpListener?.start(port: xplaneUdpPort)
        foreflightPresenceBroadcaster = ForeFlightPresenceBroadcaster()
        foreflightPresenceBroadcaster?.start(gdl90Port: gdl90Port)
        loadBundledConnextAuthIfPresent()
        #if !os(visionOS)
        deviceSensors.onImuSample = Self.makeImuSampleHandler(handle: sessionHandle)
        deviceSensors.onPressure = { [weak self, handle = sessionHandle] hpa, ms in
            _ = handle.withSession { flightdeck_session_ingest_device_pressure($0, hpa, ms) }
            if recordingEnabled {
                Task { @MainActor [weak self] in self?.connextDevLogger.recordPressure(hpa) }
            }
        }
        if connextDevLogger.isEnabled {
            deviceSensors.onRecordedLocation = { [weak self] values in self?.connextDevLogger.recordGPS(values) }
        }
        deviceSensors.onGnssSample = { [weak self] lat, lon, altM, paFt, gsKt, trkDeg, vsiFpm, accuracy, nowMs in
            self?.ingestDeviceGnss(
                latitudeDeg: lat,
                longitudeDeg: lon,
                gnssAltitudeM: altM,
                verticalAccuracyM: accuracy,
                pressureAltitudeFt: paFt,
                groundSpeedKt: gsKt,
                groundTrackTrueDeg: trkDeg,
                verticalSpeedFpm: vsiFpm,
                nowMs: nowMs
            )
        }
        #else
        deviceSensors.onImuSample = nil
        deviceSensors.onGnssSample = nil
        #endif
        syncDeviceSensorsActivation()
        #if os(iOS)
        if garminAccessoryEnabled {
            garminAccessoryClient?.start()
        }
        #endif
    }

    private static func computeTrafficSignature(_ targets: [TrafficTarget]) -> Int {
        var hasher = Hasher()
        hasher.combine(targets.count)
        for t in targets {
            hasher.combine(t.trackId)
            hasher.combine(Int((t.latitudeDeg * 2_000.0).rounded()))
            hasher.combine(Int((t.longitudeDeg * 2_000.0).rounded()))
            hasher.combine(Int((t.altitudeMslM * 0.5).rounded()))
            hasher.combine(t.threat.rawValue)
            hasher.combine(t.ownshipShadow)
        }
        return hasher.finalize()
    }

    private static func queryBodyParameters(
        handle: FfiSessionHandle,
        fallback: CelestialBody
    ) -> CelestialBodyParameters {
        guard let info = handle.withSession({ flightdeck_session_body_info($0) }) else {
            return CelestialBodyParameters(
                body: fallback,
                renderRadiusMeters: fallback.isEarthWgs84 ? RouteLegMetrics.earthRadiusMeters : 1_737_400.0,
                highestGroundMeters: 8_849.0,
                lowestGroundMeters: -450.0,
                surfaceGravityMps2: fallback.isEarthWgs84 ? 9.81 : 1.62,
                hasAtmosphere: fallback.isEarthWgs84,
                isEarthWgs84: fallback.isEarthWgs84
            )
        }
        let resolvedBody = CelestialBody(rawValue: info.body_code) ?? fallback
        return CelestialBodyParameters(
            body: resolvedBody,
            renderRadiusMeters: info.render_radius_m,
            highestGroundMeters: info.highest_ground_m,
            lowestGroundMeters: info.lowest_ground_m,
            surfaceGravityMps2: info.surface_gravity_mps2,
            hasAtmosphere: info.has_atmosphere,
            isEarthWgs84: info.is_earth_wgs84
        )
    }

    private static func loadVerifiedGlyphPack() -> InstrumentGlyphPack {
        let buf = flightdeck_verified_glyph_pack()
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0,
              let pack = try? decodeInstrumentGlyphPack(UnsafeBufferPointer(start: ptr, count: buf.len)) else {
            return InstrumentGlyphPack(cellWidth: 5, cellHeight: 7, contentHash: Array(repeating: 0, count: 32), glyphs: [])
        }
        return pack
    }
}
