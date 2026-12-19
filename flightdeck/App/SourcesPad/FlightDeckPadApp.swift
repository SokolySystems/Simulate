import Foundation
import SwiftUI
import UIKit
import FlightDeckAuth
import FlightDeckKit

/// Entry point for the iPadOS EFB + `Sokoly` GCS + 3D Synthetic Vision & Multi-Body Globe app.
@main
struct FlightDeckPadApp: App {
    /// Explicitly declared reference body and vertical datum at launch (never assumed implicitly).
    @State private var controller = FlightDeckController(body: .earthWgs84Egm96)
    @Environment(\.scenePhase) private var phase
    @State private var primaryMode: PadPrimaryViewMode = .map
    @State private var svsSubMode: SvsSubMode = .fpv
    @State private var svsLookOffset = SvsLookOffset()
    @State private var followMode: MapFollowMode = .free
    @State private var northLocked: Bool = true
    @State private var layers = PadLayerConfiguration()
    @State private var orbit: OrbitCameraState = .wholeGlobeDefault
    /// Preference for conformal HUD inside `SVS -> FPV` (never displayed in `Map` or `Chase`).
    @State private var showHudOverlay: Bool = true
    @State private var isLayersPanelExpanded: Bool = false
    @State private var layersSubmenu: LayersSubmenuPage?
    @State private var isFplSheetPresented: Bool = false
    @State private var isReceiverSheetPresented: Bool = false
    @State private var isDownloadsSheetPresented: Bool = false
    @State private var presentedPlateRequest: PresentedPlateRequest?
    @State private var mapHoldSelection: MapHoldSelection?
    @State private var inspectedWaypoint: NavigationPoint?
    @State private var bannerText: String?
    @State private var fplInitialQuery: String = ""
    @State private var fplInitialTab: PadFplSheetTab = .route
    @State private var didApplyLaunchOptions: Bool = false

    var body: some Scene {
        WindowGroup {
            PadCockpitView(
                controller: controller,
                primaryMode: $primaryMode,
                svsSubMode: $svsSubMode,
                svsLookOffset: $svsLookOffset,
                followMode: $followMode,
                northLocked: $northLocked,
                layers: $layers,
                orbit: $orbit,
                showHudOverlay: $showHudOverlay,
                isLayersPanelExpanded: $isLayersPanelExpanded,
                layersSubmenu: $layersSubmenu,
                isFplSheetPresented: $isFplSheetPresented,
                isReceiverSheetPresented: $isReceiverSheetPresented,
                isDownloadsSheetPresented: $isDownloadsSheetPresented,
                presentedPlateRequest: $presentedPlateRequest,
                mapHoldSelection: $mapHoldSelection,
                inspectedWaypoint: $inspectedWaypoint,
                bannerText: $bannerText,
                fplInitialQuery: fplInitialQuery,
                fplInitialTab: $fplInitialTab
            )
            .onAppear {
                applyWindowSizeRestrictions()
                guard !didApplyLaunchOptions else { return }
                didApplyLaunchOptions = true
                #if !FLIGHTDECK_STAGING
                assert(
                    FlightDeckBuildGate.resolveEnvironment() == .production,
                    "Production build must never resolve to staging environment"
                )
                #endif
                applyCommandLineLaunchOptionsIfPresent()
            }
            .task {
                let args = ProcessInfo.processInfo.arguments
                guard !args.contains("--offline") && !args.contains("--skip-background-sync") else { return }
                await controller.dataPackStore.syncIfNeededInBackground()
            }
            .task(id: "\(phase == .active && layers.noticesTfrVisible && controller.primaryBody == .earth):\(controller.activeUserId)") {
                guard phase == .active, layers.noticesTfrVisible, controller.primaryBody == .earth else { return }
                let args = ProcessInfo.processInfo.arguments
                let online = !args.contains("--offline") && !args.contains("--skip-background-sync")
                if BriefingSettingsStore().oidcSession?.isSignedIn == true {
                    controller.clearNmsBackoff()
                }
                await controller.monitorNotices(online: online)
            }
            .task(id: controller.nextGraphicTfrChangeUtc) {
                if let boundary = controller.nextGraphicTfrChangeUtc {
                    await controller.advanceNotices(at: boundary)
                }
            }
            .task(id: "\(phase == .active):\(controller.activeUserId)") {
                guard phase == .active else { return }
                let args = ProcessInfo.processInfo.arguments
                let online = !args.contains("--offline") && !args.contains("--skip-background-sync")
                controller.notifyDocSyncForeground()
                await controller.monitorDocSync(online: online)
            }
            .task(id: svsLookOffset.releasedAt) {
                guard let start = svsLookOffset.releasedAt else { return }
                do {
                    try await ContinuousClock().sleep(until: start.advanced(by: FlightDeckController.glanceHold))
                } catch { return }
                guard !Task.isCancelled, primaryMode == .svs,
                      svsSubMode == .fpv, showHudOverlay else { return }
                svsLookOffset.returnIfCurrent(start)
            }
            .onChange(of: phase) { _, next in
                if next == .active {
                    applyWindowSizeRestrictions()
                }
                if next != .active && svsSubMode == .fpv && svsLookOffset.automaticReturn {
                    svsLookOffset.reset()
                }
            }
            .onChange(of: primaryMode) { _, _ in svsLookOffset.reset() }
            .onChange(of: svsSubMode) { _, _ in svsLookOffset.reset() }
            .onChange(of: showHudOverlay) { _, _ in svsLookOffset.reset() }
            .onOpenURL { incomingUrl in
                handleIncomingUrl(incomingUrl)
            }
        }
    }

