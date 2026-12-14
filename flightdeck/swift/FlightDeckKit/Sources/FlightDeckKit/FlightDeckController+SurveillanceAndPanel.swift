import CoreGraphics
import Foundation
import QuartzCore
import flightdeck_ffiFFI

extension FlightDeckController {
    /// Configures Garmin Connext (`com.garmin.connext`) challenge-response authorization material (`MD5(seed48 || challenge16)`).
    public func configureConnextAuth(
        keySlot: UInt32 = 9,
        digestSeedHex: String,
        authorizationBlobHex: String
    ) {
        let seedBytes = Self.decodeHexBytes(digestSeedHex)
        let blobBytes = Self.decodeHexBytes(authorizationBlobHex)
        _ = sessionHandle.withSession { session in
            seedBytes.withUnsafeBufferPointer { seedPtr in
                blobBytes.withUnsafeBufferPointer { blobPtr in
                    flightdeck_session_configure_connext_auth(
                        session,
                        keySlot,
                        seedPtr.baseAddress,
                        seedBytes.count,
                        blobPtr.baseAddress,
                        blobBytes.count
                    )
                }
            }
        }
        refreshPanelAndSurveillanceStatus()
    }

    /// Loads optional local Garmin CXP credentials from `Bundle.main` Info.plist keys (`AccessoryProtocolIdentifier`,
    /// `AccessoryKeySlot`, `AccessoryDigestSeedHex`, `AccessoryAuthorizationBlobHex`) when staged via `Config/Local.xcconfig`.
    func loadBundledConnextAuthIfPresent() {
        let info = Bundle.main.infoDictionary ?? [:]
        if let proto = Self.cleanPlistValue(info["AccessoryProtocolIdentifier"] as? String),
           proto != "com.example.accessory.protocol" {
            garminProtocolIdentifier = proto
            garminAccessoryClient?.setProtocolIdentifier(proto)
        }
        let slotStr = Self.cleanPlistValue(info["AccessoryKeySlot"] as? String) ?? "9"
        let slot = UInt32(slotStr) ?? 9
        let seedHex = Self.cleanPlistValue(info["AccessoryDigestSeedHex"] as? String) ?? ""
        let blobHex = Self.cleanPlistValue(info["AccessoryAuthorizationBlobHex"] as? String) ?? ""
        if seedHex.count == 96 {
            configureConnextAuth(
                keySlot: slot,
                digestSeedHex: seedHex,
                authorizationBlobHex: blobHex
            )
        }
    }

    /// Automatically enables or stops onboard `CMMotionManager` / `CMAltimeter` / `CLLocationManager`
    /// based on active live telemetry mode and `attitudeFusionMode`.
    public func syncDeviceSensorsActivation() {
        let externalAhrsActive = attitudeFusionMode == .autoPanelThenImu
            && (panelStatus.panelAhrsRxCount > 0
                || panelStatus.attitudeSource == "GARMIN AHRS"
                || panelStatus.attitudeSource == "GDL-90 AHRS")
        let needsLiveSensors = !externalAhrsActive && (
            sourceMode == .connextLiveTcp
                || sourceMode == .gdl90LiveUdp
                || attitudeFusionMode == .ownImuPrimary
                || attitudeFusionMode == .panelPlusImuGyro
        )
        if needsLiveSensors {
            deviceSensors.start(enableLocationFallback: allowDeviceGnssFallback && celestialBody.isEarthWgs84)
        } else {
            deviceSensors.stop()
        }
    }

    /// Feeds a `60–100 Hz` onboard device IMU sample (`screen` frame: `+X` right, `+Y` top, `+Z` out of screen)
    /// into `OwnshipSensorFusion`.
    public func ingestDeviceImu(
        gxRps: Double,
        gyRps: Double,
        gzRps: Double,
        fxG: Double,
        fyG: Double,
        fzG: Double,
        magneticHeadingDeg: Double? = nil,
        nowMs: UInt64? = nil
    ) {
        let ts = nowMs ?? UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let hasMag = magneticHeadingDeg?.isFinite == true
        let magVal = magneticHeadingDeg ?? 0.0
        _ = sessionHandle.withSession { session in
            flightdeck_session_ingest_device_imu(
                session,
                gxRps, gyRps, gzRps,
                fxG, fyG, fzG,
                hasMag, magVal,
                ts
            )
        }
    }

    /// Feeds an internal device GPS + Barometer (`CoreLocation` + `CMAltimeter`) sample into `OwnshipSensorFusion`.
    public func ingestDeviceGnss(
        latitudeDeg: Double,
        longitudeDeg: Double,
        gnssAltitudeM: Double,
        pressureAltitudeFt: Double? = nil,
        groundSpeedKt: Double? = nil,
        groundTrackTrueDeg: Double? = nil,
        verticalSpeedFpm: Double? = nil,
        nowMs: UInt64? = nil
    ) {
        let ts = nowMs ?? UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let hasPa = pressureAltitudeFt?.isFinite == true
        let hasGs = groundSpeedKt?.isFinite == true
        let hasTrk = groundTrackTrueDeg?.isFinite == true
        let hasVsi = verticalSpeedFpm?.isFinite == true
        _ = sessionHandle.withSession { session in
            flightdeck_session_ingest_device_gnss(
                session,
                latitudeDeg,
                longitudeDeg,
                gnssAltitudeM,
                hasPa,
                pressureAltitudeFt ?? 0.0,
                hasGs,
                groundSpeedKt ?? 0.0,
                hasTrk,
                groundTrackTrueDeg ?? 0.0,
                hasVsi,
                verticalSpeedFpm ?? 0.0,
                ts
            )
        }
    }

    /// Zeroes (`cages`) pitch & roll to the current wings-level iPad/headset mounting angle (`0°` kneeboard through `90°` vertical panel).
    @discardableResult
    public func cageAttitudeZero() -> Bool {
        let ok = sessionHandle.withSession { flightdeck_session_cage_attitude_zero($0) } ?? false
        refreshPanelAndSurveillanceStatus()
        return ok
    }

    /// Resets the device mount cage back to the default `70°` panel/yoke tilt.
    public func resetAttitudeCage() {
        _ = sessionHandle.withSession { flightdeck_session_reset_attitude_cage($0) }
        refreshPanelAndSurveillanceStatus()
    }

    /// Calibrates the Vision Pro cockpit nose boresight to the pilot's current forward head yaw (`Align Nose`).
    public func alignXrBoresightToCurrentHead() {
        cockpitBoresightYawRad = rawHeadYawRad
        updateHeadPose(yawRad: 0.0, pitchRad: headPose.pitchRad, rollRad: headPose.rollRad)
    }

    /// Seeds a deterministic **Garmin `GPS 175` (GNSS-only, no panel AHRS) + Own IMU** flight state
    /// (`18°` right bank + `+5°` climb toward `KEWR RWY 22` with live multi-source ADS-B traffic)
    /// for simulator & CI verification of GNSS-aided Own IMU SVS on both Vision Pro and iPad.
    public func seedGarminGnssPlusOwnImuDemo(
        rollDeg: Double = 18.0,
        pitchDeg: Double = 5.0,
        headingDeg: Double = 218.0,
        continuous: Bool = true
    ) {
        demoSurveillanceTask?.cancel()
        allowDeviceGnssFallback = false
        sourceMode = .connextLiveTcp
        attitudeFusionMode = .autoPanelThenImu
        deviceSensors.stop()

        let startMedia = CACurrentMediaTime()
        let baseMs = UInt64(max(startMedia * 1000.0, 1_000))

        // 1. Mount iPad vertically (90° panel) at wings-level and cage 0°.
        ingestDeviceImu(
            gxRps: 0, gyRps: 0, gzRps: 0,
            fxG: 0, fyG: 1.0, fzG: 0,
            magneticHeadingDeg: (headingDeg + 13.0).truncatingRemainder(dividingBy: 360.0),
            nowMs: baseMs
        )
        _ = cageAttitudeZero()

        let stepFeed: @MainActor (Double, UInt64) -> Void = { [weak self] elapsedSec, tsMs in
            guard let self else { return }
            let hdgRad = headingDeg * (.pi / 180.0)
            let vMps = 128.0 * (1_852.0 / 3_600.0)
            // Positioned ~4.2 NM NE of KEWR RWY 22 threshold so RWY 22 + 3° glideslope gates & Class B rims appear dead ahead!
            let baseLat = 40.7420 + (vMps * cos(hdgRad) * elapsedSec) / 6_371_000.0 * (180.0 / .pi)
            let baseLon = -74.1180 + (vMps * sin(hdgRad) * elapsedSec) / (6_371_000.0 * cos(40.7420 * .pi / 180.0)) * (180.0 / .pi)
            let gnssOnlyConnext = Self.buildGnssOnlyGarmin175Record(
                latDeg: baseLat,
                lonDeg: baseLon,
                altM: 640.0 + elapsedSec * 2.5,
                gsKt: 128.0,
                trackDeg: headingDeg,
                elapsedSec: elapsedSec
            )
            _ = self.ingestConnextBytes(gnssOnlyConnext, nowMs: tsMs)
            self.ingestGdl90Bytes(Self.buildDemoGdl90TrafficFrame(elapsedSec: elapsedSec), nowMs: tsMs)

            // Specific force on a 90° vertical panel (`Right = +X_s`, `Forward = -Z_s`, `Up = +Y_s`) for `(pitchDeg, rollDeg)`:
            let theta = pitchDeg * (.pi / 180.0)
            let phi = rollDeg * (.pi / 180.0)
            // Body gravity up = `(-cos(theta)*sin(phi), +sin(theta), +cos(theta)*cos(phi))` -> screen `(fx, fz_body -> +Y_s, -fy_body -> +Z_s)`!
            let fxScreen = -cos(theta) * sin(phi)
            let fyScreen = cos(theta) * cos(phi)
            let fzScreen = -sin(theta)
            let gx = elapsedSec <= 0.40 ? (theta / 0.40) : 0.0
            let gz = elapsedSec <= 0.40 ? (-phi / 0.40) : 0.0
            self.ingestDeviceImu(
                gxRps: gx, gyRps: 0, gzRps: gz,
                fxG: fxScreen, fyG: fyScreen, fzG: fzScreen,
                magneticHeadingDeg: (headingDeg + 13.0).truncatingRemainder(dividingBy: 360.0),
                nowMs: tsMs
            )
        }

        // Warm up 90 IMU steps (~1.4 s) so the strapdown filter settles cleanly onto `(headingDeg, pitchDeg, rollDeg)`.
        for k in 1...90 {
            let dtMs = UInt64(k * 16)
            stepFeed(Double(dtMs) * 0.001, baseMs + dtMs)
        }
        let warmDoneMs = baseMs + 90 * 16
        _ = stepFrame(nowMs: warmDoneMs)
        refreshPanelAndSurveillanceStatus()

        if continuous {
            let launchRef = CACurrentMediaTime()
            demoSurveillanceTask = Task { @MainActor [weak self] in
                while !Task.isCancelled {
                    try? await Task.sleep(nanoseconds: 50_000_000)
                    guard self != nil, !Task.isCancelled else { break }
                    let el = 1.44 + max(CACurrentMediaTime() - launchRef, 0.0)
                    let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
                    stepFeed(el, nowMs)
                }
            }
        }
    }

    /// Enables or disables automatic iPadOS `ExternalAccessory` (`com.garmin.connext`) panel attachment.
    public func setGarminAccessoryEnabled(_ enabled: Bool) {
        garminAccessoryEnabled = enabled
        if enabled {
            garminAccessoryClient?.setProtocolIdentifier(garminProtocolIdentifier)
            garminAccessoryClient?.start()
        } else {
            garminAccessoryClient?.stop()
            isGarminAccessoryConnected = false
        }
    }

    /// Enables or disables live community Internet ADS-B (`adsb.lol` / `opendata.adsb.fi`) polling into `world-surveillance`.
    public func setInternetAdsbEnabled(_ enabled: Bool, persist: Bool = false) {
        internetAdsbEnabled = enabled
        if persist {
            UserDefaults.standard.set(enabled, forKey: Self.internetAdsbEnabledDefaultsKey)
        }
        if enabled, celestialBody.isEarthWgs84 {
            let center = resolvedInternetAdsbQueryCenter()
            internetAdsbPoller?.updateQueryCenter(
                latitudeDeg: center.lat,
                longitudeDeg: center.lon,
                radiusNm: internetAdsbRadiusNm
            )
            internetAdsbStatus = "Connecting (\(internetAdsbRadiusNm) NM)..."
            internetAdsbPoller?.start()
        } else {
            internetAdsbPoller?.stop()
            internetAdsbStatus = enabled ? "Paused off-Earth" : "Off"
        }
    }

    /// Updates the fallback map viewport center used for `world-surveillance` projection and Internet ADS-B queries
    /// when live ownship GNSS is unavailable.
    public func updateMapViewportReference(latitudeDeg: Double, longitudeDeg: Double) {
        updateMapViewport(latDeg: latitudeDeg, lonDeg: longitudeDeg, spanNm: 60.0, zoom: 10.0)
    }

    /// Syncs ``internetAdsbPoller`` query center when Internet ADS-B polling is active.
    func syncInternetAdsbQueryCenterIfEnabled(ownshipOverride: OwnshipSnapshot? = nil) {
        guard internetAdsbEnabled else { return }
        let own = ownshipOverride ?? latestFrame?.ownship
        if shouldAnchorInternetAdsbToOwnship,
           let own,
           own.gnssValid,
           let lat = own.latitudeDeg,
           let lon = own.longitudeDeg {
            internetAdsbPoller?.updateOwnshipCenter(latitudeDeg: lat, longitudeDeg: lon, radiusNm: 40)
        } else {
            internetAdsbPoller?.updateOwnshipCenter(latitudeDeg: nil, longitudeDeg: nil, radiusNm: 40)
            let center = resolvedInternetAdsbQueryCenter(ownshipOverride: ownshipOverride)
            internetAdsbPoller?.updateQueryCenter(
                latitudeDeg: center.lat,
                longitudeDeg: center.lon,
                radiusNm: internetAdsbRadiusNm
            )
        }
    }

    /// Whether Internet ADS-B queries should follow ownship GNSS rather than the map viewport center.
    public var shouldAnchorInternetAdsbToOwnship: Bool {
        sourceMode == .connextLiveTcp || sourceMode == .gdl90LiveUdp || sourceMode == .kmlReplay
    }

    /// Resolves the `(latitudeDeg, longitudeDeg)` center used for community Internet ADS-B polling.
    ///
    /// Anchors to live GNSS during Panel/GDL-90/KML flights so local hardware and Internet tracks
    /// fuse & deduplicate around the aircraft, while following map pan when awaiting signal.
    public func resolvedInternetAdsbQueryCenter(ownshipOverride: OwnshipSnapshot? = nil) -> (lat: Double, lon: Double) {
        let own = ownshipOverride ?? latestFrame?.ownship
        if shouldAnchorInternetAdsbToOwnship,
           let own,
           own.gnssValid,
           let lat = own.latitudeDeg,
           let lon = own.longitudeDeg {
            return (lat, lon)
        }
        return (mapReferenceLatitudeDeg, mapReferenceLongitudeDeg)
    }

    /// Updates ownship ADS-B omission (`omit == true` hides ownship's Mode-S/tail shadow) and optional manual ICAO24 hex / N-number.
    public func setOwnshipAdsbFilter(omit: Bool, manualQuery: String? = nil) {
        omitOwnshipAdsb = omit
        if let manualQuery {
            manualOwnshipFilter = manualQuery
        }
        let cleaned = manualOwnshipFilter.trimmingCharacters(in: .whitespacesAndNewlines)
        let utf8 = Array(cleaned.utf8)
        _ = sessionHandle.withSession { session in
            utf8.withUnsafeBufferPointer { buf in
                flightdeck_session_set_ownship_filter(session, omit, buf.baseAddress, buf.count)
            }
        }
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        _ = stepFrame(nowMs: nowMs)
        refreshPanelAndSurveillanceStatus()
    }