    /// Routes incoming URLs cleanly:
    /// - ForeFlight / Garmin `.fpl` files, GPX `<rtept>`/`<wpt>` route files, and `foreflightmobile://` /
    ///   `garminpilot://` / `sokolyefb://` URLs import directly into the active editable Flight Plan (`FPL`).
    /// - `.kml` and `<trkpt>` `.gpx` recorded flight logs open in 6-DoF Track Preview mode.
    @MainActor
    private func forwardImportedPlanToPanelIfConnected(
        _ res: ExternalFlightPlanImportResult
    ) -> String {
        guard res.succeeded,
              controller.isGarminAccessoryConnected || controller.isConnextConnected else {
            return res.message
        }
        let pkts = controller.sendPlanToPanel(mode: .enrouteFixesOnly)
        return pkts.isEmpty ? res.message : "\(res.message) · Sent to Panel"
    }

    @MainActor
    private func handleIncomingUrl(_ url: URL) {
        let scheme = url.scheme?.lowercased() ?? ""
        // `flightdeck://oauth/callback` belongs to the passkey sign-in session, which consumes it;
        // one that reaches the app anyway (a stale or replayed link) is not a flight plan.
        if scheme == "flightdeck", url.host?.lowercased() == "oauth" {
            return
        }
        if !scheme.isEmpty, scheme != "file" {
            let res = controller.importExternalFlightPlan(from: url)
            let msg = forwardImportedPlanToPanelIfConnected(res)
            focusMapOnImportedRouteIfValid()
            scheduleBanner(msg)
            return
        }

        let ext = url.pathExtension.lowercased()
        if ext == "fpl" {
            let res = controller.importExternalFlightPlan(from: url)
            let msg = forwardImportedPlanToPanelIfConnected(res)
            focusMapOnImportedRouteIfValid()
            scheduleBanner(msg)
            return
        }

        if ext == "gpx" {
            let scoped = url.startAccessingSecurityScopedResource()
            let rawData = try? Data(contentsOf: url)
            if scoped { url.stopAccessingSecurityScopedResource() }
            if let rawData, FlightPlanExchange.isGpxFlightPlanRoute(rawData) {
                let res = controller.importExternalFlightPlan(data: rawData, sourceName: url.lastPathComponent)
                let msg = forwardImportedPlanToPanelIfConnected(res)
                focusMapOnImportedRouteIfValid()
                scheduleBanner(msg)
                return
            }
        }

        openTrackPreview(from: url)
    }

    @MainActor
    private func focusMapOnImportedRouteIfValid() {
        let wps = controller.flightPlanWaypoints
        guard !wps.isEmpty else { return }
        let minLat = wps.map(\.latitudeDeg).min() ?? 40.68
        let maxLat = wps.map(\.latitudeDeg).max() ?? 40.68
        let minLon = wps.map(\.longitudeDeg).min() ?? -74.17
        let maxLon = wps.map(\.longitudeDeg).max() ?? -74.17
        let span = max(maxLat - minLat, (maxLon - minLon) * 0.78, 0.08)
        let fitZoom = min(max(log2(210.0 / span), 5.2), 11.2)
        followMode = .free
        orbit = OrbitCameraState(
            latitude: 0.5 * (minLat + maxLat),
            longitude: 0.5 * (minLon + maxLon),
            zoom: fitZoom,
            pitchDeg: 0.0,
            bearingDeg: 0.0
        )
        primaryMode = .map
    }