    /// Ingests an Internet ADS-B `readsb` v2 JSON payload (`adsb.lol` / `opendata.adsb.fi`) into `world-surveillance`.
    @discardableResult
    public func ingestInternetAdsbJson(_ data: Data, nowMs: UInt64? = nil) -> UInt32 {
        guard !data.isEmpty, celestialBody.isEarthWgs84 else { return 0 }
        let ts = nowMs ?? UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let count: UInt32 = sessionHandle.withSession { session in
            data.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                return flightdeck_session_ingest_internet_adsb_json(session, ptr, data.count, ts)
            }
        } ?? 0
        if count > 0 {
            _ = stepPadFrame(nowMs: ts, forcePublishUi: true)
            refreshPanelAndSurveillanceStatus()
            bumpTrafficOverlayRevision()
        }
        return count
    }

    /// Emits the 26-byte Garmin `FPN` active-route (`0x5002`) and active-leg (`0x5010`) poll pair over active Connext links.
    @discardableResult
    public func requestPanelFlightPlanPoll() -> [[UInt8]] {
        let writes: [[UInt8]] = sessionHandle.withSession { session in
            let buf = flightdeck_session_request_panel_fpl(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return [] }
            return decodeWriteBatch(UnsafeBufferPointer(start: ptr, count: buf.len))
        } ?? []
        dispatchConnextWrites(writes)
        return writes
    }

    /// Resets per-connection Garmin Connext framing, handshake, and route state on close or reconnect
    /// while preserving bundled/configured CXP credentials.
    public func resetConnextSession() {
        pendingPanelImportBaselineRx = nil
        pendingPanelSendEchoUntilMediaTime = 0
        pendingPanelSendSentCoords = []
        pendingPanelSendFollowUpPollTask?.cancel()
        pendingPanelSendFollowUpPollTask = nil
        lastAutoSyncedPanelSignature = ""
        _ = sessionHandle.withSession { session in
            flightdeck_session_reset_connext(session)
        }
        refreshPanelAndSurveillanceStatus(includeDiscovery: false)
    }

    /// Requests and imports the active flight plan (`FPN/RP:F:...` + `FPN/RP:ON:...` / `:OF:...`) from a connected Garmin panel into `FPL`.
    @discardableResult
    public func getPlanFromPanel() -> Bool {
        guard celestialBody.isEarthWgs84 else {
            panelSyncNote = "Garmin panel flight plans require WGS-84 Earth."
            return false
        }
        refreshPanelAndSurveillanceStatus()
        let priorRx = panelStatus.panelRouteRxCount &+ panelStatus.panelActiveLegRxCount
        _ = requestPanelFlightPlanPoll()

        let hasCachedTarget = !panelStatus.panelWaypoints.isEmpty
            || (panelStatus.panelActiveLegTo != nil && panelStatus.panelActiveLegToLat != nil)
        if hasCachedTarget {
            applyImportedPanelWaypoints(from: panelStatus, isAutoSync: false)
            // Also accept an updated response if the live panel replies to our fresh poll within 4 s.
            pendingPanelImportBaselineRx = priorRx
            pendingPanelImportDeadlineMediaTime = CACurrentMediaTime() + 4.0
            return true
        }

        pendingPanelImportBaselineRx = priorRx
        pendingPanelImportDeadlineMediaTime = CACurrentMediaTime() + 4.5
        if isGarminAccessoryConnected || isConnextConnected {
            panelSyncNote = panelStatus.panelAuthenticated
                ? "Requested active flight plan from Garmin panel — awaiting FPN/RP..."
                : "Requested flight plan (handshake phase: \(panelStatus.panelPhase), rx=\(panelStatus.panelConnextRecords))..."
        } else {
            panelSyncNote = "No panel route cached yet (connect Garmin Connext or replay capture)."
        }
        return false
    }

    /// Formats `(latitudeDeg, longitudeDeg)` into Garmin `190-01007` packed `NddmmmWdddmmm` coordinates.
    private static func formatGarminPackedCoord(latDeg: Double, lonDeg: Double) -> String {
        func axis(_ deg: Double, pos: String, neg: String, width: Int) -> String {
            let hemi = deg < 0.0 ? neg : pos
            let total = Int((abs(deg) * 600.0).rounded())
            let whole = total / 600
            let tenths = total % 600
            return String(format: "%@%0\(width)d%03d", hemi, whole, tenths)
        }
        return axis(latDeg, pos: "N", neg: "S", width: 2)
            + axis(lonDeg, pos: "E", neg: "W", width: 3)
    }

    private static func formatFpnFixToken(_ wp: FlightPlanWaypoint) -> String {
        let coord = formatGarminPackedCoord(latDeg: wp.latitudeDeg, lonDeg: wp.longitudeDeg)
        let trimmed = wp.ident.trimmingCharacters(in: .whitespacesAndNewlines)
        let isCoordLabel = trimmed.isEmpty
            || trimmed.contains("/")
            || trimmed.contains(".")
            || trimmed.contains("°")
            || trimmed.contains(where: \.isWhitespace)
        let alnum = trimmed.uppercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber) }
        if isCoordLabel || alnum.isEmpty || alnum.count > 6 {
            return ":F:\(coord)"
        }
        return ":F:\(alnum),\(coord)"
    }

    /// Builds a Garmin Connext / `190-01007` GFP `FPN/RI:...` string for either `Fixes Only (:F:)`
    /// or `GFP Procedures (:DA:/:D:/:R:/:F:/:AA:/:A:/:AP:)`.
    public func buildGarminGfpFpnString(
        mode: PanelFlightPlanTransferMode? = nil
    ) -> (fpnBody: String, note: String) {
        let chosenMode = mode ?? panelTransferMode
        let primaryOnly = flightPlanWaypoints.prefix(while: { !$0.isMissedApproach })
        let wps = primaryOnly.count >= 2 ? Array(primaryOnly) : flightPlanWaypoints
        guard !wps.isEmpty else { return ("", "Empty route") }

        let hasLoadedProc = (activeDepartureProcedure != nil || activeArrivalProcedure != nil || activeApproachProcedure != nil)
        guard chosenMode == .garminGfpProcedures, hasLoadedProc else {
            let body = "FPN/RI" + wps.map { Self.formatFpnFixToken($0) }.joined()
            return (body, "Fixes Only (:F:)")
        }

        var segments: [String] = ["FPN/RI"]
        var notes: [String] = ["GFP 190-01007"]

        let depAirport = wps.first(where: { $0.kind == .airport })
        let arrAirport = wps.last(where: { $0.kind == .airport && $0.id != depAirport?.id })

        if let dep = depAirport {
            segments.append(":DA:\(dep.ident)")
        } else if let sidApt = activeDepartureProcedure?.airportIdent {
            segments.append(":DA:\(sidApt)")
        }

        var skipSidCifpFixes = false
        if let sid = activeDepartureProcedure {
            if sid.isPartial {
                notes.append("partial SID expanded as :F: fixes")
            } else {
                var dTag = sid.procedureIdent
                if let enr = sid.enrouteOrFeederTransitionIdent, !enr.isEmpty {
                    dTag += ".\(enr)"
                }
                segments.append(":D:\(dTag)")
                if let rwyRaw = sid.runwayTransitionIdent, !rwyRaw.isEmpty {
                    let cleanRwy = rwyRaw.replacingOccurrences(of: "RWY", with: "").replacingOccurrences(of: "RW", with: "")
                    segments.append(":R:\(cleanRwy)")
                }
                skipSidCifpFixes = true
            }
        }

        let skipStarCifpFixes = (activeArrivalProcedure != nil)
        let skipAppCifpFixes = (activeApproachProcedure != nil)

        for wp in wps {
            if wp.id == depAirport?.id || wp.id == arrAirport?.id {
                continue
            }
            if wp.pointKey.hasPrefix("cifp:") {
                if wp.airwayOrProcedureTag.hasPrefix("SID ") && skipSidCifpFixes { continue }
                if wp.airwayOrProcedureTag.hasPrefix("STAR ") && skipStarCifpFixes { continue }
                if !wp.airwayOrProcedureTag.hasPrefix("SID ")
                    && !wp.airwayOrProcedureTag.hasPrefix("STAR ")
                    && skipAppCifpFixes {
                    continue
                }
            }
            segments.append(Self.formatFpnFixToken(wp))
        }

        if let arr = arrAirport {
            segments.append(":AA:\(arr.ident)")
        } else if let appApt = activeApproachProcedure?.airportIdent ?? activeArrivalProcedure?.airportIdent {
            segments.append(":AA:\(appApt)")
        }

        if let star = activeArrivalProcedure {
            var aTag = star.procedureIdent
            if let enr = star.enrouteOrFeederTransitionIdent, !enr.isEmpty {
                aTag += ".\(enr)"
            }
            if let rwyRaw = star.runwayTransitionIdent, !rwyRaw.isEmpty {
                let cleanRwy = rwyRaw.replacingOccurrences(of: "RWY", with: "").replacingOccurrences(of: "RW", with: "")
                aTag += "(\(cleanRwy))"
            }
            segments.append(":A:\(aTag)")
        }

        if let app = activeApproachProcedure {
            var apTag = app.procedureIdent
            if app.isVectorsToFinal {
                notes.append("VTF (:AP:\(apTag))")
            } else if let iaf = app.enrouteOrFeederTransitionIdent, !iaf.isEmpty {
                apTag += ".\(iaf)"
            }
            segments.append(":AP:\(apTag)")
        }

        return (segments.joined(), notes.joined(separator: " · "))
    }

    /// Encodes `flightPlanWaypoints` (and optionally GFP procedures) into an `FPN/RI` packet and transmits it to the connected Garmin panel.
    @discardableResult
    public func sendPlanToPanel(mode: PanelFlightPlanTransferMode? = nil) -> [[UInt8]] {
        guard celestialBody.isEarthWgs84 else {
            panelSyncNote = "Garmin panel flight plans require WGS-84 Earth."
            return []
        }
        guard !flightPlanWaypoints.isEmpty else {
            panelSyncNote = "Add at least one waypoint before sending to panel."
            return []
        }
        let chosenMode = mode ?? panelTransferMode
        let hasLoadedProc = (activeDepartureProcedure != nil || activeArrivalProcedure != nil || activeApproachProcedure != nil)
        let jsonData: Data?
        let transferNote: String

        let primaryOnly = flightPlanWaypoints.prefix(while: { !$0.isMissedApproach })
        let exportWps = primaryOnly.count >= 2 ? Array(primaryOnly) : flightPlanWaypoints
        if chosenMode == .garminGfpProcedures, hasLoadedProc {
            let gfp = buildGarminGfpFpnString(mode: .garminGfpProcedures)
            transferNote = gfp.note
            jsonData = try? JSONSerialization.data(withJSONObject: ["fpn_body": gfp.fpnBody])
        } else {
            transferNote = chosenMode == .garminGfpProcedures ? "Fixes Only (:F:) · no procedures loaded" : "Fixes Only (:F:)"
            let payloadArray: [[String: Any]] = exportWps.map { wp in
                [
                    "ident": wp.ident,
                    "lat": wp.latitudeDeg,
                    "lon": wp.longitudeDeg,
                ]
            }
            jsonData = try? JSONSerialization.data(withJSONObject: payloadArray)
        }

        guard let jsonData else {
            panelSyncNote = "Failed to serialize flight plan waypoints."
            return []
        }
        let writes: [[UInt8]] = sessionHandle.withSession { session in
            jsonData.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                let out = flightdeck_session_write_panel_fpl_json(session, ptr, jsonData.count)
                defer { flightdeck_byte_buffer_free(out) }
                guard let outPtr = out.ptr, out.len > 0 else { return [] }
                return decodeWriteBatch(UnsafeBufferPointer(start: outPtr, count: out.len))
            }
        } ?? []

        guard !writes.isEmpty else {
            panelSyncNote = "Unable to encode FPN/RI packet for current route."
            return []
        }
        let hasLocalAltOrTurn = exportWps.contains {
            $0.altitudeConstraint.isAssigned || $0.turnType != .flyBy || $0.turnDirection != .auto
        }
        for wp in exportWps {
            recordPanelWaypointMetadata(wp)
        }
        let hasCachedSpec = hasLocalAltOrTurn
        let specCaveat = hasCachedSpec ? " · FPN/RI omits custom alt/turn (cached for sync)" : ""

        lastAutoSyncedPanelSignature = ""
        pendingPanelSendEchoUntilMediaTime = CACurrentMediaTime() + 14.0
        pendingPanelSendSentCoords = exportWps.map { ($0.latitudeDeg, $0.longitudeDeg) }
        dispatchConnextWrites(writes)
        schedulePostSendPanelPollIfConnected()
        refreshPanelAndSurveillanceStatus()
        if isGarminAccessoryConnected || isConnextConnected {
            if panelStatus.panelAuthenticated {
                panelSyncNote = "Sent \(exportWps.count) wpts (\(transferNote)\(specCaveat)) — awaiting panel confirm"
            } else {
                panelSyncNote = "Sent FPN/RI (\(transferNote)) but panel CXP auth incomplete (\(panelStatus.panelPhase)) — reconnect"
            }
        } else {
            panelSyncNote = "Encoded FPN/RI (\(transferNote)\(specCaveat)) — connect panel to transmit"
        }
        publishAutoSyncBanner(panelSyncNote)
        return writes
    }

    private func schedulePostSendPanelPollIfConnected() {
        pendingPanelSendFollowUpPollTask?.cancel()
        guard isGarminAccessoryConnected || isConnextConnected else {
            pendingPanelSendFollowUpPollTask = nil
            return
        }
        pendingPanelSendFollowUpPollTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 11_500_000_000)
            guard let self, !Task.isCancelled else { return }
            _ = self.requestPanelFlightPlanPoll()
        }
    }

    /// Loads a deterministic 3-source (`Garmin Panel` + `Hardware GDL-90` + `Internet ADS-B`) demonstration snapshot
    /// around Newark / Solberg (`KEWR -> N51`) with panel ownship (`N9758H` / `AD99B0`) auto-detected and omitted.
    public func seedMultiSourceSurveillanceDemo(continuous: Bool = false) {
        guard celestialBody.isEarthWgs84 else { return }
        demoSurveillanceTask?.cancel()
        demoSurveillanceTask = nil
        sourceMode = .connextLiveTcp
        let startMedia = CACurrentMediaTime()
        injectDemoSurveillanceTick(elapsedSec: 0.0)
        panelSyncNote = "Multi-source surveillance active (Panel + GDL-90 + Internet ADS-B)"

        guard continuous else { return }
        demoSurveillanceTask = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_500_000_000)
                guard let self, !Task.isCancelled, self.sourceMode == .connextLiveTcp else { return }
                let dt = max(CACurrentMediaTime() - startMedia, 0.0)
                self.injectDemoSurveillanceTick(elapsedSec: dt)
            }
        }
    }

    private func injectDemoSurveillanceTick(elapsedSec: Double) {
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let panelPacket = Self.buildDemoPanelPacket(elapsedSec: elapsedSec)
        _ = ingestConnextBytes(panelPacket, nowMs: nowMs)

        let gdlPacket = Self.buildDemoGdl90TrafficFrame(elapsedSec: elapsedSec)
        ingestGdl90Bytes(gdlPacket, nowMs: nowMs + 10)

        let dalLat = 40.7220 - 0.00055 * elapsedSec
        let dalLon = -74.2280 - 0.00055 * elapsedSec
        let aalLat = 40.6380 + 0.00040 * elapsedSec
        let aalLon = -74.3420 + 0.00080 * elapsedSec
        let jbuGhostLat = 40.6687 + 0.00050 * elapsedSec
        let jbuGhostLon = -74.2225 + 0.00055 * elapsedSec
        let ualLagLat = 40.6612 + 0.00035 * elapsedSec
        let ualLagLon = -74.2865 + 0.00065 * elapsedSec
        let internetJson = String(
            format: """
            {"ac":[
              {"hex":"a4b5c6","flight":"DAL402  ","lat":%.6f,"lon":%.6f,"alt_baro":4200,"gs":210.0,"track":218.0,"baro_rate":-450,"category":"A3","type":"adsb_icao","nic":9,"nac_p":9,"seen_pos":0.3},
              {"hex":"a12f88","flight":"AAL118  ","lat":%.6f,"lon":%.6f,"alt_baro":3600,"gs":195.0,"track":62.0,"baro_rate":500,"category":"A3","type":"adsb_icao","nic":9,"nac_p":10,"seen_pos":0.4},
              {"hex":"a12345","flight":"UAL1439 ","lat":%.6f,"lon":%.6f,"alt_baro":3400,"gs":195.0,"track":58.0,"baro_rate":0,"category":"A3","type":"adsb_icao","nic":8,"nac_p":9,"seen_pos":2.4},
              {"hex":"~29a104","flight":"JBU1990 ","lat":%.6f,"lon":%.6f,"alt_baro":3125,"gs":166.0,"track":48.0,"baro_rate":200,"type":"mlat","seen_pos":0.5},
              {"hex":"ad99b0","flight":"N9758H  ","lat":40.689600,"lon":-74.174500,"alt_baro":3000,"gs":122.0,"track":252.0,"category":"A1","type":"adsb_icao","nic":9,"nac_p":10,"seen_pos":0.2}
            ]}
            """,
            dalLat,
            dalLon,
            aalLat,
            aalLon,
            ualLagLat,
            ualLagLon,
            jbuGhostLat,
            jbuGhostLon
        ).data(using: .utf8) ?? Data()
        _ = ingestInternetAdsbJson(internetJson, nowMs: nowMs + 20)
        _ = stepFrame(nowMs: nowMs + 30)
        refreshPanelAndSurveillanceStatus()
    }

    /// Refreshes `panelStatus` from `flightdeck_session_panel_surveillance_json` and completes any pending `Get from Panel`.
    public func refreshPanelAndSurveillanceStatus(includeDiscovery: Bool = true) {
        lastConnextStatusRefreshMediaTime = CACurrentMediaTime()
        let rawData: Data? = sessionHandle.withSession { session in
            let buf = flightdeck_session_panel_surveillance_json(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 2 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
        guard let data = rawData,
              let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return
        }
        var next = PanelAndSurveillanceStatus()
        next.omitOwnshipAdsb = (obj["omit_ownship_adsb"] as? Bool) ?? omitOwnshipAdsb
        next.ownshipIcaoHex = (obj["ownship_icao_hex"] as? String) ?? ""
        next.ownshipCallsign = (obj["ownship_callsign"] as? String) ?? ""
        next.ownshipSource = (obj["ownship_source"] as? String) ?? "None"
        next.totalTracks = (obj["total_tracks"] as? Int) ?? 0
        next.visibleTracks = (obj["visible_tracks"] as? Int) ?? next.totalTracks
        next.ownshipPhase = (obj["ownship_phase"] as? String) ?? "NO FIX"
        next.panelTracks = (obj["panel_tracks"] as? Int) ?? 0
        next.hardwareAdsbTracks = (obj["hardware_adsb_tracks"] as? Int) ?? 0
        next.internetAdsbTracks = (obj["internet_adsb_tracks"] as? Int) ?? 0
        next.simulatedTracks = (obj["simulated_tracks"] as? Int) ?? 0
        next.omittedOwnshipTracks = (obj["omitted_ownship_tracks"] as? Int) ?? 0
        next.dedupedGhostTracks = (obj["deduped_ghost_tracks"] as? Int) ?? 0
        next.multiSourceTracks = (obj["multi_source_tracks"] as? Int) ?? 0
        next.internetAdsbRecords = (obj["internet_adsb_records"] as? NSNumber)?.uint64Value ?? 0
        next.panelPhase = (obj["panel_phase"] as? String) ?? "disconnected"
        next.panelAuthenticated = (obj["panel_authenticated"] as? Bool) ?? false
        next.panelRegistrationSent = (obj["panel_registration_sent"] as? Bool) ?? false
        next.panelConnextRecords = (obj["panel_connext_records"] as? NSNumber)?.uint64Value ?? 0
        next.panelNmeaRxCount = (obj["panel_nmea_rx_count"] as? NSNumber)?.uint64Value ?? 0
        next.panelAhrsRxCount = (obj["panel_ahrs_rx_count"] as? NSNumber)?.uint64Value ?? 0
        next.panelAhrsFormatHex = (obj["panel_ahrs_format_hex"] as? String) ?? ""
        next.panelTrafficRxCount = (obj["panel_traffic_rx_count"] as? NSNumber)?.uint64Value ?? 0
        next.panelModel = (obj["panel_model"] as? String) ?? ""
        next.panelSerial = (obj["panel_serial"] as? String) ?? ""
        next.panelFirmware = (obj["panel_firmware"] as? String) ?? ""
        next.panelPart = (obj["panel_part"] as? String) ?? ""
        next.panelRouteRxCount = (obj["panel_route_rx_count"] as? NSNumber)?.uint64Value ?? 0
        next.panelActiveLegRxCount = (obj["panel_active_leg_rx_count"] as? NSNumber)?.uint64Value ?? 0
        next.panelRouteTxCount = (obj["panel_route_tx_count"] as? NSNumber)?.uint64Value ?? 0
        next.panelLastFpnRaw = (obj["panel_last_fpn_raw"] as? String) ?? ""
        next.panelLastTxFpnRaw = (obj["panel_last_tx_fpn_raw"] as? String) ?? ""
        next.panelDepartureTag = obj["panel_departure_tag"] as? String
        next.panelArrivalTag = obj["panel_arrival_tag"] as? String
        next.panelApproachTag = obj["panel_approach_tag"] as? String

        if let rawWps = obj["panel_waypoints"] as? [[String: Any]] {
            next.panelWaypoints = rawWps.compactMap { item in
                guard let ident = item["ident"] as? String,
                      let lat = (item["lat"] as? NSNumber)?.doubleValue,
                      let lon = (item["lon"] as? NSNumber)?.doubleValue else {
                    return nil
                }
                let hasCoords = (item["has_coords"] as? Bool) ?? true
                let altRaw = item["altitude_constraint"] as? String
                return PanelWaypointSummary(
                    ident: ident,
                    latitudeDeg: lat,
                    longitudeDeg: lon,
                    hasCoords: hasCoords,
                    altitudeConstraintRaw: altRaw
                )
            }
        }
        if let legObj = obj["panel_active_leg"] as? [String: Any] {
            next.panelActiveLegFrom = legObj["from"] as? String
            next.panelActiveLegFromLat = (legObj["from_lat"] as? NSNumber)?.doubleValue
            next.panelActiveLegFromLon = (legObj["from_lon"] as? NSNumber)?.doubleValue
            next.panelActiveLegTo = legObj["to"] as? String
            next.panelActiveLegToLat = (legObj["to_lat"] as? NSNumber)?.doubleValue
            next.panelActiveLegToLon = (legObj["to_lon"] as? NSNumber)?.doubleValue
        }
        next.navSource = (obj["nav_source"] as? String) ?? "SIM"
        next.attitudeSource = (obj["attitude_source"] as? String) ?? "SIM"
        next.fusionMode = (obj["fusion_mode"] as? String) ?? attitudeFusionMode.statusCode
        next.mountCaged = (obj["mount_caged"] as? Bool) ?? false
        next.imuActive = (obj["imu_active"] as? Bool) ?? false
        next.allowDeviceGnssFallback = (obj["allow_device_gnss_fallback"] as? Bool) ?? allowDeviceGnssFallback
        if let amObj = obj["airmass_summary"] as? [String: Any] {
            next.airmassSummary = AirmassSummaryModel(
                productCount: (amObj["product_count"] as? Int) ?? 0,
                stationReportCount: (amObj["station_report_count"] as? Int) ?? 0,
                advisoryCount: (amObj["advisory_count"] as? Int) ?? 0,
                lastUpdatedUtcS: (amObj["last_updated_utc_s"] as? NSNumber)?.int64Value ?? 0,
                primarySource: (amObj["primary_source"] as? String) ?? "Planned"
            )
            if airmassSummary != next.airmassSummary {
                airmassSummary = next.airmassSummary
            }
        }
        if next != panelStatus {
            panelStatus = next
            syncDeviceSensorsActivation()
        }

        let currentRxTotal = next.panelRouteRxCount &+ next.panelActiveLegRxCount
        let hasPanelTarget = !next.panelWaypoints.isEmpty
            || (next.panelActiveLegTo != nil && next.panelActiveLegToLat != nil)
        if let baseline = pendingPanelImportBaselineRx,
           CACurrentMediaTime() <= pendingPanelImportDeadlineMediaTime,
           currentRxTotal > baseline,
           hasPanelTarget {
            pendingPanelImportBaselineRx = nil
            applyImportedPanelWaypoints(from: next, isAutoSync: false)
        } else if pendingPanelImportBaselineRx != nil,
                  CACurrentMediaTime() > pendingPanelImportDeadlineMediaTime {
            pendingPanelImportBaselineRx = nil
        }

        if confirmPendingPanelSendIfMatched(status: next) {
            if includeDiscovery && (CACurrentMediaTime() - lastDiscoveryPruneMediaTime) >= 2.0 {
                refreshDiscoveredSimulators()
            }
            return
        }
        handleAutoSyncPanelRoute(status: next)
        if includeDiscovery && (CACurrentMediaTime() - lastDiscoveryPruneMediaTime) >= 2.0 {
            refreshDiscoveredSimulators()
        }
    }

    private func confirmPendingPanelSendIfMatched(status: PanelAndSurveillanceStatus) -> Bool {
        guard CACurrentMediaTime() < pendingPanelSendEchoUntilMediaTime,
              !pendingPanelSendSentCoords.isEmpty else {
            return false
        }
        let matchesSentCoords = status.panelWaypoints.count == pendingPanelSendSentCoords.count
            && zip(status.panelWaypoints, pendingPanelSendSentCoords).allSatisfy { wp, sent in
                abs(wp.latitudeDeg - sent.lat) < 0.02 && abs(wp.longitudeDeg - sent.lon) < 0.02
            }
        guard matchesSentCoords else {
            return false
        }
        pendingPanelSendEchoUntilMediaTime = 0
        pendingPanelSendSentCoords = []
        lastAutoSyncedPanelSignature = Self.panelRouteSignature(status)
        panelSyncNote = "Panel confirmed route (\(flightPlanRouteSummary))"
        publishAutoSyncBanner(panelSyncNote)
        return true
    }

    private func handleAutoSyncPanelRoute(status: PanelAndSurveillanceStatus) {
        let livePanelActive = isGarminAccessoryConnected
            || isConnextConnected
            || (status.panelAuthenticated && sourceMode == .connextLiveTcp)
        guard autoSyncPanelRoute,
              celestialBody.isEarthWgs84,
              !isPreviewingTrack,
              livePanelActive else {
            return
        }
        let signature = Self.panelRouteSignature(status)
        guard !signature.isEmpty, signature != lastAutoSyncedPanelSignature else {
            return
        }
        if CACurrentMediaTime() < pendingPanelSendEchoUntilMediaTime {
            return
        }
        applyImportedPanelWaypoints(from: status, isAutoSync: true)
        lastAutoSyncedPanelSignature = signature
    }

    private func publishAutoSyncBanner(_ message: String) {
        lastAutoSyncedBanner = message
        lastAutoSyncedBannerGeneration &+= 1
    }

    private static func panelRouteSignature(_ status: PanelAndSurveillanceStatus) -> String {
        let wpPart = status.panelWaypoints.map {
            String(format: "%@@%.4f,%.4f", $0.ident, $0.latitudeDeg, $0.longitudeDeg)
        }.joined(separator: ">")
        let legPart: String = if let to = status.panelActiveLegTo {
            String(
                format: "%@|%.4f,%.4f",
                to,
                status.panelActiveLegToLat ?? 0.0,
                status.panelActiveLegToLon ?? 0.0
            )
        } else {
            ""
        }
        if wpPart.isEmpty && legPart.isEmpty {
            return ""
        }
        return "\(wpPart)#\(legPart)"
    }

    /// Generates a GeoJSON `FeatureCollection` with distinct **RTCA DO-317B 2D Plan-View CDTI** symbology
    /// (zoom-invariant directional notched chevrons, hollow `Other` vs. filled `Proximate`, enclosing `TA` circle / `RA` square,
    /// 60 s nose velocity vector, and unboxed above/below relative-altitude tags) versus **3D Perspective / SVS**
    /// (`alt_m` MSL-elevated 3D markers & velocity vectors without ground-level dot duplication).
    public func surveillanceTrafficGeoJson(
        hideDistantOrGround: Bool = false,
        isPlanView2D: Bool = true,
        zoom: Double = 9.5
    ) -> String {
        guard celestialBody.isEarthWgs84,
              let targets = latestFrame?.traffic,
              !targets.isEmpty else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        let earthR = max(bodyParameters.renderRadiusMeters, 6_371_000.0)
        let clampedZoom = min(max(zoom, 3.5), 17.5)
        var features: [[String: Any]] = []
        features.reserveCapacity(targets.count * 4)

        for t in targets {
            if hideDistantOrGround, (t.onGround || abs(t.relAltitudeHundredsFt) > 35) {
                continue
            }
            if isPlanView2D, t.onGround, clampedZoom < 10.5 {
                continue
            }
            guard t.latitudeDeg.isFinite, t.longitudeDeg.isFinite else { continue }
            let cosLat = max(cos(t.latitudeDeg * .pi / 180.0), 0.15)
            let threatTag: String = if t.ownshipShadow {
                "ownship_shadow"
            } else if t.onGround {
                "surface"
            } else {
                switch t.threat {
                case .resolutionAdvisory: "ra"
                case .trafficAdvisory: "ta"
                case .proximate: "proximate"
                case .other: "other"
                }
            }
            let ve = Double(t.velocityEnuMps.x)
            let vn = Double(t.velocityEnuMps.y)
            let speedMps = hypot(ve, vn)
            let hasDirection = t.trackTrueDeg != nil || speedMps >= 3.0
            let trkDeg: Double = if let trk = t.trackTrueDeg {
                Double(trk)
            } else if speedMps >= 3.0 {
                (atan2(ve, vn) * 180.0 / .pi + 360.0).truncatingRemainder(dividingBy: 360.0)
            } else {
                0.0
            }
            let trkRad = trkDeg * .pi / 180.0

            func offsetLonLat(fwdM: Double, rightM: Double) -> [Double] {
                let eastM = fwdM * sin(trkRad) + rightM * cos(trkRad)
                let northM = fwdM * cos(trkRad) - rightM * sin(trkRad)
                let pLat = t.latitudeDeg + (northM / earthR) * (180.0 / .pi)
                let pLon = t.longitudeDeg + (eastM / (earthR * cosLat)) * (180.0 / .pi)
                return [pLon, pLat]
            }

            if isPlanView2D {
                // Zoom-invariant ground metres per screen point (`~14 pt` DO-317B chevron across all zooms).
                let metersPerPt = (78_271.52 * cosLat) / pow(2.0, clampedZoom)
                let symScaleM = max(metersPerPt * (t.onGround ? 6.5 : 8.5), 12.0)

                let shapeRing: [[Double]] = if hasDirection {
                    // RTCA DO-317B notched directional arrowhead (`nose`, `right wing`, `tail notch`, `left wing`).
                    [
                        offsetLonLat(fwdM: symScaleM * 1.15, rightM: 0.0),
                        offsetLonLat(fwdM: -symScaleM * 0.85, rightM: symScaleM * 0.78),
                        offsetLonLat(fwdM: -symScaleM * 0.34, rightM: 0.0),
                        offsetLonLat(fwdM: -symScaleM * 0.85, rightM: -symScaleM * 0.78),
                        offsetLonLat(fwdM: symScaleM * 1.15, rightM: 0.0),
                    ]
                } else {
                    // Non-directional TCAS diamond when ground track is unknown.
                    [
                        offsetLonLat(fwdM: symScaleM * 0.95, rightM: 0.0),
                        offsetLonLat(fwdM: 0.0, rightM: symScaleM * 0.85),
                        offsetLonLat(fwdM: -symScaleM * 0.95, rightM: 0.0),
                        offsetLonLat(fwdM: 0.0, rightM: -symScaleM * 0.85),
                        offsetLonLat(fwdM: symScaleM * 0.95, rightM: 0.0),
                    ]
                }

                let isFilledSymbol = !t.ownshipShadow && (t.threat >= .proximate || t.onGround)
                let dirToken = hasDirection ? "dir" : "nondir"
                let vecToken = (hasDirection && speedMps >= 8.0 && !t.onGround) ? "_vec" : ""
                let iconId = "cdti:\(threatTag)_\(dirToken)\(vecToken)"

                features.append([
                    "type": "Feature",
                    "properties": [
                        "kind": "target_2d",
                        "threat": threatTag,
                        "icon_id": iconId,
                        "track_deg": trkDeg,
                    ],
                    "geometry": ["type": "Point", "coordinates": [t.longitudeDeg, t.latitudeDeg]],
                ])

                features.append([
                    "type": "Feature",
                    "properties": [
                        "kind": isFilledSymbol ? "chevron_2d_filled" : "chevron_2d_open",
                        "threat": threatTag,
                    ],
                    "geometry": isFilledSymbol
                        ? ["type": "Polygon", "coordinates": [shapeRing]]
                        : ["type": "LineString", "coordinates": shapeRing],
                ])

                // RTCA DO-317B TCAS alert enclosures (`TA` outer circle / `RA` outer square around directional chevron).
                if !t.ownshipShadow, t.threat == .trafficAdvisory {
                    features.append([
                        "type": "Feature",
                        "properties": ["kind": "ta_ring_2d", "threat": "ta"],
                        "geometry": ["type": "Point", "coordinates": [t.longitudeDeg, t.latitudeDeg]],
                    ])
                } else if !t.ownshipShadow, t.threat == .resolutionAdvisory {
                    let sq = symScaleM * 1.38
                    let northLat = (sq / earthR) * (180.0 / .pi)
                    let eastLon = (sq / (earthR * cosLat)) * (180.0 / .pi)
                    let sqRing: [[Double]] = [
                        [t.longitudeDeg - eastLon, t.latitudeDeg + northLat],
                        [t.longitudeDeg + eastLon, t.latitudeDeg + northLat],
                        [t.longitudeDeg + eastLon, t.latitudeDeg - northLat],
                        [t.longitudeDeg - eastLon, t.latitudeDeg - northLat],
                        [t.longitudeDeg - eastLon, t.latitudeDeg + northLat],
                    ]
                    features.append([
                        "type": "Feature",
                        "properties": ["kind": "ra_square_2d", "threat": "ra"],
                        "geometry": ["type": "LineString", "coordinates": sqRing],
                    ])
                }

                // 60-second ground motion trend vector projecting cleanly from the chevron nose.
                if speedMps >= 8.0, !t.onGround {
                    let nosePt = offsetLonLat(fwdM: symScaleM * 1.18, rightM: 0.0)
                    let endPt = offsetLonLat(fwdM: max(speedMps * 60.0, symScaleM * 1.8), rightM: 0.0)
                    features.append([
                        "type": "Feature",
                        "properties": ["kind": "leader_2d", "threat": threatTag],
                        "geometry": ["type": "LineString", "coordinates": [nosePt, endPt]],
                    ])
                }

                // Standard DO-317B unboxed 2D data tag (above symbol when above/co-alt, below when below ownship).
                let arrowGlyph: String = switch t.verticalTrend {
                case .climbing: "↑"
                case .descending: "↓"
                case .level: ""
                }
                let asciiTrend: String = switch t.verticalTrend {
                case .climbing: "^"
                case .descending: "v"
                case .level: ""
                }
                let altTagUnicode = t.relAltitudeHundredsFt == 0
                    ? "00\(arrowGlyph)"
                    : String(format: "%+03d%@", t.relAltitudeHundredsFt, arrowGlyph)
                let altTagAscii = t.relAltitudeHundredsFt == 0
                    ? "00\(asciiTrend)"
                    : String(format: "%+03d%@", t.relAltitudeHundredsFt, asciiTrend)
                let showCs = !t.ownshipShadow
                    && (t.threat >= .proximate || clampedZoom >= 9.0)
                    && t.callsign != t.addressHex
                let labelAbove = t.relAltitudeHundredsFt >= 0
                let label: String = if t.ownshipShadow {
                    "\(t.callsign)"
                } else if t.onGround {
                    showCs ? t.callsign : ""
                } else if showCs {
                    labelAbove ? "\(t.callsign)\n\(altTagAscii)" : "\(altTagAscii)\n\(t.callsign)"
                } else {
                    altTagAscii
                }
                let tagSpec: String = if t.ownshipShadow {
                    "cdti_tag:\(threatTag)|\(t.callsign)"
                } else if t.onGround {
                    showCs ? "cdti_tag:\(threatTag)|\(t.callsign)" : ""
                } else if showCs {
                    labelAbove
                        ? "cdti_tag:\(threatTag)|\(t.callsign)|\(altTagUnicode)"
                        : "cdti_tag:\(threatTag)|\(altTagUnicode)|\(t.callsign)"
                } else {
                    "cdti_tag:\(threatTag)|\(altTagUnicode)"
                }
                if !label.isEmpty {
                    features.append([
                        "type": "Feature",
                        "properties": [
                            "kind": labelAbove ? "label_above_2d" : "label_below_2d",
                            "threat": threatTag,
                            "callsign": t.callsign,
                            "label": label,
                            "tag_id": tagSpec,
                        ],
                        "geometry": ["type": "Point", "coordinates": [t.longitudeDeg, t.latitudeDeg]],
                    ])
                }
            } else {
                // 3D Perspective / SVS mode: upright TSO-C119d / DO-315B TCAS II symbols & altitude tags are rendered
                // viewport-upright by `PadSvsTrafficOverlay` (`60 Hz`); keep GeoJSON empty of flat-to-surface polygons.
                continue
            }
        }

        let root: [String: Any] = [
            "type": "FeatureCollection",
            "features": features,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: root),
              let str = String(data: data, encoding: .utf8) else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        return str
    }

    /// Generates the live `"ownship_state"` GeoJSON `FeatureCollection` (2D swept-wing aircraft silhouette +
    /// 60-second ground-track predictor vector, or ground reference shadow when elevated in 3D perspective).
    public func ownshipOverlayGeoJson(is3DPerspective: Bool) -> String {
        guard let own = latestFrame?.ownship,
              own.gnssValid,
              let lat = own.latitudeDeg,
              let lon = own.longitudeDeg,
              lat.isFinite,
              lon.isFinite else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        let bodyR = max(bodyParameters.renderRadiusMeters, 1_000.0)
        let gsKt = own.groundSpeedKt ?? 0.0
        let markHeading = OwnshipHeadingPolicy.headingForOwnshipMark(
            ownship: own,
            positionSource: .aircraft,
            deviceHeadingDeg: deviceSensors.latestDeviceHeading?.degrees,
            deviceHeadingIsTrue: deviceSensors.latestDeviceHeading?.isTrue ?? true
        )

        var features: [[String: Any]] = []
        if is3DPerspective {
            features.append([
                "type": "Feature",
                "properties": ["kind": "ownship_shadow_3d"],
                "geometry": ["type": "Point", "coordinates": [lon, lat]],
            ])
        } else {
            if gsKt >= 5.0, let trackDeg = own.groundTrackTrueDeg, trackDeg.isFinite {
                let distM = gsKt * 0.514444 * 60.0
                let trkRad = trackDeg * .pi / 180.0
                let cosLat = max(cos(lat * .pi / 180.0), 0.15)
                let tipLat = lat + (distM * cos(trkRad) / bodyR) * (180.0 / .pi)
                let tipLon = lon + (distM * sin(trkRad) / (bodyR * cosLat)) * (180.0 / .pi)
                features.append([
                    "type": "Feature",
                    "properties": ["kind": "ownship_vector"],
                    "geometry": ["type": "LineString", "coordinates": [[lon, lat], [tipLon, tipLat]]],
                ])
            }
            var ownProps: [String: Any] = [
                "kind": "ownship_2d",
                "heading_valid": markHeading != nil,
            ]
            if let markHeading {
                ownProps["heading_deg"] = markHeading.degrees
                ownProps["heading_source"] = markHeading.source.rawValue
            }
            features.append([
                "type": "Feature",
                "properties": ownProps,
                "geometry": ["type": "Point", "coordinates": [lon, lat]],
            ])
        }

        let root: [String: Any] = ["type": "FeatureCollection", "features": features]
        guard let data = try? JSONSerialization.data(withJSONObject: root),
              let str = String(data: data, encoding: .utf8) else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        return str
    }

    func dispatchConnextWrites(_ writes: [[UInt8]]) {
        guard !writes.isEmpty else { return }
        connextClient?.send(writes)
        garminAccessoryClient?.send(writes)
    }

    private func currentInternetAdsbCenter() -> (lat: Double, lon: Double) {
        resolvedInternetAdsbQueryCenter()
    }

    private func resolvePanelWaypointItem(
        ident rawIdent: String,
        latitudeDeg: Double,
        longitudeDeg: Double,
        hasCoords: Bool = true,
        near: FlightPlanWaypoint?
    ) -> FlightPlanWaypoint {
        let ident = rawIdent.trimmingCharacters(in: .whitespacesAndNewlines)
        if let navPt = resolveNavigationIdentifier(ident, near: near) {
            let distM = hasCoords ? RouteLegMetrics.between(
                lat1Deg: navPt.latitudeDeg,
                lon1Deg: navPt.longitudeDeg,
                lat2Deg: latitudeDeg,
                lon2Deg: longitudeDeg,
                radiusMeters: bodyParameters.renderRadiusMeters
            ).distanceMeters : 0.0
            if !hasCoords || distM <= 18_520.0 {
                return FlightPlanWaypoint(point: navPt)
            }
        }
        if isEarthNavdataUsable, let apt = lookupAirport(ident) {
            let distM = hasCoords ? RouteLegMetrics.between(
                lat1Deg: apt.latitudeDeg,
                lon1Deg: apt.longitudeDeg,
                lat2Deg: latitudeDeg,
                lon2Deg: longitudeDeg,
                radiusMeters: bodyParameters.renderRadiusMeters
            ).distanceMeters : 0.0
            if !hasCoords || distM <= 18_520.0 {
                return FlightPlanWaypoint(
                    pointKey: "apt:\(apt.code)",
                    ident: apt.code,
                    kind: .airport,
                    name: apt.municipality.isEmpty ? apt.name : "\(apt.name) · \(apt.municipality)",
                    latitudeDeg: apt.latitudeDeg,
                    longitudeDeg: apt.longitudeDeg,
                    altitudeDatumM: apt.elevationDatumM,
                    runways: apt.runways
                )
            }
        }
        let ns = latitudeDeg >= 0 ? "N" : "S"
        let ew = longitudeDeg >= 0 ? "E" : "W"
        let coordText = String(format: "%.3f%@/%.3f%@", abs(latitudeDeg), ns, abs(longitudeDeg), ew)
        let key = String(format: "panel:%@@%.5f,%.5f", ident, latitudeDeg, longitudeDeg)
        return FlightPlanWaypoint(
            pointKey: key,
            ident: ident.isEmpty ? coordText : ident,
            kind: .coordinate,
            name: "Panel User Wpt · \(coordText)",
            latitudeDeg: latitudeDeg,
            longitudeDeg: longitudeDeg
        )
    }

    private func applyImportedPanelWaypoints(from status: PanelAndSurveillanceStatus, isAutoSync: Bool) {
        let previousWaypoints = flightPlanWaypoints
        let panelWps = status.panelWaypoints
        var resolved: [FlightPlanWaypoint] = []
        resolved.reserveCapacity(panelWps.count)

        for item in panelWps {
            var wp = resolvePanelWaypointItem(
                ident: item.ident,
                latitudeDeg: item.latitudeDeg,
                longitudeDeg: item.longitudeDeg,
                hasCoords: item.hasCoords,
                near: resolved.last
            )
            // 1. Apply any wire-decoded altitude constraint emitted by enhanced FPN/RP feeds.
            if let altRaw = item.altitudeConstraintRaw,
               let parsedWireAlt = WaypointAltitudeConstraint.parse(altRaw) {
                wp.altitudeConstraint = parsedWireAlt
                wp.altitudeConstraintTag = parsedWireAlt.conciseLabel
            }

            // 2. Restore local EFB altitude constraints & Fly-Over / turn direction from either the
            // active route prior to sync or the persisted panel-sync metadata sidecar cache (<= 5 NM).
            let cachedMeta: (
                alt: WaypointAltitudeConstraint,
                turnType: WaypointTurnType,
                turnDir: WaypointTurnDirection,
                roleTag: String,
                procTag: String
            )? = if let existing = previousWaypoints.first(where: { prev in
                prev.ident.caseInsensitiveCompare(wp.ident) == .orderedSame
                    && RouteLegMetrics.between(
                        lat1Deg: prev.latitudeDeg,
                        lon1Deg: prev.longitudeDeg,
                        lat2Deg: wp.latitudeDeg,
                        lon2Deg: wp.longitudeDeg,
                        radiusMeters: bodyParameters.renderRadiusMeters
                    ).distanceMeters <= 9_260.0
            }) {
                (existing.altitudeConstraint, existing.turnType, existing.turnDirection, existing.procedureRoleTag, existing.airwayOrProcedureTag)
            } else if let cached = lookupPanelWaypointMetadata(ident: wp.ident, latDeg: wp.latitudeDeg, lonDeg: wp.longitudeDeg) {
                (cached.altitudeConstraint, cached.turnType, cached.turnDirection, cached.procedureRoleTag, cached.airwayOrProcedureTag)
            } else {
                nil
            }
            if let meta = cachedMeta {
                if !wp.altitudeConstraint.isAssigned, meta.alt.isAssigned {
                    wp.altitudeConstraint = meta.alt
                }
                wp.turnType = meta.turnType
                wp.turnDirection = meta.turnDir
                if wp.procedureRoleTag.isEmpty {
                    wp.procedureRoleTag = meta.roleTag
                }
                if wp.airwayOrProcedureTag.isEmpty {
                    wp.airwayOrProcedureTag = meta.procTag
                }
                if !wp.effectiveAltitudeDisplayTag.isEmpty {
                    wp.altitudeConstraintTag = wp.effectiveAltitudeDisplayTag
                }
            }
            resolved.append(wp)
        }

        // 3. Hydrate published CIFP procedure altitude constraints & Fly-Over flags when FPN/RP includes
        // GFP procedure tags (:D:, :A:, :AP:) from the panel navigator.
        hydratePublishedCifpMetadataFromPanel(status: status, waypoints: &resolved)

        let activeTo = status.panelActiveLegTo?.trimmingCharacters(in: .whitespacesAndNewlines)
        var targetDirectIdx: Int?
        var directToHeadline: String?

        if let activeTo, !activeTo.isEmpty {
            if let matchIdx = resolved.firstIndex(where: { wp in
                guard wp.ident.caseInsensitiveCompare(activeTo) == .orderedSame else { return false }
                if let toLat = status.panelActiveLegToLat, let toLon = status.panelActiveLegToLon {
                    let d = RouteLegMetrics.between(
                        lat1Deg: wp.latitudeDeg,
                        lon1Deg: wp.longitudeDeg,
                        lat2Deg: toLat,
                        lon2Deg: toLon,
                        radiusMeters: bodyParameters.renderRadiusMeters
                    ).distanceMeters
                    return d <= 18_520.0
                }
                return true
            }) {
                targetDirectIdx = matchIdx
            } else if let toLat = status.panelActiveLegToLat, let toLon = status.panelActiveLegToLon {
                let destWp = resolvePanelWaypointItem(
                    ident: activeTo,
                    latitudeDeg: toLat,
                    longitudeDeg: toLon,
                    near: resolved.last
                )
                if resolved.isEmpty {
                    if let activeFrom = status.panelActiveLegFrom?.trimmingCharacters(in: .whitespacesAndNewlines),
                       !activeFrom.isEmpty,
                       activeFrom.caseInsensitiveCompare("P.POS") != .orderedSame,
                       let fromLat = status.panelActiveLegFromLat,
                       let fromLon = status.panelActiveLegFromLon {
                        let fromWp = resolvePanelWaypointItem(
                            ident: activeFrom,
                            latitudeDeg: fromLat,
                            longitudeDeg: fromLon,
                            near: destWp
                        )
                        resolved = [fromWp, destWp]
                        targetDirectIdx = 1
                    } else {
                        resolved = [destWp]
                        targetDirectIdx = 0
                    }
                    directToHeadline = "Panel Direct-To \(destWp.ident)"
                } else {
                    resolved.append(destWp)
                    targetDirectIdx = resolved.count - 1
                    directToHeadline = "Panel Direct-To \(destWp.ident)"
                }
            }
        }

        guard !resolved.isEmpty else { return }
        _ = applyFlightPlanAction(
            .setWaypoints(
                resolved,
                destinationRunway: nil,
                preferredActiveId: nil,
                preferredActiveIndex: targetDirectIdx,
                resetProcedures: false
            )
        )
        if targetDirectIdx != nil, let active = flightPlanState.activeWaypoint {
            gcsState.activeGuidanceMode = "DTO \(active.ident)"
        }
        let msg = if let headline = directToHeadline, isAutoSync {
            headline
        } else if isAutoSync {
            if resolved.count == 1 {
                "Panel Direct-To \(resolved[0].ident)"
            } else {
                "Synced \(resolved.count) wpts from Garmin Panel (\(flightPlanRouteSummary))"
            }
        } else {
            "Imported \(resolved.count) wpts from panel (\(flightPlanRouteSummary))"
        }
        panelSyncNote = msg
        lastAutoSyncedPanelSignature = Self.panelRouteSignature(status)
        if isAutoSync {
            publishAutoSyncBanner(msg)
        }
    }

    private static func cleanPlistValue(_ raw: String?) -> String? {
        guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines),
              !trimmed.isEmpty,
              !trimmed.contains("$(") else {
            return nil
        }
        return trimmed
    }

    static func decodeHexBytes(_ hex: String) -> [UInt8] {
        let clean = hex.filter { !$0.isWhitespace }
        guard clean.count >= 2, clean.count.isMultiple(of: 2) else { return [] }
        var out: [UInt8] = []
        out.reserveCapacity(clean.count / 2)
        var idx = clean.startIndex
        while idx < clean.endIndex {
            let next = clean.index(idx, offsetBy: 2)
            guard let b = UInt8(clean[idx..<next], radix: 16) else { return [] }
            out.append(b)
            idx = next
        }
        return out
    }

    private static func buildDemoPanelPacket(elapsedSec: Double = 0.0) -> Data {
        func nmeaWithChecksum(_ core: String) -> [UInt8] {
            var xorVal: UInt8 = 0
            for b in core.utf8 {
                xorVal ^= b
            }
            return Array("$\(core)*\(String(format: "%02X", xorVal))\r\n".utf8)
        }
        func frameRecord(kind: UInt8, src: UInt8, svc: UInt8, sub: UInt16, body: [UInt8]) -> [UInt8] {
            let total = UInt16(8 + body.count)
            var out: [UInt8] = [
                0x01,
                UInt8(total & 0xff),
                UInt8((total >> 8) & 0xff),
                kind,
                src,
                svc,
                UInt8(sub & 0xff),
                UInt8((sub >> 8) & 0xff),
            ]
            out.append(contentsOf: body)
            return out
        }

        let gga = nmeaWithChecksum("GPGGA,160000.00,4041.37,N,07410.47,W,2,10,0.8,914.4,M,-34.0,M,,")
        let rmc = nmeaWithChecksum("GPRMC,160000.00,A,4041.37,N,07410.47,W,122.0,252.0,241126,13.0,W,D")
        var trafficBody: [UInt8] = [0x00]

        // Slot 0: Garmin panel ownship (`0xAD99B0` = `N9758H`, sentinel invalid lat `0xB7` at byte 6).
        var ownSlot = [UInt8](repeating: 0, count: 31)
        ownSlot[0] = 0xB0; ownSlot[1] = 0x99; ownSlot[2] = 0xAD; ownSlot[3] = 0x00
        ownSlot[4] = 0x00; ownSlot[5] = 0x00; ownSlot[6] = 0xB7
        ownSlot.replaceSubrange(17..<25, with: Array("N9758H  ".utf8))
        trafficBody.append(contentsOf: ownSlot)

        // Slot 1: Panel ADS-B target `UAL1439` (`0xA12345`, `40.662°N, 74.285°W`, `3,400 ft`, 195 kt @ 058°).
        func makePanelSlot(
            addrType: UInt8,
            icao: UInt32,
            latDeg: Double,
            lonDeg: Double,
            altFt: Int,
            gsKt: UInt16,
            trackDeg: Double,
            cat: UInt8,
            callsign: String
        ) -> [UInt8] {
            var s = [UInt8](repeating: 0, count: 31)
            s[0] = addrType
            s[1] = UInt8(icao & 0xff)
            s[2] = UInt8((icao >> 8) & 0xff)
            s[3] = UInt8((icao >> 16) & 0xff)
            let latRaw = Int32((latDeg / 180.0) * 8_388_608.0)
            let lonRaw = Int32((lonDeg / 180.0) * 8_388_608.0)
            withUnsafeBytes(of: latRaw.littleEndian) { s[4] = $0[0]; s[5] = $0[1]; s[6] = $0[2] }
            withUnsafeBytes(of: lonRaw.littleEndian) { s[7] = $0[0]; s[8] = $0[1]; s[9] = $0[2] }
            let altCode = UInt16((altFt + 1_000) / 25)
            s[10] = UInt8(altCode & 0xff)
            s[11] = 0xD0 | UInt8((altCode >> 8) & 0x0f)
            s[13] = UInt8(gsKt & 0xff)
            s[14] = UInt8((gsKt >> 8) & 0x0f)
            s[15] = 0x00
            s[16] = UInt8(((trackDeg.truncatingRemainder(dividingBy: 360.0)) * 256.0 / 360.0).rounded()) & 0xff
            s[17] = cat
            if !callsign.isEmpty {
                let padded = String(callsign.padding(toLength: 8, withPad: " ", startingAt: 0).prefix(8))
                s.replaceSubrange(18..<26, with: Array(padded.utf8))
            }
            s[29] = 0xff; s[30] = 0xff
            return s
        }
        trafficBody.append(contentsOf: makePanelSlot(
            addrType: 0x00,
            icao: 0xA12345,
            latDeg: 40.662 + 0.00035 * elapsedSec,
            lonDeg: -74.285 + 0.00065 * elapsedSec,
            altFt: 3_400,
            gsKt: 195,
            trackDeg: 58.0,
            cat: 3,
            callsign: "UAL1439"
        ))
        // Slot 2: FAA TIS-B track-file ghost (`addrType = 0x03`) shadowing `JBU1990` (`0xA8FCAA` on GDL-90) — suppressed by dedup!
        trafficBody.append(contentsOf: makePanelSlot(
            addrType: 0x03,
            icao: 0x331020,
            latDeg: 40.6693 + 0.00050 * elapsedSec,
            lonDeg: -74.2214 + 0.00055 * elapsedSec,
            altFt: 3_125,
            gsKt: 164,
            trackDeg: 49.0,
            cat: 0,
            callsign: ""
        ))

        // Confirmed Flight Stream AHRS `0x21` (`0x103f6403`, mag heading 265°, pitch +1.2°, roll -3.0°) + baro `0x22` (`3000 ft`).
        let scale = 32_768.0 / 180.0
        let hdgCnt = Int16((-95.0 * scale).rounded())
        let pitchCnt = Int16((1.2 * scale).rounded())
        let rollCnt = Int16((-3.0 * scale).rounded())
        var ahrsBody: [UInt8] = [0x03, 0x64, 0x3F, 0x10]
        withUnsafeBytes(of: hdgCnt.littleEndian) { ahrsBody.append(contentsOf: $0) }
        withUnsafeBytes(of: pitchCnt.littleEndian) { ahrsBody.append(contentsOf: $0) }
        withUnsafeBytes(of: rollCnt.littleEndian) { ahrsBody.append(contentsOf: $0) }
        ahrsBody.append(contentsOf: [0, 0, 0, 0, 0, 0])
        var baroBody: [UInt8] = []
        withUnsafeBytes(of: Float(3_000.0).bitPattern.littleEndian) { baroBody.append(contentsOf: $0) }

        let devInfo = Array("3.22\u{0}5GH002756\u{0}GPS 175\u{0}006-B2800-19\u{0}\u{0}".utf8)
        let fpnRoute = Array("FPN/RP:F:KEWR,N40416W074101:F:SBJ,N40350W074445:F:N51,N40350W074442".utf8)
        let fpnActive = Array("FPN/RP:ON:KEWR,N40416W074101:OF:SBJ,N40350W074445".utf8)

        var all = frameRecord(kind: 0x0C, src: 0x00, svc: 0x10, sub: 0x0000, body: [0xF0, 0x0A] + devInfo)
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x00, svc: 0x20, sub: 0x0000, body: gga))
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x00, svc: 0x20, sub: 0x0000, body: rmc))
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x00, svc: 0x21, sub: 0x0000, body: ahrsBody))
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x00, svc: 0x22, sub: 0x0000, body: baroBody))
        all.append(contentsOf: frameRecord(kind: 0x04, src: 0x02, svc: 0x30, sub: 0x0000, body: trafficBody))
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x02, svc: 0x50, sub: 0x1000, body: fpnRoute))
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x10, svc: 0x50, sub: 0x1000, body: fpnActive))
        return Data(all)
    }

    private static func buildDemoGdl90TrafficFrame(elapsedSec: Double = 0.0) -> Data {
        func gdlCrc(_ block: [UInt8]) -> UInt16 {
            var crc: UInt16 = 0
            for byte in block {
                let hi = UInt8((crc >> 8) & 0xff)
                var poly = UInt16(hi) << 8
                for _ in 0..<8 {
                    poly = ((poly & 0x8000) != 0) ? ((poly << 1) ^ 0x1021) : (poly << 1)
                }
                crc = poly ^ (crc << 8) ^ UInt16(byte)
            }
            return crc
        }
        var p = [UInt8](repeating: 0, count: 27)
        p[0] = 0x10 // traffic_alert = 1 (TA), ICAO address
        p[1] = 0xA8; p[2] = 0xFC; p[3] = 0xAA
        let jbuLat = 40.6690 + 0.00050 * elapsedSec
        let jbuLon = -74.2220 + 0.00055 * elapsedSec
        let latRaw = UInt32(bitPattern: Int32((jbuLat * 8_388_608.0 / 180.0).rounded())) & 0x00FF_FFFF
        let lonRaw = UInt32(bitPattern: Int32((jbuLon * 8_388_608.0 / 180.0).rounded())) & 0x00FF_FFFF
        p[4] = UInt8((latRaw >> 16) & 0xff); p[5] = UInt8((latRaw >> 8) & 0xff); p[6] = UInt8(latRaw & 0xff)
        p[7] = UInt8((lonRaw >> 16) & 0xff); p[8] = UInt8((lonRaw >> 8) & 0xff); p[9] = UInt8(lonRaw & 0xff)
        let altCode = UInt16((3_100 + 1_000) / 25)
        p[10] = UInt8((altCode >> 4) & 0xff)
        p[11] = UInt8(((altCode & 0x0f) << 4) | 0x09)
        p[12] = 0x99
        let hsKt: UInt16 = 165
        let vsCode = UInt16(bitPattern: Int16(200 / 64)) & 0x0FFF
        p[13] = UInt8((hsKt >> 4) & 0xff)
        p[14] = UInt8(((hsKt & 0x0f) << 4) | ((vsCode >> 8) & 0x0f))
        p[15] = UInt8(vsCode & 0xff)
        p[16] = UInt8((48.0 * 256.0 / 360.0).rounded())
        p[17] = 3
        p.replaceSubrange(18..<26, with: Array("JBU1990 ".utf8))
        var block = [UInt8(0x14)] + p
        let crc = gdlCrc(block)
        block.append(UInt8(crc & 0xff))
        block.append(UInt8((crc >> 8) & 0xff))
        var framed: [UInt8] = [0x7E]
        for b in block {
            if b == 0x7E || b == 0x7D {
                framed.append(0x7D)
                framed.append(b ^ 0x20)
            } else {
                framed.append(b)
            }
        }
        framed.append(0x7E)
        return Data(framed)
    }

    private static func buildGnssOnlyGarmin175Record(
        latDeg: Double,
        lonDeg: Double,
        altM: Double,
        gsKt: Double,
        trackDeg: Double,
        elapsedSec: Double
    ) -> Data {
        func nmeaWithChecksum(_ core: String) -> [UInt8] {
            var xorVal: UInt8 = 0
            for b in core.utf8 { xorVal ^= b }
            return Array("$\(core)*\(String(format: "%02X", xorVal))\r\n".utf8)
        }
        func frameRecord(kind: UInt8, src: UInt8, svc: UInt8, sub: UInt16, body: [UInt8]) -> [UInt8] {
            let total = UInt16(8 + body.count)
            return [
                0x01,
                UInt8(total & 0xff),
                UInt8((total >> 8) & 0xff),
                kind, src, svc,
                UInt8(sub & 0xff),
                UInt8((sub >> 8) & 0xff),
            ] + body
        }

        let ns = latDeg >= 0 ? "N" : "S"
        let ew = lonDeg >= 0 ? "E" : "W"
        let absLat = abs(latDeg)
        let latDegPart = Int(absLat.rounded(.down))
        let latMinPart = (absLat - Double(latDegPart)) * 60.0
        let absLon = abs(lonDeg)
        let lonDegPart = Int(absLon.rounded(.down))
        let lonMinPart = (absLon - Double(lonDegPart)) * 60.0

        let ggaStr = String(
            format: "GPGGA,160000.00,%02d%07.4f,%@,%03d%07.4f,%@,2,11,0.7,%.1f,M,-34.0,M,,",
            latDegPart, latMinPart, ns, lonDegPart, lonMinPart, ew, altM
        )
        let rmcStr = String(
            format: "GPRMC,160000.00,A,%02d%07.4f,%@,%03d%07.4f,%@,%.1f,%.2f,241126,13.0,W,D",
            latDegPart, latMinPart, ns, lonDegPart, lonMinPart, ew, gsKt, trackDeg.truncatingRemainder(dividingBy: 360.0)
        )
        let gga = nmeaWithChecksum(ggaStr)
        let rmc = nmeaWithChecksum(rmcStr)

        var trafficBody: [UInt8] = [0x00]
        var ownSlot = [UInt8](repeating: 0, count: 31)
        ownSlot[0] = 0xB0; ownSlot[1] = 0x99; ownSlot[2] = 0xAD; ownSlot[6] = 0xB7
        ownSlot.replaceSubrange(17..<25, with: Array("N9758H  ".utf8))
        trafficBody.append(contentsOf: ownSlot)

        // Forward traffic target `DAL418` ahead-left of KEWR final (`2,600 ft`, `+500 ft` above ownship, Proximate/TA).
        var slot = [UInt8](repeating: 0, count: 31)
        slot[0] = 0x45; slot[1] = 0x23; slot[2] = 0xA1; slot[3] = 0x00
        let tLat = 40.708 + 0.00025 * elapsedSec
        let tLon = -74.155 + 0.00035 * elapsedSec
        let latRaw = Int32((tLat * 8_388_608.0 / 180.0).rounded())
        let lonRaw = Int32((tLon * 8_388_608.0 / 180.0).rounded())
        withUnsafeBytes(of: latRaw.littleEndian) { slot[4] = $0[0]; slot[5] = $0[1]; slot[6] = $0[2] }
        withUnsafeBytes(of: lonRaw.littleEndian) { slot[7] = $0[0]; slot[8] = $0[1]; slot[9] = $0[2] }
        let altCode = UInt16((2_500 + 1_000) / 25)
        slot[10] = UInt8(altCode & 0xff)
        slot[11] = 0xD0 | UInt8((altCode >> 8) & 0x0f)
        slot[13] = 155
        slot[16] = UInt8((38.0 * 256.0 / 360.0).rounded())
        slot[17] = 3
        slot.replaceSubrange(18..<26, with: Array("DAL418  ".utf8))
        slot[29] = 0xff; slot[30] = 0xff
        trafficBody.append(contentsOf: slot)

        let devInfo = Array("3.22\u{0}5GH002756\u{0}GPS 175\u{0}006-B2800-19\u{0}\u{0}".utf8)
        let fpnRoute = Array("FPN/RP:F:N51,N40350W074442:F:KEWR,N40416W074101".utf8)
        var all = frameRecord(kind: 0x0C, src: 0x00, svc: 0x10, sub: 0x0000, body: [0xF0, 0x0A] + devInfo)
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x00, svc: 0x20, sub: 0x0000, body: gga))
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x00, svc: 0x20, sub: 0x0000, body: rmc))
        // Deliberately NO `svc: 0x21` AHRS packet — authentic Garmin `GPS 175` GNSS-only navigator!
        all.append(contentsOf: frameRecord(kind: 0x04, src: 0x02, svc: 0x30, sub: 0x0000, body: trafficBody))
        all.append(contentsOf: frameRecord(kind: 0x0C, src: 0x02, svc: 0x50, sub: 0x1000, body: fpnRoute))
        return Data(all)
    }

    // MARK: - Persistent Panel Sync Sidecar Cache & CIFP Procedure Hydration

    private static let panelMetadataCacheKey = "com.sokolysystems.flightdeck.panelWaypointMetadataCache.v1"

    static func loadPanelMetadataCache() -> [String: CachedWaypointRouteMetadata] {
        guard let data = UserDefaults.standard.data(forKey: panelMetadataCacheKey),
              let decoded = try? JSONDecoder().decode([String: CachedWaypointRouteMetadata].self, from: data) else {
            return [:]
        }
        return decoded
    }

    func persistPanelMetadataCache() {
        if panelWaypointMetadataCache.count > 256 {
            let sorted = panelWaypointMetadataCache.sorted { $0.value.updatedAtUnix > $1.value.updatedAtUnix }
            panelWaypointMetadataCache = Dictionary(uniqueKeysWithValues: sorted.prefix(192).map { ($0.key, $0.value) })
        }
        if let encoded = try? JSONEncoder().encode(panelWaypointMetadataCache) {
            UserDefaults.standard.set(encoded, forKey: Self.panelMetadataCacheKey)
        }
    }

    static func metadataCacheKey(ident: String, latDeg: Double, lonDeg: Double) -> String {
        let latBucket = Int((latDeg * 20.0).rounded())
        let lonBucket = Int((lonDeg * 20.0).rounded())
        return "\(ident.trimmingCharacters(in: .whitespacesAndNewlines).uppercased())@\(latBucket),\(lonBucket)"
    }

    func recordPanelWaypointMetadata(_ wp: FlightPlanWaypoint) {
        let hasMetadata = wp.altitudeConstraint.isAssigned
            || wp.turnType != .flyBy
            || wp.turnDirection != .auto
            || !wp.procedureRoleTag.isEmpty
            || !wp.airwayOrProcedureTag.isEmpty
        let key = Self.metadataCacheKey(ident: wp.ident, latDeg: wp.latitudeDeg, lonDeg: wp.longitudeDeg)
        if !hasMetadata {
            if panelWaypointMetadataCache.removeValue(forKey: key) != nil {
                persistPanelMetadataCache()
            }
            return
        }
        panelWaypointMetadataCache[key] = CachedWaypointRouteMetadata(
            ident: wp.ident.uppercased(),
            latitudeDeg: wp.latitudeDeg,
            longitudeDeg: wp.longitudeDeg,
            altitudeConstraint: wp.altitudeConstraint,
            turnType: wp.turnType,
            turnDirection: wp.turnDirection,
            procedureRoleTag: wp.procedureRoleTag,
            airwayOrProcedureTag: wp.airwayOrProcedureTag,
            updatedAtUnix: Date().timeIntervalSince1970
        )
        persistPanelMetadataCache()
    }

    func lookupPanelWaypointMetadata(ident: String, latDeg: Double, lonDeg: Double) -> CachedWaypointRouteMetadata? {
        let upperIdent = ident.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        guard !upperIdent.isEmpty else { return nil }
        let directKey = Self.metadataCacheKey(ident: upperIdent, latDeg: latDeg, lonDeg: lonDeg)
        if let hit = panelWaypointMetadataCache[directKey] {
            return hit
        }
        return panelWaypointMetadataCache.values.first { entry in
            guard entry.ident == upperIdent else { return false }
            let dist = RouteLegMetrics.between(
                lat1Deg: entry.latitudeDeg,
                lon1Deg: entry.longitudeDeg,
                lat2Deg: latDeg,
                lon2Deg: lonDeg,
                radiusMeters: bodyParameters.renderRadiusMeters
            ).distanceMeters
            return dist <= 9_260.0
        }
    }

    private func hydratePublishedCifpMetadataFromPanel(
        status: PanelAndSurveillanceStatus,
        waypoints: inout [FlightPlanWaypoint]
    ) {
        guard let db = activeCifpDatabase, !waypoints.isEmpty else { return }

        let depAirport = waypoints.first(where: { $0.kind == .airport })?.ident
        let arrAirport = waypoints.last(where: { $0.kind == .airport })?.ident

        func hydrateFromAssembled(_ proc: CifpProcedureSummary, _ assembled: CifpAssembledProcedure) {
            let selection = LoadedProcedureSelection(
                kind: proc.kind,
                airportIdent: proc.airportIdent,
                procedureIdent: proc.procedureIdent,
                humanTitle: proc.humanTitle,
                shortBadge: proc.shortBadge,
                runwayTransitionIdent: nil,
                enrouteOrFeederTransitionIdent: nil,
                isVectorsToFinal: assembled.isVectorsToFinal,
                partialStartFixIdent: nil,
                partialExitFixIdent: nil,
                includeMissedApproach: false,
                isPartial: false,
                hasVectorLegs: assembled.hasVectorLegs,
                vtfFafIdent: assembled.vtfFafIdent,
                vtfFafLatDeg: assembled.vtfFafLatDeg,
                vtfFafLonDeg: assembled.vtfFafLonDeg,
                vtfInboundCourseTrueDeg: assembled.vtfInboundCourseTrueDeg
            )
            switch proc.kind {
            case .sid: activeDepartureProcedure = selection
            case .star: activeArrivalProcedure = selection
            case .approach: activeApproachProcedure = selection
            }

            for idx in waypoints.indices {
                if let match = assembled.waypoints.first(where: { cwp in
                    cwp.ident.caseInsensitiveCompare(waypoints[idx].ident) == .orderedSame
                }) {
                    if !waypoints[idx].altitudeConstraint.isAssigned, match.altitudeConstraint.isAssigned {
                        waypoints[idx].altitudeConstraint = match.altitudeConstraint
                    }
                    if waypoints[idx].altitudeConstraintTag.isEmpty, !match.altitudeConstraintTag.isEmpty {
                        waypoints[idx].altitudeConstraintTag = match.altitudeConstraintTag
                    }
                    if waypoints[idx].turnType == .flyBy, match.turnType != .flyBy {
                        waypoints[idx].turnType = match.turnType
                    }
                    if waypoints[idx].procedureRoleTag.isEmpty, !match.procedureRoleTag.isEmpty {
                        waypoints[idx].procedureRoleTag = match.procedureRoleTag
                    }
                    if waypoints[idx].airwayOrProcedureTag.isEmpty, !match.airwayOrProcedureTag.isEmpty {
                        waypoints[idx].airwayOrProcedureTag = match.airwayOrProcedureTag
                    }
                    if !waypoints[idx].effectiveAltitudeDisplayTag.isEmpty {
                        waypoints[idx].altitudeConstraintTag = waypoints[idx].effectiveAltitudeDisplayTag
                    }
                }
            }
        }

        if let depTag = status.panelDepartureTag, let apt = depAirport {
            let procIdent = depTag.split(separator: " ").first.map(String.init) ?? depTag
            let baseId = procIdent.split(separator: ".").first.map(String.init) ?? procIdent
            let enr = procIdent.split(separator: ".").dropFirst().first.map(String.init)
            if let proc = db.procedures(forAirport: apt, kind: .sid).first(where: { $0.procedureIdent == baseId }) {
                let assembled = db.assembleProcedure(for: proc, enrouteOrFeederTransitionIdent: enr)
                hydrateFromAssembled(proc, assembled)
            }
        }

        if let arrTag = status.panelArrivalTag, let apt = arrAirport {
            let cleanBase = arrTag.split(separator: "(").first.map(String.init) ?? arrTag
            let baseId = cleanBase.split(separator: ".").first.map(String.init) ?? cleanBase
            let enr = cleanBase.split(separator: ".").dropFirst().first.map(String.init)
            if let proc = db.procedures(forAirport: apt, kind: .star).first(where: { $0.procedureIdent == baseId }) {
                let assembled = db.assembleProcedure(for: proc, enrouteOrFeederTransitionIdent: enr)
                hydrateFromAssembled(proc, assembled)
            }
        }

        if let appTag = status.panelApproachTag, let apt = arrAirport {
            let parts = appTag.split(separator: ".").map(String.init)
            let baseId = parts.first ?? appTag
            let iaf = parts.count > 1 ? parts[1] : nil
            if let proc = db.procedures(forAirport: apt, kind: .approach).first(where: { $0.procedureIdent == baseId }) {
                let assembled = db.assembleProcedure(
                    for: proc,
                    enrouteOrFeederTransitionIdent: iaf,
                    isVectorsToFinal: (iaf == nil)
                )
                hydrateFromAssembled(proc, assembled)
            }
        }
    }

    /// Feeds one UDP `:63093` simulator beacon into Rust FFI and updates `discoveredSimulators`.
    @discardableResult
    public func ingestDiscoveryBeacon(
        _ data: Data,
        senderAddress: String,
        nowMs: UInt64? = nil
    ) -> Bool {
        let ts = nowMs ?? UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let senderBytes = Array(senderAddress.utf8)
        let accepted: Bool = sessionHandle.withSession { session in
            data.withUnsafeBytes { rawBuf in
                senderBytes.withUnsafeBufferPointer { senderBuf in
                    let dataPtr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                    return flightdeck_session_ingest_discovery_beacon(
                        session,
                        dataPtr,
                        data.count,
                        senderBuf.baseAddress,
                        senderBytes.count,
                        ts
                    )
                }
            }
        } ?? false
        refreshDiscoveredSimulators(nowMs: ts)
        return accepted
    }

    /// Refreshes `discoveredSimulators` from Rust FFI (including TTL pruning) and triggers zero-setup auto-connect.
    public func refreshDiscoveredSimulators(nowMs: UInt64? = nil) {
        lastDiscoveryPruneMediaTime = CACurrentMediaTime()
        let ts = nowMs ?? UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let jsonData: Data? = sessionHandle.withSession { session in
            let buf = flightdeck_session_discovered_panels_json(session, ts)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
        let decoded: [DiscoveredSimulatorPanel]
        if let jsonData,
           let list = try? JSONDecoder().decode([DiscoveredSimulatorPanel].self, from: jsonData) {
            decoded = list
        } else {
            decoded = []
        }
        if decoded != discoveredSimulators {
            discoveredSimulators = decoded
        }
        let nowMedia = CACurrentMediaTime()
        if autoConnectSimulator,
           !isConnextConnected,
           !isConnextConnecting,
           !isGarminAccessoryConnected,
           !isPreviewingTrack,
           !userManuallyDisconnectedSimulator,
           decoded.count == 1,
           let only = decoded.first,
           only.connextPort > 0 {
            let endpoint = "\(only.address):\(only.connextPort)"
            if endpoint != lastAutoConnectEndpoint || (nowMedia - lastAutoConnectAttemptMediaTime) >= 3.0 {
                connectDiscoveredSimulator(only)
            }
        }
    }

    /// Connects Connext TCP + GDL-90/X-Plane UDP to a discovered LAN simulator endpoint cleanly.
    public func connectDiscoveredSimulator(_ sim: DiscoveredSimulatorPanel) {
        let nowMedia = CACurrentMediaTime()
        userManuallyDisconnectedSimulator = false
        lastAutoConnectAttemptMediaTime = nowMedia
        if gdl90Port != sim.gdl90Port {
            gdl90Port = sim.gdl90Port
            foreflightPresenceBroadcaster?.updateGdl90Port(sim.gdl90Port)
        }
        let label = "\(sim.host) (\(sim.vehicle))"
        if connectedSimulatorLabel != label { connectedSimulatorLabel = label }
        if !isGdl90Listening {
            gdl90Listener?.start(port: sim.gdl90Port)
        }
        if !isXPlaneUdpListening {
            xplaneUdpListener?.start(port: xplaneUdpPort)
        }
        guard sim.connextPort > 0 else {
            isConnextConnecting = false
            lastAutoConnectEndpoint = "\(sim.address):\(sim.gdl90Port)"
            if sourceMode != .gdl90LiveUdp { sourceMode = .gdl90LiveUdp }
            return
        }
        isConnextConnecting = true
        lastAutoConnectEndpoint = "\(sim.address):\(sim.connextPort)"
        if connextHost != sim.address { connextHost = sim.address }
        if connextPort != sim.connextPort { connextPort = sim.connextPort }
        if sourceMode != .connextLiveTcp { sourceMode = .connextLiveTcp }
        connextClient?.connect(host: sim.address, port: sim.connextPort)
    }
}

struct CachedWaypointRouteMetadata: Codable, Equatable, Sendable {
    let ident: String
    let latitudeDeg: Double
    let longitudeDeg: Double
    let altitudeConstraint: WaypointAltitudeConstraint
    let turnType: WaypointTurnType
    let turnDirection: WaypointTurnDirection
    let procedureRoleTag: String
    let airwayOrProcedureTag: String
    let updatedAtUnix: Double
}