    /// Opens an AirDrop / Open-In `.kml` or `.gpx` file directly into 6-DoF Preview mode.
    @MainActor
    private func openTrackPreview(from url: URL) {
        if controller.loadKmlFile(at: url) {
            controller.seekKml(fraction: 0.0)
            if (controller.latestFrame?.ownship.groundSpeedKt ?? 0.0) < 35.0,
               controller.kmlPlayback.durationSeconds > 120.0 {
                controller.seekKml(fraction: 0.06)
            }
            controller.setKmlPlayback(paused: false, speedMultiplier: 2.0)
            svsLookOffset.reset()
            primaryMode = .svs
            svsSubMode = .fpv
            showHudOverlay = true

            let callsign = controller.kmlPlayback.callsign.isEmpty
                ? url.deletingPathExtension().lastPathComponent
                : controller.kmlPlayback.callsign
            let route = controller.kmlPlayback.route.isEmpty
                ? ""
                : " · \(controller.kmlPlayback.route)"
            scheduleBanner(
                "PREVIEW · \(callsign)\(route) · \(controller.kmlPlayback.pointCount) pts (\(controller.celestialBody.badgeLabel))"
            )
        } else {
            scheduleBanner("Unable to preview track file: \(url.lastPathComponent)")
        }
    }

    @MainActor
    private func applyCommandLineLaunchOptionsIfPresent() {
        let args = ProcessInfo.processInfo.arguments
        var internetAdsbExplicit: Bool? = nil
        var offlineFlag = false

        var idx = 1
        while idx < args.count {
            let flag = args[idx]
            switch flag {
            case "--offline":
                offlineFlag = true
                internetAdsbExplicit = false
                controller.setInternetAdsbEnabled(false)
            case "--body" where idx + 1 < args.count:
                let val = args[idx + 1].lowercased()
                idx += 1
                switch val {
                case "earth", "earth_msl":
                    controller.setCelestialBody(.earthWgs84Egm96)
                    orbit = .wholeGlobeDefault
                case "earth_hae":
                    controller.setCelestialBody(.earthWgs84Ellipsoid)
                    orbit = .wholeGlobeDefault
                case "moon":
                    controller.setCelestialBody(.moonIauSphere)
                    orbit = .lunarWholeGlobeDefault
                case "mars":
                    controller.setCelestialBody(.marsIauSpheroid)
                    orbit = .martianWholeGlobeDefault
                default:
                    break
                }
            case "--surface" where idx + 1 < args.count:
                let surfVal = args[idx + 1].lowercased()
                idx += 1
                switch surfVal {
                case "aeronautical", "aero", "dark", "vector":
                    layers.baseSurface = .aeronautical
                case "satellite", "sat", "ortho":
                    layers.baseSurface = .satellite
                case "terrain", "dem", "relief":
                    layers.baseSurface = .terrain
                default:
                    break
                }
            case "--layer" where idx + 1 < args.count:
                let layerVal = args[idx + 1].lowercased()
                idx += 1
                switch layerVal {
                case "off", "none", "aero", "aeronautical":
                    layers.aeroChart = .none
                case "vfr", "us_vfr":
                    layers.aeroChart = .usVfr
                case "ifr_low", "ifr":
                    layers.aeroChart = .ifrLow
                case "ifr_high":
                    layers.aeroChart = .ifrHigh
                case "satellite", "sat", "ortho":
                    layers.baseSurface = .satellite
                    layers.aeroChart = .none
                case "terrain", "dem":
                    layers.baseSurface = .terrain
                    layers.aeroChart = .none
                default:
                    break
                }
            case "--chart-opacity" where idx + 1 < args.count:
                if let alpha = Double(args[idx + 1]) {
                    layers.chartOpacity = min(max(alpha, 0.35), 1.0)
                }
                idx += 1
            case "--airspace" where idx + 1 < args.count:
                let airVal = args[idx + 1].lowercased()
                idx += 1
                layers.airspace3D = (airVal != "off" && airVal != "false" && airVal != "0")
            case "--terrain" where idx + 1 < args.count:
                let terVal = args[idx + 1].lowercased()
                idx += 1
                layers.terrain3D = (terVal != "off" && terVal != "false" && terVal != "0")
            case "--preset" where idx + 1 < args.count:
                let presetId = args[idx + 1]
                idx += 1
                if let bm = NavigationBookmark.forPrimaryBody(controller.primaryBody)
                    .first(where: { $0.id == presetId }) {
                    if !bm.routeCodes.isEmpty {
                        controller.setFlightPlanCodes(bm.routeCodes)
                    }
                    if bm.id == "kjac_ils_z_19" {
                        let approaches = controller.availableCifpProcedures(forAirport: "KJAC", kind: .approach)
                        if let ilsz = approaches.first(where: {
                            $0.procedureIdent == "I19-Z" || $0.procedureIdent == "I19Z" || $0.humanTitle.contains("ILS Z")
                        }) {
                            let via = ilsz.enrouteOrFeederTransitions.first(where: { $0.ident == "MOSSS" })?.ident
                                ?? ilsz.enrouteOrFeederTransitions.first(where: { $0.ident == "TOCUD" })?.ident
                                ?? ilsz.enrouteOrFeederTransitions.first?.ident
                            _ = controller.applyCifpProcedure(
                                ilsz,
                                enrouteOrFeederTransitionIdent: via,
                                includeMissedApproach: true
                            )
                            if let plateDesc = controller.resolvePlateDescriptor(for: ilsz) {
                                _ = controller.pinPlateToMap(
                                    plateDesc,
                                    procedure: ilsz,
                                    enrouteOrFeederTransitionIdent: via
                                )
                            } else {
                                controller.clearPinnedMapPlate()
                            }
                        }
                    }
                    orbit = bm.state
                    northLocked = abs(bm.state.bearingDeg) < 0.5
                    primaryMode = .map
                }
            case "--lat" where idx + 1 < args.count:
                if let v = Double(args[idx + 1]) { orbit.latitude = v }
                idx += 1
            case "--lon" where idx + 1 < args.count:
                if let v = Double(args[idx + 1]) { orbit.longitude = v }
                idx += 1
            case "--zoom" where idx + 1 < args.count:
                if let v = Double(args[idx + 1]) { orbit.zoom = v }
                idx += 1
            case "--pitch" where idx + 1 < args.count:
                if let v = Double(args[idx + 1]) { orbit.pitchDeg = v }
                idx += 1
            case "--bearing" where idx + 1 < args.count:
                if let v = Double(args[idx + 1]) {
                    orbit.bearingDeg = v
                    northLocked = abs(v) < 0.5
                }
                idx += 1
            case "--open-downloads":
                isDownloadsSheetPresented = true
            case "--route" where idx + 1 < args.count:
                let codes = args[idx + 1]
                    .split(separator: ",")
                    .map { String($0).trimmingCharacters(in: .whitespaces) }
                controller.setFlightPlanCodes(codes)
                idx += 1
            case "--apply-cifp" where idx + 1 < args.count,
                 "--apply-procedure" where idx + 1 < args.count:
                // Syntax: `AIRPORT,PROC_IDENT[,ENR_OR_FEEDER_TRANS[,RWY_TRANS]]` (e.g. `N51,R22,PIYIN`).
                let parts = args[idx + 1]
                    .split(separator: ",")
                    .map { String($0).trimmingCharacters(in: .whitespaces).uppercased() }
                idx += 1
                if parts.count >= 2 {
                    let apt = parts[0]
                    let procCode = parts[1]
                    let enrTr = parts.count >= 3 && !parts[2].isEmpty ? parts[2] : nil
                    let rwyTr = parts.count >= 4 && !parts[3].isEmpty ? parts[3] : nil
                    if let proc = controller.availableCifpProcedures(forAirport: apt)
                        .first(where: { $0.procedureIdent == procCode }) {
                        controller.applyCifpProcedure(
                            proc,
                            runwayTransitionIdent: rwyTr,
                            enrouteOrFeederTransitionIdent: enrTr
                        )
                    }
                }
            case "--active-wpt" where idx + 1 < args.count:
                if let wptIdx = Int(args[idx + 1]) {
                    controller.activateDirectTo(index: wptIdx)
                }
                idx += 1
            case "--pin-plate" where idx + 1 < args.count:
                // Syntax: `AIRPORT,PDF_NAME_OR_PROC` (e.g. `N51,05075R22.PDF` or `KISP,R06`).
                let parts = args[idx + 1]
                    .split(separator: ",")
                    .map { String($0).trimmingCharacters(in: .whitespaces).uppercased() }
                idx += 1
                if parts.count >= 2 {
                    let apt = parts[0]
                    let target = parts[1]
                    let pinned: PinnedMapPlate?
                    if target.hasSuffix(".PDF") {
                        pinned = controller.pinPlateByPdfName(airportCode: apt, pdfName: target)
                    } else if let proc = controller.availableCifpProcedures(forAirport: apt)
                        .first(where: { $0.procedureIdent == target }),
                              let plateDesc = controller.resolvePlateDescriptor(for: proc) {
                        pinned = controller.pinPlateToMap(plateDesc, procedure: proc)
                    } else {
                        pinned = nil
                    }
                    if let pinned {
                        orbit = OrbitCameraState(
                            latitude: pinned.centerLatitudeDeg,
                            longitude: pinned.centerLongitudeDeg,
                            zoom: pinned.descriptor.kind == .airportDiagram ? 13.4 : 10.6,
                            pitchDeg: 0.0,
                            bearingDeg: 0.0
                        )
                        primaryMode = .map
                    }
                }
            case "--plate-invert":
                controller.pinnedPlateInverted = true
            case "--open-plate" where idx + 1 < args.count:
                let parts = args[idx + 1]
                    .split(separator: ",")
                    .map { String($0).trimmingCharacters(in: .whitespaces).uppercased() }
                idx += 1
                if parts.count >= 2 {
                    let apt = parts[0]
                    let target = parts[1]
                    let hideChrome = parts.count >= 3 && (parts[2] == "HIDE" || parts[2] == "FULL")
                    if let plate = controller.availablePlates(forAirport: apt)
                        .first(where: { ($0.pdfName ?? "").uppercased() == target }) {
                        let matchingProc = controller.availableCifpProcedures(forAirport: apt)
                            .first(where: { $0.procedureIdent == plate.cifpIdent })
                        presentedPlateRequest = PresentedPlateRequest(
                            descriptor: plate,
                            procedure: matchingProc,
                            runwayTransitionIdent: nil,
                            enrouteOrFeederTransitionIdent: nil,
                            startWithChromeHidden: hideChrome
                        )
                    }
                }
            case "--open-layers":
                isLayersPanelExpanded = true
            case "--layers-submenu" where idx + 1 < args.count:
                let subVal = args[idx + 1].lowercased()
                idx += 1
                isLayersPanelExpanded = true
                switch subVal {
                case "airspace": layersSubmenu = .airspace
                case "weather", "wx": layersSubmenu = .weather
                case "terrain", "safety", "terrain_safety": layersSubmenu = .terrainSafety
                case "traffic", "runways", "traffic_runways": layersSubmenu = .trafficRunways
                default: layersSubmenu = nil
                }
            case "--open-fpl":
                fplInitialTab = .route
                isFplSheetPresented = true
            case "--open-receivers", "--open-receiver":
                isReceiverSheetPresented = true
            case "--open-profile":
                fplInitialTab = .profile
                isFplSheetPresented = true
            case "--guidance" where idx + 1 < args.count:
                let guidance = args[idx + 1].lowercased()
                idx += 1
                switch guidance {
                case "stepdown", "loc", "lnav":
                    controller.approachGuidanceMode = .nonPrecisionStepdown
                case "gs", "ils", "lpv", "precision":
                    controller.approachGuidanceMode = .precisionGlideslope
                default:
                    break
                }
            case "--connect-panel" where idx + 1 < args.count:
                let rawTarget = args[idx + 1].trimmingCharacters(in: .whitespacesAndNewlines)
                idx += 1
                if !rawTarget.isEmpty {
                    let parts = rawTarget.split(separator: ":", maxSplits: 1)
                    let host = String(parts[0])
                    let port: UInt16 = parts.count == 2 ? (UInt16(parts[1]) ?? 4500) : 4500
                    let sim = DiscoveredSimulatorPanel(
                        id: "\(host):\(port)",
                        address: host,
                        host: host,
                        vehicle: "Simulate",
                        connextPort: port,
                        gdl90Port: 4000
                    )
                    controller.connectDiscoveredSimulator(sim)
                }
            case "--auto-send-fpl":
                Task { @MainActor in
                    for _ in 0..<32 {
                        if controller.isConnextConnected {
                            break
                        }
                        try? await Task.sleep(nanoseconds: 250_000_000)
                    }
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    let pkts = controller.sendPlanToPanel(mode: .enrouteFixesOnly)
                    let status = controller.panelSyncNote.isEmpty ? controller.transportStatus : controller.panelSyncNote
                    scheduleBanner(status)
                    print("[FlightDeckPad] auto-send-fpl packets=\(pkts.count) status=\(status)")
                }
            case "--brief":
                // Fetch a route briefing for the current flight plan once the app is up (device checks).
                Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 2_000_000_000)
                    let bundle = await controller.requestCurrentRouteBriefing()
                    print("[FlightDeckPad] --brief items=\(bundle?.attentionItems.count ?? -1) error=\(controller.briefingErrorMessage ?? "none")")
                }
            case "--open-briefing-panel":
                Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 6_000_000_000)
                    NotificationCenter.default.post(name: .openBriefingPanel, object: nil)
                }
            case "--select-first-briefing-item":
                Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 8_000_000_000)
                    NotificationCenter.default.post(name: .selectFirstBriefingItem, object: nil)
                }
            case "--open-briefing-pdf":
                Task { @MainActor in
                    // NGB (~1 s) then the PDF (8–11 s).
                    try? await Task.sleep(nanoseconds: 16_000_000_000)
                    NotificationCenter.default.post(name: .openBriefingPdfFirstItem, object: nil)
                }
            case "--open-credential":
                Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 1_500_000_000)
                    NotificationCenter.default.post(name: .openBriefingCredentialPage, object: nil)
                }
            case "--tap-first-svs-badge":
                // Device check: simulate a tap on the first SVS briefing badge after the briefing arrives.
                Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 9_000_000_000)
                    NotificationCenter.default.post(name: .tapFirstSvsBriefingBadge, object: nil)
                }
            case "--runway-closures-any-time":
                controller.briefingShowAllRunwayClosures = true
            case "--svs":
                primaryMode = .svs
                svsSubMode = .fpv
            case "--svs-chase-down":
                // Device check for SVS volumes: chase view, far back, looking down (no auto-return).
                primaryMode = .svs
                svsSubMode = .chase
                svsLookOffset.automaticReturn = false
                svsLookOffset.chaseDistanceMeters = 900
                svsLookOffset.dragLook(dx: 0, dy: 160)
            case "--demo-gnss-imu-bank":
                controller.seedGarminGnssPlusOwnImuDemo(
                    rollDeg: 18.0,
                    pitchDeg: 5.0,
                    headingDeg: 218.0,
                    continuous: true
                )
                primaryMode = .svs
                svsSubMode = .fpv
                showHudOverlay = true
            case "--demo-map-3d-traffic":
                controller.seedMultiSourceSurveillanceDemo(continuous: true)
                followMode = .free
                northLocked = false
                orbit = OrbitCameraState(
                    latitude: 40.6850,
                    longitude: -74.2150,
                    zoom: 11.2,
                    pitchDeg: 74.0,
                    bearingDeg: 248.0
                )
                primaryMode = .map
            case "--import-fpl" where idx + 1 < args.count:
                let arg = args[idx + 1]
                idx += 1
                let res: ExternalFlightPlanImportResult
                if FileManager.default.fileExists(atPath: arg) {
                    res = controller.importExternalFlightPlan(from: URL(fileURLWithPath: arg))
                } else {
                    res = controller.importExternalFlightPlan(textOrUrlString: arg)
                }
                focusMapOnImportedRouteIfValid()
                scheduleBanner(res.message)
            case "--sim-map-hold" where idx + 1 < args.count:
                let parts = args[idx + 1].split(separator: ",").compactMap {
                    Double($0.trimmingCharacters(in: .whitespaces))
                }
                idx += 1
                if parts.count >= 2 {
                    let lat = parts[0]
                    let lon = parts[1]
                    let elev = parts.count >= 3 ? parts[2] : 12.0
                    orbit.latitude = lat
                    orbit.longitude = lon
                    primaryMode = .map
                    let held = controller.makeHeldCoordinatePoint(
                        latitudeDeg: lat,
                        longitudeDeg: lon,
                        groundElevationMeters: elev
                    )
                    let cands = controller.nearbyNavigationCandidates(latitudeDeg: lat, longitudeDeg: lon)
                    mapHoldSelection = MapHoldSelection(
                        screenPoint: CGPoint(x: 360, y: 560),
                        latitudeDeg: lat,
                        longitudeDeg: lon,
                        groundElevationMeters: elev,
                        heldPoint: held,
                        candidates: cands
                    )
                }
            case "--open-details" where idx + 1 < args.count:
                let ident = args[idx + 1].trimmingCharacters(in: .whitespacesAndNewlines)
                idx += 1
                if let resolved = controller.resolveNavigationIdentifier(ident, near: nil)
                    ?? controller.searchNavigationPoints(ident, limit: 1).first {
                    inspectedWaypoint = resolved
                }
            case "--demo-multisource-traffic":
                controller.seedMultiSourceSurveillanceDemo(continuous: true)
            case "--omit-ownship" where idx + 1 < args.count:
                let v = args[idx + 1].lowercased()
                idx += 1
                controller.setOwnshipAdsbFilter(omit: v != "off" && v != "false" && v != "0")
            case "--get-panel-fpl":
                _ = controller.getPlanFromPanel()
            case "--send-panel-fpl":
                _ = controller.sendPlanToPanel()
            case "--internet-adsb" where idx + 1 < args.count:
                let v = args[idx + 1].lowercased()
                idx += 1
                let enabled = (v != "off" && v != "false" && v != "0")
                internetAdsbExplicit = enabled
                controller.setInternetAdsbEnabled(enabled)
            case "--open-downloads":
                isDownloadsSheetPresented = true
            case "--source" where idx + 1 < args.count:
                let srcVal = args[idx + 1].lowercased()
                idx += 1
                switch srcVal {
                case "connext", "live":
                    controller.sourceMode = .connextLiveTcp
                case "gdl90", "off":
                    controller.sourceMode = .gdl90LiveUdp
                default:
                    break
                }
            case "--clear-fpl":
                controller.clearFlightPlan()
            case "--delayed-clear-fpl":
                Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 2_200_000_000)
                    controller.clearFlightPlan()
                }
            case "--test-utc" where idx + 1 < args.count:
                let utcStr = args[idx + 1]
                idx += 1
                if utcStr.lowercased() == "live" {
                    controller.dataPackStore.setReferenceUtcOverride(nil)
                } else if let parsed = AiracCycleGrid.parseIso8601Utc(utcStr) {
                    controller.dataPackStore.setReferenceUtcOverride(parsed)
                }
            case "--fpl-query" where idx + 1 < args.count:
                fplInitialQuery = args[idx + 1]
                isFplSheetPresented = true
                idx += 1
            case "--hud":
                showHudOverlay = true
            case "--no-hud":
                showHudOverlay = false
            case "--camera" where idx + 1 < args.count:
                let cam = args[idx + 1].lowercased()
                idx += 1
                switch cam {
                case "fpv", "cockpit":
                    primaryMode = .svs
                    svsSubMode = .fpv
                case "chase":
                    primaryMode = .svs
                    svsSubMode = .chase
                case "map", "globe":
                    primaryMode = .map
                default:
                    break
                }
            case "--preview-kml" where idx + 1 < args.count:
                let path = args[idx + 1]
                idx += 1
                openTrackPreview(from: URL(fileURLWithPath: path))
            case "--seek" where idx + 1 < args.count:
                if let frac = Double(args[idx + 1]) {
                    controller.seekKml(fraction: frac)
                }
                idx += 1
            case "--pause":
                controller.setKmlPlayback(paused: true, speedMultiplier: controller.kmlPlayback.speedMultiplier)
            case "--sim-off-limb-pan" where idx + 1 < args.count:
                let parts = args[idx + 1].split(separator: ",").compactMap { Double($0.trimmingCharacters(in: .whitespaces)) }
                idx += 1
                if parts.count == 2 {
                    let dx = parts[0]
                    let dy = parts[1]
                    Task { @MainActor in
                        try? await Task.sleep(nanoseconds: 1_800_000_000)
                        NotificationCenter.default.post(
                            name: .flightDeckSimulateOffLimbPan,
                            object: nil,
                            userInfo: ["dx": dx, "dy": dy]
                        )
                    }
                }
            #if FLIGHTDECK_STAGING
            case "--sync-test-add" where idx + 1 < args.count:
                let spec = args[idx + 1]
                idx += 1
                Task { @MainActor in
                    await runStagingSyncTestAdd(spec: spec)
                }
            case "--sync-test-check":
                Task { @MainActor in
                    await runStagingSyncTestCheck()
                }
            case "--sync-test-clean":
                Task { @MainActor in
                    await runStagingSyncTestClean()
                }
            #endif
            default:
                break
            }
            idx += 1
        }

        if internetAdsbExplicit == nil && !offlineFlag {
            let defaultEnabled = UserDefaults.standard.object(forKey: FlightDeckController.internetAdsbEnabledDefaultsKey) as? Bool ?? true
            if defaultEnabled {
                controller.setInternetAdsbEnabled(true)
            }
        }
    }

    @MainActor
    private func applyWindowSizeRestrictions() {
        guard UIDevice.current.userInterfaceIdiom == .pad else { return }
        for scene in UIApplication.shared.connectedScenes {
            guard let windowScene = scene as? UIWindowScene else { continue }
            windowScene.sizeRestrictions?.minimumSize = CGSize(width: 375, height: 500)
        }
    }

    @MainActor
    private func scheduleBanner(_ text: String) {
        bannerText = text
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 5_000_000_000)
            if bannerText == text {
                bannerText = nil
            }
        }
    }

    #if FLIGHTDECK_STAGING
    @MainActor
    private func logDocSyncTestLine(_ tag: String) {
        let store = BriefingSettingsStore()
        let signedIn = store.makeDocSyncAuthorizer(for: controller.briefingSettings) != nil
        let userPrefix = String(controller.activeUserId.prefix(12))
        let regs = controller.userVehicles.map(\.identity.registration).sorted().joined(separator: ",")
        let pilot = controller.pilotProfile.contact.fullName
        let line = "[DocSyncTest] \(tag) signedIn=\(signedIn) user=\(userPrefix) uiState=\(controller.docSyncUiState) needsKeyImport=\(controller.docSyncNeedsKeyImport) vehicles=\(controller.userVehicles.count) regs=\(regs) pilot=\(pilot)"
        print(line)
        fflush(stdout)
    }

    @MainActor
    private func awaitDocSyncSettled() async {
        for _ in 0..<20 {
            if case .syncing = controller.docSyncUiState {
                try? await Task.sleep(for: .milliseconds(250))
            } else {
                break
            }
        }
        controller.notifyDocSyncForeground()
        _ = await controller.runDocSyncCycle(online: true)
    }

    @MainActor
    private func runStagingSyncTestAdd(spec: String) async {
        try? await Task.sleep(for: .seconds(1))
        let parts = spec.split(separator: "|", maxSplits: 1, omittingEmptySubsequences: false)
        let reg = String(parts.first ?? "").trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let pilotName = parts.count > 1 ? String(parts[1]).trimmingCharacters(in: .whitespacesAndNewlines) : ""
        if !reg.isEmpty {
            var vehicle = controller.selectedUserVehicle
            vehicle.id = "sync-test-\(reg.lowercased())"
            vehicle.isDefault = true
            vehicle.identity.registration = reg
            vehicle.identity.aircraftType = .icao("C172")
            vehicle.displayName = "Skyhawk 172SP"
            try? controller.upsertUserVehicle(vehicle)
        }
        if !pilotName.isEmpty {
            var profile = controller.pilotProfile
            profile.contact.fullName = pilotName
            try? controller.savePilotProfile(profile)
        }
        try? await Task.sleep(for: .seconds(3))
        await awaitDocSyncSettled()
        logDocSyncTestLine("add-done")
    }

    @MainActor
    private func runStagingSyncTestCheck() async {
        try? await Task.sleep(for: .seconds(1))
        await awaitDocSyncSettled()
        logDocSyncTestLine("check-done")
    }

    @MainActor
    private func runStagingSyncTestClean() async {
        try? await Task.sleep(for: .seconds(1))
        await awaitDocSyncSettled()
        for v in controller.userVehicles {
            try? controller.deleteUserVehicle(id: v.id)
        }
        var profile = controller.pilotProfile
        profile.contact.fullName = ""
        try? controller.savePilotProfile(profile)
        try? await Task.sleep(for: .seconds(3))
        await awaitDocSyncSettled()
        logDocSyncTestLine("clean-done")
    }
    #endif
}
