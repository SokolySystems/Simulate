import CryptoKit
import Foundation
import IndicateAppleDisplay
import Network
import RealityKit
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("FlightDeckKit End-to-End Bridge, Explicit Body, RealityKit & Indicate Suite")
struct FlightDeckKitTests {
    @Test("Digital Crown blend preserves >= 15% real-world passthrough across full range")
    func crownPassthroughFloor() {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        for raw in stride(from: Float(-0.2), through: Float(1.3), by: 0.15) {
            controller.crownTurn = raw
            let frame = controller.stepFrame(nowMs: 1_000)
            #expect(frame != nil)
            if let blend = frame?.blend {
                #expect(blend.passthroughFraction >= SvsBlendWeights.minPassthroughFraction - 1e-5)
                #expect(blend.virtualTerrainOpacity <= SvsBlendWeights.maxVirtualOpacity + 1e-5)
            }
        }
    }

    private static func bundledCycleDates(in store: AeroDataPackStore) -> (
        airacCode: String,
        validMidUtc: Date,
        pre28dValid56dUtc: Date,
        allExpiredUtc: Date
    )? {
        guard let nasr = store.installedPacks.first(where: { $0.authority == .faaNasrWaypoints }) else {
            return nil
        }
        let sec = store.installedPacks.first(where: { $0.authority == .faaVfrSectional })
        let validMid = Date(
            timeIntervalSince1970: 0.5 * (nasr.effectiveFromUtc.timeIntervalSince1970 + nasr.effectiveUntilUtc.timeIntervalSince1970)
        )
        let pre28dValid56d: Date
        let allExpired: Date
        if let sec {
            if sec.effectiveFromUtc < nasr.effectiveFromUtc {
                pre28dValid56d = Date(
                    timeIntervalSince1970: 0.5 * (sec.effectiveFromUtc.timeIntervalSince1970 + nasr.effectiveFromUtc.timeIntervalSince1970)
                )
            } else {
                pre28dValid56d = Date(
                    timeIntervalSince1970: 0.5 * (nasr.effectiveUntilUtc.timeIntervalSince1970 + sec.effectiveUntilUtc.timeIntervalSince1970)
                )
            }
            allExpired = max(nasr.effectiveUntilUtc, sec.effectiveUntilUtc).addingTimeInterval(86_400)
        } else {
            pre28dValid56d = nasr.effectiveUntilUtc.addingTimeInterval(14 * 86_400)
            allExpired = nasr.effectiveUntilUtc.addingTimeInterval(35 * 86_400)
        }
        return (nasr.airacCode, validMid, pre28dValid56d, allExpired)
    }

    private static func makeActiveCycleStore(tempDir: URL) -> AeroDataPackStore {
        let store = AeroDataPackStore(storeDirectory: tempDir)
        if let dates = bundledCycleDates(in: store) {
            store.setReferenceUtcOverride(dates.validMidUtc)
        }
        return store
    }

    private static func decodeHex(_ hex: String) -> Data {
        var bytes = Data()
        bytes.reserveCapacity(hex.count / 2)
        var idx = hex.startIndex
        while idx < hex.endIndex {
            let next = hex.index(idx, offsetBy: 2, limitedBy: hex.endIndex) ?? hex.endIndex
            if let byte = UInt8(hex[idx..<next], radix: 16) {
                bytes.append(byte)
            }
            idx = next
        }
        return bytes
    }

    @Test("Connext real-session packets decode 47N ownship, traffic callsigns, and honest missing IAS/VSI")
    func connextHardwareCaptureReplay() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.sourceMode = .connextLiveTcp
        let handshake = Self.decodeHex("010f00020000000000000000000114")
        _ = controller.ingestConnextBytes(handshake, nowMs: 0)
        let boot = controller.stepFrame(nowMs: 0)
        #expect(boot?.ownship.gnssValid == false)

        let devInfo = Self.decodeHex("012f000c00100000f00a332e3232003547483030323735360047505320313735003030362d42323830302d31390000")
        let telem = Self.decodeHex("010c000c00220000000040430159000c002000002447504747412c3035353731392e38302c343033312e3630323733372c4e2c30373433352e3736373737352c572c322c31342c30302e382c30303032342e382c4d2c303033332e372c4d2c2c2a34390d0a0118000c0021000000000000000000000000000000000109000c102100000001a4000c02300000006c89a1a9d11c30f4ca2f000000008000004e3139383830202000fbffffff0400a8fcaa41b01c09cbca3fd1001c61fe13034a42553139393000008d05ffff00aa430c43c71c3835cb39d10020510271034457493233363300005d05ffff00ea60a35f361da495cabfd300a7e1ff510541544e3333343500007e12ffff00214b3c33661c6febc99fd500ebf1ff2905444c48343939000000381cffff010e000c0250001046504e2f5250010e000c1050001046504e2f5250")
        let fpl = Self.decodeHex("015f000c0250001046504e2f52503a463a34374e2c4e3430333135573037343335393a463a53424a2c4e3430333530573037343434353a463a4a464b2c4e3430333830573037333436333a463a4b4d54502c4e3431303436573037313535320138000c1050001046504e2f52503a4f4e3a34374e2c4e3430333135573037343335393a4f463a53424a2c4e343033353057303734343435")
        _ = controller.ingestConnextBytes(devInfo, nowMs: 2_002)
        _ = controller.ingestConnextBytes(telem, nowMs: 2_158)
        let telemSnap = controller.stepFrame(nowMs: 2_200)
        #expect(telemSnap?.ownship.indicatedAirspeedKt == nil)
        #expect(telemSnap?.ownship.verticalSpeedFpm == nil)

        _ = controller.ingestConnextBytes(fpl, nowMs: 5_000)
        let snap = controller.stepFrame(nowMs: 5_100)
        #expect(snap != nil)
        #expect(snap?.ownship.gnssValid == true)
        #expect(snap?.ownship.callsign == "N19880")
        #expect(snap?.ownship.indicatedAirspeedKt == nil)
        #expect(snap?.ownship.activeLeg == "47N → SBJ")

        let callsigns = Set(snap?.traffic.map(\.callsign) ?? [])
        #expect(callsigns.contains("JBU1990"))
        #expect(callsigns.contains("DWI2363"))
        #expect(callsigns.contains("ATN3345"))
        #expect(callsigns.contains("DLH499"))
    }

    @Test("Explicit lunar IAU body suppresses Earth NASR/WMM/ADS-B and evaluates vacuum starfield")
    func explicitLunarBodyNeverAssumesEarth() {
        let controller = FlightDeckController(body: .moonIauSphere)
        #expect(controller.celestialBody == .moonIauSphere)
        #expect(!controller.bodyParameters.isEarthWgs84)
        #expect(!controller.bodyParameters.hasAtmosphere)
        #expect(abs(controller.bodyParameters.renderRadiusMeters - 1_737_400.0) < 1.0)
        #expect(abs(controller.bodyParameters.surfaceGravityMps2 - 1.62) < 0.05)

        let frame = controller.stepFrame(nowMs: 2_000)
        #expect(frame != nil)
        #expect(frame?.airspaces.isEmpty == true)
        #expect(frame?.traffic.isEmpty == true)
        #expect(frame?.ownship.magneticHeadingDeg == nil)

        let sky = controller.evaluateSky(
            utcUnixSeconds: 1_788_134_400.0,
            fallbackLatitudeDeg: 0.674,
            fallbackLongitudeDeg: 23.473,
            fallbackAltitudeDatumM: 1_200.0
        )
        #expect(!sky.atmosphere)
        #expect(!sky.hasMoon)
        #expect(sky.starCount > 1_000)

        let hudOut = controller.hudDisplay.renderBlocking(pixelWidth: 960, pixelHeight: 720, nowMs: 2_100)
        #expect(!hudOut.showingFailure)
    }

    @Test("RealityKit scene materializes terrain, airspace curtains, traffic callsigns & HWD strokes, and Indicate displays paint cleanly")
    @MainActor
    func realitySceneAndIndicatePanelsPaint() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.crownTurn = 1.0
        controller.seedMultiSourceSurveillanceDemo()

        let frame = try #require(controller.latestFrame)
        #expect(!frame.terrain.positionsEnuM.isEmpty)
        #expect(!frame.airspaces.isEmpty)
        #expect(frame.traffic.contains { $0.callsign == "JBU1990" })
        #expect(!frame.instruments.hwd3dStrokesEnu.isEmpty)

        let scene = SvsRealityScene()
        scene.update(with: frame, designatedTrackId: frame.traffic.first?.trackId)
        #expect(!scene.rootEntity.children.isEmpty)

        let dispMs = max(ProcessInfo.processInfo.systemUptime * 1000.0, 0.0) + 500.0
        let pfdOut = controller.pfdDisplay.renderBlocking(pixelWidth: 480, pixelHeight: 360, nowMs: dispMs)
        #expect(!pfdOut.showingFailure)
        #expect(pfdOut.image != nil)

        let hsiOut = controller.hsiDisplay.renderBlocking(pixelWidth: 480, pixelHeight: 360, nowMs: dispMs)
        #expect(!hsiOut.showingFailure)

        let hudOut = controller.hudDisplay.renderBlocking(pixelWidth: 960, pixelHeight: 720, nowMs: dispMs)
        #expect(!hudOut.showingFailure)

        let hwdOut = controller.hwdOverlayDisplay.renderBlocking(pixelWidth: 1200, pixelHeight: 600, nowMs: dispMs)
        #expect(!hwdOut.showingFailure)

        let volOut = controller.terrainVolumeDisplay.render(nowMs: dispMs)
        #expect(!volOut.showingFailure)
    }

    @Test("Distinct celestial bodies, vertical datum separation, AirportDatabase FPL, and GCS lease gating")
    func distinctBodiesFlightPlanAndGcsLeaseGating() throws {
        #expect(PrimaryCelestialBody.allCases == [.earth, .moon, .mars])
        #expect(CelestialBody.resolve(primary: .earth, earthVerticalDatum: .egm96Msl) == .earthWgs84Egm96)
        #expect(CelestialBody.resolve(primary: .earth, earthVerticalDatum: .wgs84Hae) == .earthWgs84Ellipsoid)
        #expect(CelestialBody.earthWgs84Egm96.abbrevLabel == "EARTH")
        #expect(CelestialBody.earthWgs84Ellipsoid.abbrevLabel == "EARTH")
        #expect(CelestialBody.moonIauSphere.abbrevLabel == "MOON")
        #expect(CelestialBody.marsIauSpheroid.abbrevLabel == "MARS")

        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        #expect(controller.flightPlanRouteSummary == "KEWR → N51")

        let hsv = controller.lookupAirport("KHSV")
        #expect(hsv?.code == "KHSV")
        #expect((hsv?.runways.isEmpty ?? true) == false)

        controller.setFlightPlanCodes(["KMEM", "KHSV", "KATL"])
        #expect(controller.flightPlanRouteSummary == "KMEM → KHSV → KATL")
        #expect(controller.totalFlightPlanDistanceNm > 250.0)
        #expect(controller.flightPlanGeoJson().contains("active_leg"))

        // Passive ADS-B links never allow GCS actuation even if toggled.
        controller.selectReceiverFamily(.wifiGdl90)
        #expect(!controller.executeGcsCommand("HOLD"))
        controller.selectReceiverFamily(.usbAdsBStub)
        #expect(!controller.executeGcsCommand("RTL"))

        // Sokoly GCS link requires explicit Control Lease before actuation.
        controller.selectReceiverFamily(.sokolyGcsTcp)
        #expect(!controller.executeGcsCommand("HOLD"))
        controller.gcsState.hasControlLease = true
        #expect(controller.executeGcsCommand("HOLD"))

        controller.setCameraViewPose(
            active: true,
            latitudeDeg: 40.5965,
            longitudeDeg: -74.7239,
            altitudeDatumM: 122.0,
            trueHeadingDeg: 210.0,
            pitchDeg: -0.6,
            rollDeg: 0.0,
            demDatumM: 58.0
        )
        _ = controller.stepFrame(nowMs: 3_000)

        let wideHud = controller.hudDisplay.renderBlocking(pixelWidth: 2200, pixelHeight: 1480, nowMs: 3_050)
        #expect(!wideHud.showingFailure)
        #expect(wideHud.image != nil)

        let earthJson = controller.runwaysGeoJson(centerLatitudeDeg: 33.6407, centerLongitudeDeg: -84.4277, radiusKm: 40.0)
        #expect(earthJson.contains("KATL"))

        controller.setPrimaryBody(.moon)
        #expect(controller.flightPlanWaypoints.isEmpty)
        let moonJson = controller.runwaysGeoJson(centerLatitudeDeg: 0.674, centerLongitudeDeg: 23.473, radiusKm: 40.0)
        #expect(moonJson == "{\"type\":\"FeatureCollection\",\"features\":[]}")
    }

    @Test("Multi-type NASR waypoints, strict ASCII-only route sanitizer, coordinate parser, and bubble reorder")
    func multiTypeWaypointsAsciiSanitizerAndReorder() throws {
        // 1. Strict ASCII-only validation (`A-Z`, `0-9`, space, `./+-` for coordinates).
        #expect(RouteAsciiInput.normalized("kmem vuz habje khsv rmg katl") == "KMEM VUZ HABJE KHSV RMG KATL")
        #expect(RouteAsciiInput.normalized("40.58/-74.70 3851n07702w") == "40.58/-74.70 3851N07702W")
        #expect(RouteAsciiInput.normalized("\u{822A}\u{8DEF}\u{70B9}") == nil)
        #expect(RouteAsciiInput.normalized("KEWR ✈️ N51") == nil)
        #expect(RouteAsciiInput.words(from: "KEWR DCT SBJ N51") == ["KEWR", "SBJ", "N51"])

        // 2. Coordinate token parsing (decimal slash and ICAO compact DDMMNDDDMMW).
        let slashCoord = RouteAsciiInput.parseCoordinate("40.58/-74.70")
        #expect(slashCoord?.kind == .coordinate)
        #expect(slashCoord?.kind.badge == "GPS")
        #expect(abs((slashCoord?.latitudeDeg ?? 0.0) - 40.58) < 1e-4)
        #expect(abs((slashCoord?.longitudeDeg ?? 0.0) - (-74.70)) < 1e-4)

        let icaoCoord = RouteAsciiInput.parseCoordinate("3851N07702W")
        #expect(icaoCoord?.kind == .coordinate)
        #expect(abs((icaoCoord?.latitudeDeg ?? 0.0) - 38.85) < 1e-3)
        #expect(abs((icaoCoord?.longitudeDeg ?? 0.0) - (-77.03333)) < 1e-3)

        // 3. Multi-type resolution across Airports (ForeFlight clean ident, zero "APT" clutter), VORTACs/VORs, NDBs, Fixes, and GPS.
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        controller.setFlightPlanCodes(["KMEM", "VUZ", "HABJE", "KHSV", "RMG", "KATL"])
        #expect(controller.flightPlanWaypoints.count == 6)
        #expect(controller.flightPlanWaypoints[0].ident == "KMEM")
        #expect(controller.flightPlanWaypoints[0].kind == .airport)
        #expect(controller.flightPlanWaypoints[0].kind.badge.isEmpty)
        #expect(controller.flightPlanWaypoints[0].region != "APT")
        #expect(controller.flightPlanWaypoints[1].ident == "VUZ")
        #expect(controller.flightPlanWaypoints[1].kind == .vortac)
        #expect(controller.flightPlanWaypoints[1].kind.badge == "VORTAC")
        #expect(controller.flightPlanWaypoints[2].ident == "HABJE")
        #expect(controller.flightPlanWaypoints[2].kind == .fix)
        #expect(controller.flightPlanWaypoints[2].kind.badge == "FIX")
        #expect(controller.flightPlanWaypoints[3].ident == "KHSV")
        #expect(controller.flightPlanWaypoints[3].kind == .airport)
        #expect(controller.flightPlanWaypoints[4].ident == "RMG")
        #expect(controller.flightPlanWaypoints[4].kind == .vortac)
        #expect(controller.flightPlanWaypoints[5].ident == "KATL")
        #expect(controller.flightPlanWaypoints[5].kind == .airport)
        #expect(controller.destinationAirportWaypoint?.ident == "KATL")
        #expect(controller.destinationRunway != nil)

        // GeoJSON carries ForeFlight-clean `label == ident` with zero `"APT"` suffixes.
        let geoJson = controller.flightPlanGeoJson()
        #expect(geoJson.contains("\"wp_kind\":\"vortac\""))
        #expect(geoJson.contains("\"wp_kind\":\"fix\""))
        #expect(geoJson.contains("\"label\":\"KMEM\""))
        #expect(geoJson.contains("\"label\":\"VUZ\""))
        #expect(geoJson.contains("\"label\":\"HABJE\""))
        #expect(!geoJson.contains("APT"))

        // 4. Deleting a non-airport fix bumps `routeOverlayRevision` without bumping `runwayOverlayRevision`,
        //    and `clearFlightPlan()` from 6 waypoints empties cleanly without crashing.
        let rwyRevBeforeFixRemove = controller.runwayOverlayRevision
        let routeRevBeforeFixRemove = controller.routeOverlayRevision
        controller.removeFlightPlanWaypoint(at: 2) // Remove HABJE (RNAV fix)
        #expect(controller.routeOverlayRevision > routeRevBeforeFixRemove)
        #expect(controller.runwayOverlayRevision == rwyRevBeforeFixRemove)

        // Restore 6-waypoint route, drag-reorder, then clear completely.
        controller.setFlightPlanCodes(["KMEM", "VUZ", "HABJE", "KHSV", "RMG", "KATL"])
        let activeId = controller.flightPlanWaypoints[controller.activeWaypointIndex].id
        var reordered = controller.flightPlanWaypoints
        let moved = reordered.remove(at: 2) // Move HABJE before VUZ
        reordered.insert(moved, at: 1)
        controller.replaceFlightPlanWaypoints(reordered)
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KMEM", "HABJE", "VUZ", "KHSV", "RMG", "KATL"])
        #expect(controller.flightPlanWaypoints[controller.activeWaypointIndex].id == activeId)

        controller.clearFlightPlan()
        #expect(controller.flightPlanWaypoints.isEmpty)
        #expect(controller.destinationRunway == nil)
        #expect(controller.flightPlanRouteSummary == "No Route")
        #expect(controller.flightPlanGeoJson() == "{\"type\":\"FeatureCollection\",\"features\":[]}" || controller.flightPlanGeoJson().contains("\"features\":[]"))

        // Planetary gazetteer search on Moon (`SITE`).
        controller.setPrimaryBody(.moon)
        controller.setFlightPlanCodes(["APOLLO11", "TYCHO"])
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["APOLLO11", "TYCHO"])
        #expect(controller.flightPlanWaypoints.first?.kind == .planetarySite)
        #expect(controller.flightPlanWaypoints.first?.kind.badge == "SITE")
    }

    @Test("Offline AIRAC 28d & FAA 56d cycle store enforces pre-download and strict expiration invalidation")
    func offlineDataPackStoreAndStrictExpirationInvalidation() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("AeroDataStoreTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }

        let store = AeroDataPackStore(storeDirectory: tempStore)
        let dates = try #require(Self.bundledCycleDates(in: store))
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)

        // 1. Inside active bundled AIRAC cycle: all 8 offline Flightbag packs (28d NASR/CIFP/d-TPP + 56d VFR/IFR) are valid!
        #expect(AiracCycleGrid.airacCode(at: dates.validMidUtc) == dates.airacCode)
        store.setReferenceUtcOverride(dates.validMidUtc)

        #expect(store.validity(for: .faaNasrAirspace).isValidForUse)
        #expect(store.validity(for: .faaNasrWaypoints).isValidForUse)
        #expect(store.validity(for: .faaCifp).isValidForUse)
        #expect(store.validity(for: .faaDtpp).isValidForUse)
        #expect(AeroDataAuthority.fromManifestSlug("faa_cifp") == .faaCifp)
        #expect(AeroDataAuthority.fromManifestSlug("faa_cifp_arinc424") == .faaCifp)
        #expect(AeroDataAuthority.faaCifp.expectedFileName == "cifp_procedures.bin")
        let hasLegacyChartSeeds = store.installedPacks.contains { $0.authority == .faaVfrSectional }
        if hasLegacyChartSeeds {
            #expect(store.validity(for: .faaVfrSectional).isValidForUse)
            #expect(store.validity(for: .faaVfrTerminal).isValidForUse)
            #expect(store.validity(for: .faaIfrLow).isValidForUse)
            #expect(store.validity(for: .faaIfrHigh).isValidForUse)
        }
        #expect(controller.isEarthNavdataUsable)
        #expect(controller.isCifpUsable)
        #expect(!controller.searchNavigationPoints("KMEM").isEmpty)

        // Verify `Flightbag` `dist/manifest.json` (`RollingManifest`) dual-schema compatibility.
        let flightbagManifestUrl = URL(fileURLWithPath: "/Users/fangluo/Flightbag/dist/manifest.json")
        if FileManager.default.fileExists(atPath: flightbagManifestUrl.path) {
            let manifestBytes = try Data(contentsOf: flightbagManifestUrl)
            let remoteEntries = AeroDataPackStore.parseRemoteManifestEntries(manifestBytes)
            #expect(remoteEntries.count >= 6)
            let mappedAuthorities = Set(remoteEntries.compactMap {
                AeroDataAuthority.fromManifestSlug($0.authority, fileName: $0.file ?? $0.url)
            })
            #expect(mappedAuthorities.contains(.faaCifp))
            #expect(mappedAuthorities.contains(.faaNasrAirspace))
            #expect(mappedAuthorities.contains(.faaVfrSectional))
            #expect(mappedAuthorities.contains(.faaVfrTerminal))
            #expect(mappedAuthorities.contains(.faaIfrLow))
            #expect(mappedAuthorities.contains(.faaIfrHigh))
        }

        // 2. Inside 56-day chart window but outside 28-day AIRAC window:
        //    Airspace, Waypoints, CIFP, and d-TPP are out of cycle (suppressed), while all four 56d charts remain `.valid`.
        store.setReferenceUtcOverride(dates.pre28dValid56dUtc)

        #expect(!store.validity(for: .faaNasrAirspace).isValidForUse)
        #expect(store.validity(for: .faaNasrAirspace).activePack == nil)
        #expect(!store.validity(for: .faaNasrWaypoints).isValidForUse)
        #expect(!store.validity(for: .faaCifp).isValidForUse)
        #expect(!controller.isEarthNavdataUsable)
        #expect(!controller.isCifpUsable)
        #expect(controller.availableCifpProcedures(forAirport: "N51").isEmpty)
        // Out-of-cycle NASR database identifiers are refused, whereas pure mathematical LAT/LON still parses.
        #expect(controller.searchNavigationPoints("KMEM").isEmpty)
        #expect(controller.searchNavigationPoints("40.58/-74.70").count == 1)
        if hasLegacyChartSeeds {
            #expect(store.validity(for: .faaVfrSectional).isValidForUse)
            #expect(store.validity(for: .faaVfrTerminal).isValidForUse)
            #expect(store.validity(for: .faaIfrLow).isValidForUse)
            #expect(store.validity(for: .faaIfrHigh).isValidForUse)
        }

        // 3. Past 28-day AIRAC & 56-day chart expiry: ALL packs are `.expiredInvalid` (`activePack == nil`).
        store.setReferenceUtcOverride(dates.allExpiredUtc)

        #expect(store.validity(for: .faaNasrAirspace).isExpiredInvalid)
        #expect(store.validity(for: .faaNasrWaypoints).isExpiredInvalid)
        #expect(store.validity(for: .faaCifp).isExpiredInvalid)
        #expect(store.validity(for: .faaDtpp).isExpiredInvalid)
        let resolvedExpired = store.resolvedPackSet()
        #expect(resolvedExpired.airspace == nil)
        #expect(resolvedExpired.waypoints == nil)
        #expect(resolvedExpired.cifpProcedures == nil)
        #expect(resolvedExpired.vfrSectional == nil)
        #expect(resolvedExpired.vfrTerminal == nil)
        #expect(resolvedExpired.ifrLow == nil)
        #expect(resolvedExpired.ifrHigh == nil)

        // 4. Offloading and restoring a pack at a valid date immediately suppresses and restores it.
        store.setReferenceUtcOverride(dates.validMidUtc)
        let offloadAuthority: AeroDataAuthority = hasLegacyChartSeeds ? .faaVfrSectional : .faaNasrAirspace
        store.removeOrOffloadPack(for: offloadAuthority)
        #expect(store.validity(for: offloadAuthority) == .notDownloaded)
        store.restoreBundledSeedIfPresent(for: offloadAuthority)
        #expect(store.validity(for: offloadAuthority).isValidForUse)
    }

    @Test("FAA CIFP FBCIFP01 database decodes airways, SID/STAR/IAP legs, expands V3, and aligns arrival runway")
    func cifpAirwaysAndProceduresEndToEnd() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("AeroDataStoreCifpTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }

        let store = AeroDataPackStore(storeDirectory: tempStore)
        let dates = try #require(Self.bundledCycleDates(in: store))
        store.setReferenceUtcOverride(dates.validMidUtc)
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)

        let db = try #require(controller.activeCifpDatabase)
        #expect(db.airacCode == dates.airacCode)
        #expect(db.airwayCount >= 1_400)
        #expect(db.procedureCount >= 14_000)

        // 1. Enroute airway expansion (`SBJ V3 MXE` and dot-chained `SBJ.V3.MXE`).
        let v3Forward = try #require(db.expandAirway(routeIdent: "V3", from: "SBJ", to: "MXE", includeEntry: true))
        #expect(v3Forward.first?.ident == "SBJ")
        #expect(v3Forward.last?.ident == "MXE")
        #expect(v3Forward.count >= 3)

        let v3Reverse = try #require(db.expandAirway(routeIdent: "V3", from: "MXE", to: "SBJ", includeEntry: true))
        #expect(v3Reverse.map(\.ident) == v3Forward.map(\.ident).reversed())

        controller.setFlightPlanCodes(["KEWR", "SBJ", "V3", "MXE", "N51"])
        #expect(controller.flightPlanWaypoints.first?.ident == "KEWR")
        #expect(controller.flightPlanWaypoints.last?.ident == "N51")
        #expect(controller.flightPlanWaypoints.count == 2 + v3Forward.count)
        #expect(controller.flightPlanWaypoints.contains { $0.airwayOrProcedureTag == "V3" })

        controller.setFlightPlanCodes(["KEWR", "SBJ.V3.MXE", "N51"])
        #expect(controller.flightPlanWaypoints.count == 2 + v3Forward.count)

        // 2. Destination approach assembly (`N51` `R22` via `PIYIN` IAF) & automatic arrival runway `22` alignment.
        controller.setFlightPlanCodes(["KEWR", "N51"], destinationRunway: "04")
        let n51Approaches = controller.availableCifpProcedures(forAirport: "N51", kind: .approach)
        let r22 = try #require(n51Approaches.first { $0.procedureIdent == "R22" })
        #expect(r22.humanTitle == "RNAV (GPS) RWY 22")
        #expect(r22.associatedRunwayDesignator == "22")
        #expect(r22.enrouteOrFeederTransitions.contains { $0.ident == "PIYIN" })

        let inserted = controller.applyCifpProcedure(r22, enrouteOrFeederTransitionIdent: "PIYIN")
        #expect(inserted >= 4)
        let idents = controller.flightPlanWaypoints.map(\.ident)
        #expect(idents == ["KEWR", "PIYIN", "DODLY", "CAVZA", "RW22", "N51"])
        // Seam fix `DODLY` preserves its `+3000 FT` final-approach constraint after transition seam deduplication!
        let dodly = try #require(controller.flightPlanWaypoints.first { $0.ident == "DODLY" })
        #expect(dodly.altitudeConstraintTag.contains("+3000 FT"))
        #expect(controller.destinationRunway == "22")

        // 3. Departure SID (`KEWR` `PORTT4` via `RW22B` -> `BIGGY`).
        let kewrSids = controller.availableCifpProcedures(forAirport: "KEWR", kind: .sid)
        let portt4 = try #require(kewrSids.first { $0.procedureIdent == "PORTT4" })
        let sidLegs = controller.applyCifpProcedure(
            portt4,
            runwayTransitionIdent: "RW22B",
            enrouteOrFeederTransitionIdent: "BIGGY"
        )
        #expect(sidLegs >= 4)
        #expect(controller.flightPlanWaypoints.first?.ident == "KEWR")
        #expect(controller.flightPlanWaypoints.contains { $0.ident == "PORTT" && $0.airwayOrProcedureTag == "SID PORTT4" })
    }

    @Test("GeoPDF terminal procedure plates, multi-provider registry, strict d-TPP only, and 28-day plate expiration")
    func geoPdfPlatesAndMultiProviderService() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("AeroDataStorePlatesTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }

        let store = AeroDataPackStore(storeDirectory: tempStore)
        if let dates = Self.bundledCycleDates(in: store) {
            store.setReferenceUtcOverride(dates.validMidUtc)
        } else if let cifpPack = store.installedPacks.first(where: { $0.authority == .faaCifp }) {
            let mid = Date(
                timeIntervalSince1970: 0.5 * (
                    cifpPack.effectiveFromUtc.timeIntervalSince1970
                        + cifpPack.effectiveUntilUtc.timeIntervalSince1970
                )
            )
            store.setReferenceUtcOverride(mid)
        }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)

        // 1. Multi-provider registry supports simultaneous services (`FAA AeroNav` + `Jeppesen` + `EUROCONTROL`).
        #expect(controller.chartProviders.providers.count == 5)
        controller.chartProviders.toggleProviderEnabled(ChartProviderRegistry.jeppesenId)
        controller.chartProviders.toggleProviderEnabled(ChartProviderRegistry.eurocontrolId)
        #expect(controller.chartProviders.enabledProviderIds.count == 3)
        #expect(controller.chartProviders.activeSummaryLabel == "FAA AeroNav +2")
        controller.chartProviders.selectPreferredProvider(ChartProviderRegistry.jeppesenId)
        #expect(controller.chartProviders.stubFallbackNotice != nil)

        // 2. Official FAA GeoPDF (`N51` `05075R22.PDF`) solves ISO 32000-1 `/VP` corners around N51 (`40.58°N, -74.74°W`).
        let n51Plates = controller.availablePlates(forAirport: "N51")
        #expect(!n51Plates.isEmpty)
        let r22Plate = try #require(n51Plates.first { $0.pdfName == "05075R22.PDF" })
        #expect(r22Plate.isOfficialPdf)
        #expect(r22Plate.supportsMapOverlay)

        let pinned = try #require(controller.pinPlateToMap(r22Plate))
        #expect(pinned.cornersLonLat.count == 8)
        #expect(FileManager.default.fileExists(atPath: pinned.pngFileUrl.path))
        // NW latitude > SE latitude, NE longitude > NW longitude, and N51 (`40.5829, -74.7364`) + PIYIN (`40.753, -74.484`) sit strictly inside!
        let nwLon = pinned.cornersLonLat[0]
        let nwLat = pinned.cornersLonLat[1]
        let neLon = pinned.cornersLonLat[2]
        let seLat = pinned.cornersLonLat[5]
        #expect(nwLat > 40.74 && seLat < 40.52)
        #expect(nwLon < -74.80 && neLon > -74.45)

        // 3. Airport Diagram (`KEWR` `00285AD.PDF`) loads raw PDF bytes for `PDFKit` full-plate inspection.
        let kewrDiagrams = controller.availablePlates(forAirport: "KEWR", kind: .airportDiagram)
        let kewrAd = try #require(kewrDiagrams.first)
        let adPdf = try #require(controller.loadPlatePdfData(for: kewrAd))
        #expect(adPdf.count > 10_000)

        // 4. Strictly no CIFP-generated procedural plates when an airport's d-TPP volume is not downloaded.
        let kispApproaches = controller.availableCifpProcedures(forAirport: "KISP", kind: .approach)
        let kispProc = try #require(kispApproaches.first)
        #expect(controller.resolvePlateDescriptor(for: kispProc) == nil)
        let unbackedDesc = ProcedurePlateDescriptor(
            id: "missing:\(kispProc.airportIdent):\(kispProc.procedureIdent)",
            providerId: ChartProviderRegistry.faaAeroNavId,
            providerBadge: "FAA AeroNav",
            airportIdent: kispProc.airportIdent,
            kind: .approach,
            title: kispProc.humanTitle,
            pdfName: nil,
            cifpIdent: kispProc.procedureIdent,
            isOfficialPdf: true,
            supportsMapOverlay: true
        )
        #expect(controller.loadPlatePdfData(for: unbackedDesc, procedure: kispProc) == nil)
        #expect(controller.pinPlateToMap(unbackedDesc, procedure: kispProc) == nil)
        #expect(controller.lastPlatePinError != nil)

        // 5. Advancing past 28-day AIRAC 2612 expiry (`2026-12-25T12:00:00Z`) suppresses `dtpp` & clears pinned map plate!
        _ = controller.pinPlateToMap(r22Plate)
        #expect(controller.pinnedMapPlate != nil)
        let post28d = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-25T12:00:00Z"))
        store.setReferenceUtcOverride(post28d)
        _ = controller.stepFrame(nowMs: 1_000)
        #expect(!controller.isDtppUsable)
        #expect(controller.pinnedMapPlate == nil)
    }

    @Test("Minimized FPL summary computes Origin, Current, Next, Destination, leg/remaining distance, ETE, and fuel")
    func compactFlightPlanSummaryMetrics() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        controller.plannedCruiseKtas = 120.0
        controller.plannedFuelFlowGph = 10.0

        // Multi-waypoint route: `KEWR -> PIYIN -> DODLY -> CAVZA -> RW22 -> N51`
        controller.setFlightPlanCodes(["KEWR", "N51"])
        let r22 = try #require(controller.availableCifpProcedures(forAirport: "N51", kind: .approach).first { $0.procedureIdent == "R22" })
        _ = controller.applyCifpProcedure(r22, enrouteOrFeederTransitionIdent: "PIYIN")
        controller.activateDirectTo(index: 2) // Active `TO` = `DODLY`, `Next` = `CAVZA`, `Origin` = `KEWR`, `Dest` = `N51`

        let summary = controller.compactFlightPlanSummary(from: nil)
        #expect(summary.hasRoute)
        #expect(summary.originIdent == "KEWR")
        #expect(summary.hasSequencedGapAfterOrigin)
        #expect(summary.currentIdent == "DODLY")
        #expect(summary.nextIdent == "CAVZA")
        #expect(summary.destinationIdent == "N51")
        #expect(summary.runwayBadge == "22")
        #expect(summary.hasRemainingLegsBeyondCurrent)
        let legNm = try #require(summary.legDistanceNm)
        let remNm = try #require(summary.remainingDistanceNm)
        #expect(remNm > legNm + 3.0)
        #expect(summary.eteFormatted != nil)
        #expect((summary.fuelRequiredGal ?? 0.0) > 0.2)

        // Switching to Moon suppresses Earth-only fuel gallon readout cleanly.
        controller.setCelestialBody(.moonIauSphere)
        controller.setFlightPlanCodes(["38.85N/77.04W", "39.10N/76.80W"])
        let lunarSummary = controller.compactFlightPlanSummary(from: nil)
        #expect(lunarSummary.hasRoute)
        #expect(lunarSummary.fuelRequiredGal == nil)
    }

    @Test("FAA AC 25-11B / DOT-FAA-AM-07-24 / Sokoly avionics color system enforces WCAG AA contrast, <=6 semantic colors, and CVD ΔE00 >= 10")
    func faaHumanFactorsAvionicsColorSystemInvariants() {
        let violations = AvionicsColorSystem.verifyHumanFactorsInvariants()
        #expect(violations.isEmpty, "Human-factors color violations: \(violations)")

        // Canonical `brand.toml [ui.*]` / `Indicate` ADR-0029 parity checks.
        #expect(AvionicsColorSystem.background.hex == "#0B0D11")
        #expect(AvionicsColorSystem.surface.hex == "#16191F")
        #expect(AvionicsColorSystem.control.hex == "#262B33")
        #expect(AvionicsColorSystem.separator.hex == "#30363F")
        #expect(AvionicsColorSystem.value.hex == "#ECF0F3")
        #expect(AvionicsColorSystem.label.hex == "#8A94A0")
        #expect(AvionicsColorSystem.disabled.hex == "#68707C")
        #expect(AvionicsColorSystem.commanded.hex == "#00FFFF")
        #expect(AvionicsColorSystem.plan.hex == "#E850E8")
        #expect(AvionicsColorSystem.active.hex == "#48CE88")
        #expect(AvionicsColorSystem.caution.hex == "#FFB020")
        #expect(AvionicsColorSystem.warning.hex == "#FF453A")

        // Critical FAA CAMI (`DOT/FAA/AM-06/15`) anti-confusion guard: Guidance Magenta (`plan`) vs Warning Red (`warning`).
        let planVsWarningDe = AvionicsColorSystem.plan.deltaE2000(to: AvionicsColorSystem.warning)
        #expect(planVsWarningDe > 30.0)
        #expect(AvionicsColorSystem.value.contrastRatio(against: AvionicsColorSystem.background) > 16.5)
    }

    @Test("Surveyed FAA Airport Diagrams (KEWR, KJFK rotated, KLGA, KTEB textless, KMMU) georeference accurately and replace cleanly on map")
    func airportDiagramGeoreferencingAndInversion() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("AeroDataStoreDiagramsTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let store = AeroDataPackStore(storeDirectory: tempStore)
        if let dates = Self.bundledCycleDates(in: store) {
            store.setReferenceUtcOverride(dates.validMidUtc)
        } else if let dtppPack = store.installedPacks.first(where: { $0.authority == .faaDtpp }) {
            let mid = Date(
                timeIntervalSince1970: 0.5 * (
                    dtppPack.effectiveFromUtc.timeIntervalSince1970
                        + dtppPack.effectiveUntilUtc.timeIntervalSince1970
                )
            )
            store.setReferenceUtcOverride(mid)
        }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)

        // 1. KEWR Airport Diagram (`00285AD.PDF` — exact vector runway polygon similarity).
        let kewrAd = try #require(controller.availablePlates(forAirport: "KEWR", kind: .airportDiagram).first)
        #expect(kewrAd.supportsMapOverlay)
        let pinnedKewr = try #require(controller.pinPlateToMap(kewrAd))
        #expect(controller.lastPlatePinError == nil)
        #expect(abs(pinnedKewr.centerLatitudeDeg - 40.6895) < 0.015)
        #expect(abs(pinnedKewr.centerLongitudeDeg - (-74.1745)) < 0.015)
        #expect(FileManager.default.fileExists(atPath: pinnedKewr.pngFileUrl.path))
        let revAfterKewr = controller.plateOverlayRevision

        // 2. Toggle dark-cockpit color inversion on the map plate.
        let dayUrl = pinnedKewr.pngFileUrl
        controller.pinnedPlateInverted = true
        let invUrl = try #require(controller.pinnedMapPlate?.pngFileUrl)
        #expect(invUrl != dayUrl)
        #expect(FileManager.default.fileExists(atPath: invUrl.path))
        #expect(controller.plateOverlayRevision > revAfterKewr)

        // 3. Replace active KEWR pin directly with rotated KJFK Airport Diagram (`00610AD.PDF`).
        let jfkAd = try #require(controller.availablePlates(forAirport: "KJFK", kind: .airportDiagram).first)
        let pinnedJfk = try #require(controller.pinPlateToMap(jfkAd, invertColors: false))
        #expect(controller.lastPlatePinError == nil)
        #expect(controller.pinnedMapPlate?.descriptor.id == jfkAd.id)
        #expect(!controller.pinnedPlateInverted)
        #expect(abs(pinnedJfk.centerLatitudeDeg - 40.6413) < 0.02)
        #expect(abs(pinnedJfk.centerLongitudeDeg - (-73.7781)) < 0.025)
        let lonsJfk = stride(from: 0, to: 8, by: 2).map { pinnedJfk.cornersLonLat[$0] }
        let latsJfk = stride(from: 1, to: 8, by: 2).map { pinnedJfk.cornersLonLat[$0] }
        #expect((lonsJfk.max()! - lonsJfk.min()!) > 0.03)
        #expect((latsJfk.max()! - latsJfk.min()!) > 0.02)

        // 4. Replace with symmetric KLGA (`00289AD.PDF`), textless KTEB (`00890AD.PDF`), and KMMU (`00931AD.PDF`).
        for (ident, expLat, expLon) in [
            ("KLGA", 40.7769, -73.8740),
            ("KTEB", 40.8501, -74.0608),
            ("KMMU", 40.7993, -74.4149),
        ] {
            let ad = try #require(controller.availablePlates(forAirport: ident, kind: .airportDiagram).first)
            let pinned = try #require(controller.pinPlateToMap(ad))
            #expect(controller.lastPlatePinError == nil)
            #expect(controller.pinnedMapPlate?.descriptor.id == ad.id)
            #expect(abs(pinned.centerLatitudeDeg - expLat) < 0.02, "\(ident) lat \(pinned.centerLatitudeDeg)")
            #expect(abs(pinned.centerLongitudeDeg - expLon) < 0.025, "\(ident) lon \(pinned.centerLongitudeDeg)")
            #expect(FileManager.default.fileExists(atPath: pinned.pngFileUrl.path))
        }

        // 5. Clear pin -> state resets cleanly and can re-pin KJFK afterwards.
        controller.clearPinnedMapPlate()
        #expect(controller.pinnedMapPlate == nil)
        let repinnedJfk = try #require(controller.pinPlateToMap(jfkAd, invertColors: true))
        #expect(repinnedJfk.descriptor.id == jfkAd.id)
        #expect(controller.pinnedPlateInverted)
        controller.clearPinnedMapPlate()
        controller.pinnedPlateInverted = false
    }

    @Test("Multi-source world-surveillance (Garmin Panel + GDL-90 + Internet ADS-B), ownship omission, 2D/3D GeoJSON, and Panel Get/Send FPL")
    func multiSourceSurveillanceOwnshipFilterAndPanelFplSync() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        controller.clearFlightPlan()
        #expect(controller.flightPlanWaypoints.isEmpty)

        // 1. Seed concurrent Garmin Panel (`UAL1439` + ownship `N9758H`/`AD99B0`), GDL-90 (`JBU1990`), and Internet ADS-B (`DAL402`, `AAL118`, `N9758H`).
        controller.seedMultiSourceSurveillanceDemo()
        let frame = try #require(controller.latestFrame)
        let callsigns = Set(frame.traffic.map(\.callsign))
        #expect(callsigns.contains("UAL1439"))
        #expect(callsigns.contains("JBU1990"))
        #expect(callsigns.contains("DAL402"))
        #expect(callsigns.contains("AAL118"))
        #expect(!callsigns.contains("N9758H"))

        // Verify per-source breakdown and learned Garmin Panel ownship identity.
        #expect(controller.panelStatus.ownshipIcaoHex == "AD99B0")
        #expect(controller.panelStatus.ownshipCallsign == "N9758H")
        #expect(controller.panelStatus.ownshipSource == "Garmin Panel")
        #expect(controller.panelStatus.omittedOwnshipTracks == 1)
        #expect(controller.panelStatus.panelTracks >= 1)
        #expect(controller.panelStatus.hardwareAdsbTracks >= 1)
        #expect(controller.panelStatus.internetAdsbTracks >= 2)

        // 2. Verify 2D RTCA DO-317B CDTI (`chevron_2d_*`, `ta_ring_2d`, `leader_2d`) vs. 3D perspective (suppresses flat-to-surface horizontal polygons).
        let geoJson2D = controller.surveillanceTrafficGeoJson(isPlanView2D: true, zoom: 10.0)
        #expect(geoJson2D.contains("\"chevron_2d_filled\""))
        #expect(geoJson2D.contains("\"ta_ring_2d\""))
        #expect(geoJson2D.contains("\"leader_2d\""))
        #expect(!geoJson2D.contains("\"prism_3d\""))
        #expect(!geoJson2D.contains("PNL+GDL"))

        let geoJson3D = controller.surveillanceTrafficGeoJson(isPlanView2D: false, zoom: 10.0)
        #expect(!geoJson3D.contains("\"prism_3d\""))
        #expect(!geoJson3D.contains("\"svs_3d_open\""))
        #expect(!geoJson3D.contains("\"chevron_2d_filled\""))

        let own2D = controller.ownshipOverlayGeoJson(is3DPerspective: false)
        #expect(own2D.contains("\"ownship_2d\""))
        #expect(own2D.contains("\"ownship_vector\""))
        let own3D = controller.ownshipOverlayGeoJson(is3DPerspective: true)
        #expect(own3D.contains("\"ownship_shadow_3d\""))

        // 3. Toggle `omitOwnshipAdsb = false` -> `N9758H` (`AD99B0`) surfaces marked `ownshipShadow == true`.
        controller.setOwnshipAdsbFilter(omit: false)
        let allTraffic = try #require(controller.latestFrame?.traffic)
        let shadow = try #require(allTraffic.first { $0.addressHex == "AD99B0" })
        #expect(shadow.ownshipShadow)
        controller.setOwnshipAdsbFilter(omit: true)
        #expect(controller.latestFrame?.traffic.contains(where: { $0.addressHex == "AD99B0" }) == false)

        // 4. Get Plan from Panel (`KEWR -> SBJ -> N51`, active leg `KEWR -> SBJ`).
        #expect(controller.getPlanFromPanel())
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "SBJ", "N51"])
        #expect(controller.activeWaypointIndex == 1)

        // 5. Send Plan to Panel (`KISP -> BDR -> KHFD` + custom coordinate user waypoint -> `FPN/RI:F:...` CXP packet).
        controller.setFlightPlanCodes(["KISP", "BDR", "KHFD"])
        #expect(
            controller.appendFlightPlanPoint(
                NavigationPoint(
                    key: "custom:1",
                    identifier: "40.53N/74.60W",
                    kind: .coordinate,
                    name: "User Wpt",
                    region: "",
                    latitudeDeg: 40.53,
                    longitudeDeg: -74.60,
                    elevationDatumM: 0.0
                )
            )
        )
        let txPackets = controller.sendPlanToPanel()
        #expect(txPackets.count == 1)
        let ascii = String(decoding: txPackets[0], as: UTF8.self)
        #expect(ascii.contains("FPN/RI:F:KISP,"))
        #expect(ascii.contains(":F:BDR,"))
        #expect(ascii.contains(":F:KHFD,"))
        #expect(ascii.contains(":F:N40318W074360"))
        #expect(!ascii.contains("4053N7460W"))

        // 6. Direct-To & custom user waypoint import + resetConnextSession verification.
        let panelCustomPacket = { () -> Data in
            let body = Array("FPN/RP:F:N40318W074360:F:SBJ,N40350W074445".utf8)
            let leg = Array("FPN/RP:OF:SBJ,N40350W074445".utf8)
            func rec(_ src: UInt8, _ b: [UInt8]) -> [UInt8] {
                let total = UInt16(8 + b.count)
                return [0x01, UInt8(total & 0xff), UInt8((total >> 8) & 0xff), 0x0C, src, 0x50, 0x00, 0x10] + b
            }
            return Data(rec(0x02, body) + rec(0x10, leg))
        }()
        _ = controller.ingestConnextBytes(panelCustomPacket, nowMs: 9_000)
        #expect(controller.getPlanFromPanel())
        #expect(controller.flightPlanWaypoints.first?.kind == .coordinate)
        #expect(controller.activeWaypointIndex == 1)

        controller.resetConnextSession()
        #expect(controller.panelStatus.panelPhase == "await_greeting")
    }

    @Test("Internet ADS-B endpoints, payload validation, scenario viewport pan anchor, and immediate ingest frame publish")
    func internetAdsbProviderValidationAndImmediateIngest() throws {
        let lolUrl = try #require(
            InternetAdsbProvider.adsbLol.url(latitudeDeg: 40.6925, longitudeDeg: -74.1687, radiusNm: 60)
        )
        #expect(lolUrl.absoluteString == "https://api.adsb.lol/v2/point/40.6925/-74.1687/60")

        let fiUrl = try #require(
            InternetAdsbProvider.adsbFi.url(latitudeDeg: 40.6925, longitudeDeg: -74.1687, radiusNm: 60)
        )
        #expect(fiUrl.absoluteString == "https://opendata.adsb.fi/api/v2/lat/40.6925/lon/-74.1687/dist/60")

        #expect(InternetAdsbPoller.isValidReadsbPayload(Data(#"{"ac":[]}"#.utf8)))
        #expect(InternetAdsbPoller.isValidReadsbPayload(Data(#"{"aircraft":[{"hex":"a44533"}]}"#.utf8)))
        #expect(!InternetAdsbPoller.isValidReadsbPayload(Data(#"{"message":"Missing or invalid API key"}"#.utf8)))
        #expect(!InternetAdsbPoller.isValidReadsbPayload(Data("<html>error</html>".utf8)))

        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.updateMapViewportReference(latitudeDeg: 37.6213, longitudeDeg: -122.3790)
        // Waiting-for-signal GDL-90 mode with no GNSS fix anchors Internet ADS-B to the map viewport.
        let scenarioCenter = controller.resolvedInternetAdsbQueryCenter()
        #expect(abs(scenarioCenter.lat - 37.6213) < 1e-4)
        #expect(abs(scenarioCenter.lon - (-122.3790)) < 1e-4)

        let payload = Data(#"{"aircraft":[{"hex":"a44533","flight":"DAL716  ","lat":37.65,"lon":-122.35,"alt_baro":6500,"gs":280.0,"track":285.0,"category":"A3","type":"adsb_icao","nic":8,"nac_p":10,"seen_pos":0.2}]}"#.utf8)
        let prevRev = controller.trafficOverlayRevision
        let accepted = controller.ingestInternetAdsbJson(payload, nowMs: 1_500)
        #expect(accepted == 1)
        #expect(controller.trafficOverlayRevision != prevRev)
        #expect(controller.latestFrame?.traffic.contains(where: { $0.callsign == "DAL716" }) == true)
        #expect(controller.panelStatus.internetAdsbTracks >= 1)
        #expect(InternetAdsbPoller.radiusNm(forZoom: 6.0) == 120)
        #expect(InternetAdsbPoller.radiusNm(forZoom: 9.0) == 60)
        #expect(InternetAdsbPoller.radiusNm(forZoom: 11.0) == 30)
        #expect(InternetAdsbPoller.radiusNm(forZoom: 13.0) == 15)
        let relayUrl = NetworkFeedEndpoint(relayBaseURL: "https://relay.sokoly.systems/").url(
            latitudeDeg: 40.6925, longitudeDeg: -74.1687, radiusNm: 40
        )
        #expect(relayUrl?.absoluteString == "https://relay.sokoly.systems/v2/lat/40.6925/lon/-74.1687/dist/40")
    }

    @Test("ADS-B multi-source deduplication suppresses TIS-B/MLAT ghosts and SvsRealityScene renders directional 3D XR targets and off-boresight cues")
    func adsbDeduplicationAndXrTargetDisplaySymbology() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.seedMultiSourceSurveillanceDemo()

        let frame = try #require(controller.latestFrame)
        // Exactly 4 real aircraft (`UAL1439`, `JBU1990`, `DAL402`, `AAL118`) survive;
        // 1 ownship (`N9758H`) is omitted and 2 ghosts (`TisbTrackFile` + `~29a104` MLAT) are deduplicated!
        #expect(frame.traffic.count == 4)
        #expect(controller.panelStatus.dedupedGhostTracks == 2)
        #expect(controller.panelStatus.multiSourceTracks >= 2)

        let jbu = try #require(frame.traffic.first { $0.callsign == "JBU1990" })
        #expect(jbu.combinedSourceBadge == "PNL+GDL+NET")
        #expect(jbu.isMultiSourceCorroborated)

        let ual = try #require(frame.traffic.first { $0.callsign == "UAL1439" })
        #expect(ual.combinedSourceBadge == "PNL+NET")

        // Verify 3D XR target scene construction, directional airframe chevron, co-altitude stems, declutter, and off-boresight HWD cues.
        let scene = SvsRealityScene()
        scene.update(
            with: frame,
            designatedTrackId: jbu.trackId,
            headPose: PilotHeadPose(yawRad: 0, pitchRad: 0, rollRad: 0),
            declutterMode: .all,
            showAltitudeStems: true,
            showOffAxisCues: true
        )
        #expect(scene.trafficEntityCount == 4)
        let jbuEntity = try #require(scene.rootEntity.findEntity(named: "svs.traffic.JBU1990"))
        #expect(jbuEntity.findEntity(named: "svs.traffic.symbol") != nil)
        #expect(jbuEntity.findEntity(named: "svs.traffic.velocityLeader") != nil)
        let ualEntity = try #require(scene.rootEntity.findEntity(named: "svs.traffic.UAL1439"))
        #expect(ualEntity.findEntity(named: "svs.traffic.symbol") != nil)
        #expect(ualEntity.findEntity(named: "svs.traffic.altitudeStem") != nil)

        // Turning pilot head 70° right puts forward/left targets >28° off-boresight and triggers 2.4 m HWD perimeter cues.
        scene.update(
            with: frame,
            designatedTrackId: jbu.trackId,
            headPose: PilotHeadPose(yawRad: 70.0 * (.pi / 180.0), pitchRad: 0, rollRad: 0),
            declutterMode: .threatsOnly,
            showAltitudeStems: true,
            showOffAxisCues: true
        )
        #expect(scene.trafficEntityCount <= 4)
        #expect(scene.offAxisCueCount >= 1)

        // Verify live surveillance wireframe & CPA scene updates.
        scene.update(with: frame, designatedTrackId: nil)
        #expect(scene.trafficEntityCount >= 2)
    }

    @Test("ForeFlight map-hold touch planning: spatial proximity search, minimum-detour route insertion, User Waypoints, and solar almanac")
    @MainActor
    func foreflightMapHoldTouchPlanningAndUserWaypoints() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        _ = controller.deleteUserWaypoint(identifier: "VP099")

        // 1. Seed a 2-airport route (`KEWR -> N51`) and hold midway at `(40.64, -74.45)`.
        controller.setFlightPlanCodes(["KEWR", "N51"])
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "N51"])

        let heldPt = controller.makeHeldCoordinatePoint(
            latitudeDeg: 40.6400,
            longitudeDeg: -74.4500,
            groundElevationMeters: 42.0
        )
        let insertion = controller.insertFlightPlanPointOptimally(heldPt)
        #expect(insertion.insertedIndex == 1)
        #expect(controller.flightPlanWaypoints.count == 3)
        #expect(controller.flightPlanWaypoints[0].ident == "KEWR")
        #expect(controller.flightPlanWaypoints[2].ident == "N51")

        // 2. Save that held coordinate as a persistent User Waypoint (`VP099`) — route auto-updates to `VP099`
        //    and both text search and spatial proximity search discover it immediately.
        let saved = try #require(
            controller.saveUserWaypoint(
                identifier: "vp099",
                name: "Raritan Practice",
                latitudeDeg: 40.6400,
                longitudeDeg: -74.4500,
                elevationDatumM: 42.0
            )
        )
        #expect(saved.identifier == "VP099")
        #expect(controller.flightPlanWaypoints[1].ident == "VP099")
        #expect(controller.searchNavigationPoints("VP099").first?.identifier == "VP099")

        let nearby = controller.nearbyNavigationCandidates(
            latitudeDeg: 40.6400,
            longitudeDeg: -74.4500,
            maxRadiusNm: 25.0,
            limit: 24
        )
        #expect(nearby.contains { $0.point.identifier == "VP099" && $0.isUserWaypoint })
        #expect(nearby.contains { $0.point.kind == .airport || $0.point.kind == .vorDme || $0.point.kind == .vortac })

        // 3. Verify Direct-To (`Ð`) and aviation DMS + sunrise/sunset almanac.
        let dtoNote = controller.directToNavigationPoint(saved.asNavigationPoint)
        #expect(dtoNote == "Direct To VP099")
        #expect(controller.flightPlanWaypoints[controller.activeWaypointIndex].ident == "VP099")

        let dms = AviationAlmanac.formatDmsMinutes(latitudeDeg: 40.6925, longitudeDeg: -74.1687)
        #expect(dms.contains("40°41.55'N"))
        #expect(dms.contains("074°10.12'W"))
        let sun = try #require(AviationAlmanac.sunriseSunsetUtc(latitudeDeg: 40.6925, longitudeDeg: -74.1687))
        #expect(sun.sunriseUtc.hasSuffix("Z"))
        #expect(sun.sunsetUtc.hasSuffix("Z"))

        #expect(controller.deleteUserWaypoint(identifier: "VP099"))
    }

    @Test("SVS fuses Garmin GPS 175 GNSS-only + Own IMU attitude on iPad PFD and 3-axis Cabin Windshield on Vision Pro")
    @MainActor
    func svsGarminGnssPlusOwnImuAndVisionPro3AxisAlignment() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.crownTurn = 0.22
        controller.seedGarminGnssPlusOwnImuDemo(
            rollDeg: 18.0,
            pitchDeg: 5.0,
            headingDeg: 218.0,
            continuous: false
        )

        let st = controller.panelStatus
        #expect(st.navSource == "GARMIN GNSS")
        #expect(st.attitudeSource == "GARMIN GNSS+IMU")
        #expect(st.mountCaged)
        #expect(st.imuActive)
        #expect(st.panelModel == "GPS 175")
        #expect(st.svsSensorBadgeText == "GARMIN GNSS+IMU · CAGED")

        let frame = try #require(controller.latestFrame)
        let roll = try #require(frame.ownship.rollDeg)
        let pitch = try #require(frame.ownship.pitchDeg)
        #expect(abs(roll - 18.0) < 2.5, "Expected ~18° bank from Own IMU + Garmin GNSS, got \(roll)")
        #expect(abs(pitch - 5.0) < 2.0, "Expected ~5° pitch from Own IMU + Garmin GNSS, got \(pitch)")
        #expect(frame.instruments.hudScene.count > 64)
        #expect(frame.instruments.pfdScene.count > 64)

        let scene = SvsRealityScene()
        scene.update(
            with: frame,
            designatedTrackId: nil,
            xrFrameMode: .cabinWindshield,
            boresightYawRad: 0.0
        )
        #expect(scene.rootEntity.findEntity(named: "svs.cabin.waterline") != nil)

        let worldNode = try #require(scene.rootEntity.findEntity(named: "svs.worldAligned"))
        // Right-wing horizon point in ENU (`+10 * cos(218°)` East, `-10 * sin(218°)` North -> `enuToScene = (+10 cos 218°, 0, +10 sin 218°)`):
        // In `.cabinWindshield` (`+18°` right bank), right horizon tilts upward (`y ≈ +3.09 > 2.5`), whereas `.gravityHorizon` keeps `y == 0`!
        let rightHorizonScene = SIMD3<Float>(10.0 * cos(218.0 * .pi / 180.0), 0.0, 10.0 * sin(218.0 * .pi / 180.0))
        let tiltedRight = worldNode.orientation.act(rightHorizonScene)
        #expect(tiltedRight.y > 2.5)

        scene.update(
            with: frame,
            designatedTrackId: nil,
            xrFrameMode: .gravityHorizon,
            boresightYawRad: 0.0
        )
        let levelHorizon = worldNode.orientation.act(SIMD3<Float>(10.0, 0.0, 0.0))
        #expect(abs(levelHorizon.y) < 0.001)

        // Verify 3D XR TCAS II symbol stands 100% upright facing the eye (never flat to surface) even in +18° bank!
        scene.update(
            with: frame,
            designatedTrackId: nil,
            xrFrameMode: .cabinWindshield,
            boresightYawRad: 0.0
        )
        let symEntity = try #require(scene.rootEntity.findEntity(named: "svs.traffic.symbol"))
        let symUpInRoot = (worldNode.orientation * symEntity.orientation).act(SIMD3<Float>(0, 1, 0))
        #expect(symUpInRoot.y > 0.92, "Expected upright TCAS II quad (+Y aligned with eye up), got \(symUpInRoot)")
    }

    @Test("ForeFlight & Garmin .fpl XML, GPX route, foreflightmobile:// URL, and iPad Own GNSS backup")
    @MainActor
    func foreflightAndGarminFplImportExportAndIpadGnssBackup() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))

        // 1. Garmin / ForeFlight `.fpl` v1 XML import (airports + VOR + custom USER WPT) & round-trip export.
        let sampleFplXml = """
        <?xml version="1.0" encoding="utf-8"?>
        <flight-plan xmlns="http://www8.garmin.com/xmlschemas/FlightPlan/v1">
          <created>2026-11-24T22:00:00Z</created>
          <waypoint-table>
            <waypoint>
              <identifier>KEWR</identifier>
              <type>AIRPORT</type>
              <country-code>K6</country-code>
              <lat>40.692500</lat>
              <lon>-74.168667</lon>
            </waypoint>
            <waypoint>
              <identifier>PRACT1</identifier>
              <type>USER WPT</type>
              <lat>40.651200</lat>
              <lon>-74.385000</lon>
              <comment>Raritan River Reporting</comment>
            </waypoint>
            <waypoint>
              <identifier>SBJ</identifier>
              <type>VOR</type>
              <country-code>K6</country-code>
              <lat>40.583056</lat>
              <lon>-74.741944</lon>
            </waypoint>
            <waypoint>
              <identifier>N51</identifier>
              <type>AIRPORT</type>
              <country-code>K6</country-code>
              <lat>40.582917</lat>
              <lon>-74.736389</lon>
            </waypoint>
          </waypoint-table>
          <route>
            <route-name>KEWR TO N51</route-name>
            <route-point><waypoint-identifier>KEWR</waypoint-identifier><waypoint-type>AIRPORT</waypoint-type></route-point>
            <route-point><waypoint-identifier>PRACT1</waypoint-identifier><waypoint-type>USER WPT</waypoint-type></route-point>
            <route-point><waypoint-identifier>SBJ</waypoint-identifier><waypoint-type>VOR</waypoint-type></route-point>
            <route-point><waypoint-identifier>N51</waypoint-identifier><waypoint-type>AIRPORT</waypoint-type></route-point>
          </route>
        </flight-plan>
        """
        let fplRes = controller.importExternalFlightPlan(data: Data(sampleFplXml.utf8), sourceName: "KEWR-N51.fpl")
        #expect(fplRes.succeeded)
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "PRACT1", "SBJ", "N51"])
        #expect(!controller.flightPlanWaypoints[3].runways.isEmpty)

        let exportedUrl = try #require(controller.exportGarminFplTemporaryFile())
        let roundTrip = controller.importExternalFlightPlan(from: exportedUrl)
        #expect(roundTrip.succeeded)
        #expect(roundTrip.waypointCount == 4)

        // 2. ForeFlight deep-link URL (`foreflightmobile://maps/search?q=KISP+BDR+KHFD`) + launch URL builder.
        let ffRes = controller.importExternalFlightPlan(
            from: try #require(URL(string: "foreflightmobile://maps/search?q=KISP+DCT+BDR+KHFD+110kts+7000ft"))
        )
        #expect(ffRes.succeeded)
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KISP", "BDR", "KHFD"])
        let launchUrl = try #require(
            FlightPlanExchange.foreFlightLaunchURL(
                waypoints: controller.flightPlanWaypoints,
                cruiseKtas: 110.0,
                cruiseAltitudeFt: 7000
            )
        )
        #expect(launchUrl.absoluteString == "foreflightmobile://maps/search?q=KISP+BDR+KHFD+110kts+7000ft")

        // 3. GPX `<rte><rtept>` route detection & import (distinct from `<trkpt>` track logs).
        let gpxRoute = """
        <?xml version="1.0" encoding="UTF-8"?>
        <gpx version="1.1" creator="Garmin Pilot">
          <rte>
            <name>KMMU-N51</name>
            <rtept lat="40.7993" lon="-74.4149"><name>KMMU</name></rtept>
            <rtept lat="40.5829" lon="-74.7364"><name>N51</name></rtept>
          </rte>
        </gpx>
        """
        let gpxData = Data(gpxRoute.utf8)
        #expect(FlightPlanExchange.isGpxFlightPlanRoute(gpxData))
        let gpxRes = controller.importExternalFlightPlan(data: gpxData, sourceName: "route.gpx")
        #expect(gpxRes.succeeded)
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KMMU", "N51"])

        // 4. Standalone iPad Own GNSS (`ingestDeviceGnss`) backup when Garmin & GDL-90 are offline.
        controller.sourceMode = .connextLiveTcp
        controller.deviceSensors.stop()
        controller.allowDeviceGnssFallback = true
        controller.deviceSensors.stop()
        controller.ingestDeviceImu(gxRps: 0, gyRps: 0, gzRps: 0, fxG: 0, fyG: 0, fzG: 1.0, magneticHeadingDeg: 225.0, nowMs: 2_000)
        controller.ingestDeviceGnss(
            latitudeDeg: 40.7993,
            longitudeDeg: -74.4149,
            gnssAltitudeM: 58.0,
            pressureAltitudeFt: 195.0,
            groundSpeedKt: 0.0,
            groundTrackTrueDeg: nil,
            verticalSpeedFpm: 0.0,
            nowMs: 2_050
        )
        let ownSnap = try #require(controller.stepFrame(nowMs: 2_500))
        controller.refreshPanelAndSurveillanceStatus()
        #expect(ownSnap.ownship.gnssValid)
        #expect(controller.panelStatus.navSource == "OWN GPS+BARO")
        #expect(controller.ownshipOverlayGeoJson(is3DPerspective: false).contains("\"ownship_2d\""))
    }

    @Test("Turn types, altitude constraints, leg insert, VTF/partial SID procedures, and Garmin GFP Connext encoding")
    @MainActor
    func testTurnTypesAltitudesLegInsertVtfPartialSidAndGfp() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        controller.plannedCruiseAltitudeFt = 6500
        controller.setFlightPlanCodes(["KEWR", "SBJ", "N51"])
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "SBJ", "N51"])

        // 1. Update waypoint altitude constraint, Fly-Over turn type, and turn direction.
        controller.updateFlightPlanWaypoint(
            at: 1,
            altitudeConstraint: .atOrAbove(feet: 4000),
            turnType: .flyOver,
            turnDirection: .left
        )
        let edited = controller.flightPlanWaypoints[1]
        #expect(edited.altitudeConstraint == .atOrAbove(feet: 4000))
        #expect(edited.turnType == .flyOver)
        #expect(edited.turnDirection == .left)
        #expect(edited.effectiveAltitudeDisplayTag == "≥4000'")
        #expect(edited.capsuleDisplayIdent == "◎SBJ@≥4000'")
        #expect(edited.turnBadgeText == "◎ FO·L")

        // Export .fpl includes ALT/TURN metadata in waypoint comment and roundtrips waypoints, constraints & turns!
        let fplUrl = try #require(controller.exportGarminFplTemporaryFile())
        let fplXml = try String(contentsOf: fplUrl, encoding: .utf8)
        #expect(fplXml.contains("ALT:≥4000'"))
        #expect(fplXml.contains("TURN:◎ FO·L"))
        controller.clearFlightPlan()
        let reimport = controller.importExternalFlightPlan(from: fplUrl)
        #expect(reimport.succeeded)
        #expect(controller.flightPlanWaypoints[1].altitudeConstraint == .atOrAbove(feet: 4000))
        #expect(controller.flightPlanWaypoints[1].turnType == .flyOver)
        #expect(controller.flightPlanWaypoints[1].turnDirection == .left)

        // 2. Leg split insertion (`insertFlightPlanPoint(_:at:)`) at index 2.
        let customFix = NavigationPoint(
            key: "USER:CUSTOM1",
            identifier: "CUSTOM1",
            kind: .coordinate,
            name: "Rubber Band Fix",
            region: "NJ",
            latitudeDeg: 40.62,
            longitudeDeg: -74.55,
            elevationDatumM: 0.0,
            runways: []
        )
        #expect(controller.insertFlightPlanPoint(customFix, at: 2))
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "SBJ", "CUSTOM1", "N51"])

        // 3. CIFP Procedures: Full SID vs Partial SID + VTF vs IAF approach.
        let kewrSids = controller.availableCifpProcedures(forAirport: "KEWR", kind: .sid)
        let portt = try #require(kewrSids.first { $0.procedureIdent.hasPrefix("PORTT") })
        let fullSidCount = controller.applyCifpProcedure(
            portt,
            runwayTransitionIdent: portt.runwayTransitions.first?.ident,
            enrouteOrFeederTransitionIdent: portt.enrouteOrFeederTransitions.first?.ident,
            isVectorsToFinal: false
        )
        #expect(fullSidCount > 0)
        #expect(controller.activeDepartureProcedure?.procedureIdent == portt.procedureIdent)
        #expect(controller.activeDepartureProcedure?.isPartial == false)

        // Full SID in GFP mode uses `:D:` tag.
        let fullGfp = controller.buildGarminGfpFpnString(mode: .garminGfpProcedures)
        #expect(fullGfp.fpnBody.hasPrefix("FPN/RI"))
        #expect(fullGfp.fpnBody.contains(":D:\(portt.procedureIdent)"))

        // Fixes-only mode stays pure `:F:` coordinates.
        let fixesOnly = controller.buildGarminGfpFpnString(mode: .enrouteFixesOnly)
        #expect(!fixesOnly.fpnBody.contains(":D:"))
        #expect(fixesOnly.fpnBody.contains(":F:"))

        // Partial SID (trimmed at second leg) sets `isPartial = true` and expands `:F:` in GFP mode.
        let sidLegs = controller.flightPlanWaypoints
            .filter { $0.airwayOrProcedureTag.contains(portt.procedureIdent) }
            .map(\.ident)
        if sidLegs.count > 1, let secondFix = sidLegs.dropFirst().first {
            _ = controller.applyCifpProcedure(
                portt,
                runwayTransitionIdent: portt.runwayTransitions.first?.ident,
                enrouteOrFeederTransitionIdent: portt.enrouteOrFeederTransitions.first?.ident,
                partialStartFixIdent: secondFix
            )
            #expect(controller.activeDepartureProcedure?.isPartial == true)
            let partialGfp = controller.buildGarminGfpFpnString(mode: .garminGfpProcedures)
            #expect(!partialGfp.fpnBody.contains(":D:"))
            #expect(partialGfp.fpnBody.contains(":F:"))
        }

        // VTF Approach on N51 R22 omits feeder IAF (`PIYIN`) prior to FAF and encodes `:AP:R22` without `.IAF`.
        let n51Approaches = controller.availableCifpProcedures(forAirport: "N51", kind: .approach)
        let r22 = try #require(n51Approaches.first { $0.procedureIdent == "R22" })
        let assembledVtf = CifpProcedureDatabase.shared.assembleProcedure(
            for: r22,
            enrouteOrFeederTransitionIdent: "PIYIN",
            isVectorsToFinal: true
        )
        #expect(assembledVtf.isVectorsToFinal)
        #expect(assembledVtf.vtfInboundCourseTrueDeg != nil)
        let vtfCount = controller.applyCifpProcedure(
            r22,
            enrouteOrFeederTransitionIdent: "PIYIN",
            isVectorsToFinal: true
        )
        #expect(vtfCount > 0)
        #expect(controller.activeApproachProcedure?.isVectorsToFinal == true)
        #expect(!controller.flightPlanWaypoints.map(\.ident).contains("PIYIN"))

        let vtfGfp = controller.buildGarminGfpFpnString(mode: .garminGfpProcedures)
        #expect(vtfGfp.fpnBody.contains(":AP:R22"))
        #expect(!vtfGfp.fpnBody.contains(":AP:R22.PIYIN"))

        // Clear loaded departure/approach procedures.
        controller.clearLoadedProcedure(kind: .sid)
        #expect(controller.activeDepartureProcedure == nil)
        controller.clearLoadedProcedure(kind: .approach)
        #expect(controller.activeApproachProcedure == nil)

        // 4. Send Plan to Panel FFI integration returns framed NMEA/Connext packets and updates TX diagnostics.
        controller.setFlightPlanCodes(["KEWR", "SBJ", "N51"])
        controller.updateFlightPlanWaypoint(
            at: 1,
            altitudeConstraint: .at(feet: 5000),
            turnType: .flyOver,
            turnDirection: .right
        )
        let packets = controller.sendPlanToPanel(mode: .enrouteFixesOnly)
        #expect(!packets.isEmpty)
        controller.refreshPanelAndSurveillanceStatus()
        #expect(controller.panelStatus.panelLastTxFpnRaw.hasPrefix("FPN/RI"))
    }

    @Test("FPL capsule inline altitude notation (@, >=, <=, between) and bidirectional Panel Get/Send roundtrip")
    @MainActor
    func testFplCapsuleAltitudesAndBidirectionalPanelSync() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        controller.sourceMode = .connextLiveTcp

        // 1. Inline typing of At, At-or-Above, At-or-Below, and Between constraints into route bar tokens.
        controller.setFlightPlanCodes([
            "KEWR",
            "SBJ@2000'",
            "47N@2000+",
            "MXE@<=3000",
            "ARD@2000-4000",
            "N51@FL180",
        ])
        let wps = controller.flightPlanWaypoints
        #expect(wps.map(\.ident) == ["KEWR", "SBJ", "47N", "MXE", "ARD", "N51"])
        #expect(wps[1].altitudeConstraint == .at(feet: 2000))
        #expect(wps[1].capsuleDisplayIdent == "SBJ@2000'")
        #expect(wps[2].altitudeConstraint == .atOrAbove(feet: 2000))
        #expect(wps[2].capsuleDisplayIdent == "47N@≥2000'")
        #expect(wps[3].altitudeConstraint == .atOrBelow(feet: 3000))
        #expect(wps[3].capsuleDisplayIdent == "MXE@≤3000'")
        #expect(wps[4].altitudeConstraint == .between(lowerFeet: 2000, upperFeet: 4000))
        #expect(wps[4].capsuleDisplayIdent == "ARD@2000'-4000'")
        #expect(wps[5].altitudeConstraint == .at(feet: 18_000))
        #expect(wps[5].capsuleDisplayIdent == "N51@FL180")

        // 2. Send to Panel transmits clean Garmin-valid `FPN/RI` (without `@` or `'`) and caches metadata.
        let txPkts = controller.sendPlanToPanel(mode: .enrouteFixesOnly)
        #expect(!txPkts.isEmpty)
        controller.refreshPanelAndSurveillanceStatus()
        let txRaw = controller.panelStatus.panelLastTxFpnRaw
        #expect(txRaw.hasPrefix("FPN/RI:F:KEWR"))
        #expect(!txRaw.contains("@"))
        #expect(!txRaw.contains("'"))

        // Clear local route, then echo FPN/RP back from panel & Get Plan from Panel -> constraints restore!
        let fpnEchoBody = txRaw.replacingOccurrences(of: "FPN/RI:", with: "FPN/RP:")
        controller.clearFlightPlan()
        #expect(controller.flightPlanWaypoints.isEmpty)

        let echoBytes = Array(fpnEchoBody.utf8)
        let echoLen = UInt16(8 + echoBytes.count)
        let record = Data([
            0x01, UInt8(echoLen & 0xff), UInt8((echoLen >> 8) & 0xff),
            0x0C, 0x02, 0x50, 0x00, 0x10,
        ] + echoBytes)
        _ = controller.ingestConnextBytes(record, nowMs: 10_000)
        controller.refreshPanelAndSurveillanceStatus()
        #expect(controller.getPlanFromPanel())
        #expect(controller.flightPlanWaypoints[1].capsuleDisplayIdent == "SBJ@2000'")
        #expect(controller.flightPlanWaypoints[2].capsuleDisplayIdent == "47N@≥2000'")
        #expect(controller.flightPlanWaypoints[3].capsuleDisplayIdent == "MXE@≤3000'")
        #expect(controller.flightPlanWaypoints[4].capsuleDisplayIdent == "ARD@2000'-4000'")

        // 3. Get from Panel also decodes wire altitude annotations (`@`, `/A`, `,B`, `:AL:`) natively.
        let wireAltBody = "FPN/RP:F:KEWR,N40415W074101:F:BWZ,N40480W074595@5000:F:MXE,N39551W075402/A4000A:F:PTW,N40133W075336:AL:2500-3500:F:N51,N40350W074442"
        let wireBytes = Array(wireAltBody.utf8)
        let wireLen = UInt16(8 + wireBytes.count)
        let wireRecord = Data([
            0x01, UInt8(wireLen & 0xff), UInt8((wireLen >> 8) & 0xff),
            0x0C, 0x02, 0x50, 0x00, 0x10,
        ] + wireBytes)
        _ = controller.ingestConnextBytes(wireRecord, nowMs: 11_000)
        controller.refreshPanelAndSurveillanceStatus()
        #expect(controller.getPlanFromPanel())
        #expect(controller.flightPlanWaypoints[1].capsuleDisplayIdent == "BWZ@5000'")
        #expect(controller.flightPlanWaypoints[2].capsuleDisplayIdent == "MXE@≥4000'")
        #expect(controller.flightPlanWaypoints[3].capsuleDisplayIdent == "PTW@2500'-3500'")
    }

    @Test("AeroDataPackStore schema-v2 ipfs_cid/mirror_urls decoding and AIRAC 2612 bundled seed validity")
    @MainActor
    func testSchemaV2IpfsManifestAndAirac2612SeedValidity() throws {
        let json = """
        {
          "schema_version": 2,
          "entries": [
            {
              "authority": "faa_vfr_sectional",
              "airac": "2611",
              "effective_on": "2026-10-29",
              "next_effective_on": "2026-12-24",
              "effective_from_utc": "2026-10-29T09:01:00Z",
              "effective_until_utc": "2026-12-24T09:01:00Z",
              "file": "vfr_sectional.pmtiles",
              "url": "http://192.0.2.10:8080/ipfs/bafybeihrsxpqx5wucehht7ubj4ipcwdu73jxexa6u4bf6bcosozm7pvony",
              "sha256": "538fc23824e58b26dbc0a945b0dfe4a18eb80f860952b9703a101f7ec185bf63",
              "bytes": 1235326444,
              "min_zoom": 0,
              "max_zoom": 12,
              "ipfs_cid": "bafybeihrsxpqx5wucehht7ubj4ipcwdu73jxexa6u4bf6bcosozm7pvony",
              "mirror_urls": [
                "http://claw.local:8080/ipfs/bafybeihrsxpqx5wucehht7ubj4ipcwdu73jxexa6u4bf6bcosozm7pvony",
                "https://dweb.link/ipfs/bafybeihrsxpqx5wucehht7ubj4ipcwdu73jxexa6u4bf6bcosozm7pvony"
              ]
            }
          ]
        }
        """
        let entries = AeroDataPackStore.parseRemoteManifestEntries(Data(json.utf8))
        #expect(entries.count == 1)
        #expect(entries[0].cid == "bafybeihrsxpqx5wucehht7ubj4ipcwdu73jxexa6u4bf6bcosozm7pvony")
        #expect(entries[0].mirrorUrls?.count == 2)
        #expect(entries[0].maxZoom == 12)

        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("aero-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let store = AeroDataPackStore(storeDirectory: tmpDir)
        let dates = try #require(Self.bundledCycleDates(in: store))
        let resolved = store.resolvedPackSet(at: dates.validMidUtc)
        #expect(resolved.airspace?.airacCode == dates.airacCode)
        #expect(resolved.waypoints?.airacCode == dates.airacCode)
        #expect(resolved.airportSurface?.airacCode == dates.airacCode)
        #expect(resolved.cifpProcedures?.airacCode == dates.airacCode)
        #expect(resolved.dtppPlates?.airacCode == dates.airacCode)
        if store.installedPacks.contains(where: { $0.authority == .faaVfrSectional }) {
            #expect(resolved.vfrSectional != nil)
            #expect(resolved.vfrTerminal != nil)
            #expect(resolved.ifrLow != nil)
            #expect(resolved.ifrHigh != nil)
        }
    }

    @Test("Multi-airport CIFP procedures exist without synthesizing procedural plates when d-TPP PDFs are absent")
    @MainActor
    func testMultiAirportCifpProceduresWithoutProceduralPlateFallback() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        let dates = try #require(Self.bundledCycleDates(in: controller.dataPackStore))
        controller.dataPackStore.setReferenceUtcOverride(dates.validMidUtc)
        for airport in ["KLAX", "KDEN", "KORD"] {
            let procs = controller.availableCifpProcedures(forAirport: airport)
            #expect(!procs.isEmpty)
            let first = try #require(procs.first)
            #expect(controller.resolvePlateDescriptor(for: first) == nil)
        }
    }

    @Test("PmtilesArchiveReader decodes local vfr_sectional.pmtiles and confirms Western mountain corridor gap")
    @MainActor
    func testPmtilesArchiveReaderAndWesternCoverage() throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("pmtiles-reader-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let store = AeroDataPackStore(storeDirectory: tmpDir)
        let dates = try #require(Self.bundledCycleDates(in: store))
        let resolved = store.resolvedPackSet(at: dates.validMidUtc)
        if let secPack = resolved.vfrSectional {
            let reader = try #require(PmtilesArchiveReader(filePath: secPack.filePath))

            // EWR (40.6895, -74.1745) -> z12 (1204, 1541)
            let ewrZ12 = try #require(reader.tileData(z: 12, x: 1204, y: 1541))
            #expect(ewrZ12.count > 1_000)

            // KDEN (39.8561, -104.6737) -> z12 (857, 1554)
            let kdenZ12 = try #require(reader.tileData(z: 12, x: 857, y: 1554))
            #expect(kdenZ12.count > 1_000)

            // Sierra / Mammoth (37.6240, -118.8378) -> z9 (86, 198) present, z12 (695, 1585) absent in bundled PMTiles
            let sierraZ9 = try #require(reader.tileData(z: 9, x: 86, y: 198))
            #expect(sierraZ9.count > 1_000)
            #expect(reader.tileData(z: 12, x: 695, y: 1585) == nil)
        } else {
            let airPack = try #require(resolved.airspace)
            let reader = try #require(PmtilesArchiveReader(filePath: airPack.filePath))
            let conusZ4 = try #require(reader.tileData(z: 4, x: 4, y: 6))
            #expect(conusZ4.count > 1_000)
            #expect(reader.tileData(z: 15, x: 0, y: 0) == nil)
        }
    }

    @Test("AeroChartTileProxy serves Tier-1 PMTiles, Tier-2 disk cache, 503 offline, and 410 expired cycle")
    @MainActor
    func testAeroChartTileProxyTiersAndStatusCodes() async throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("chart-proxy-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }

        let store = AeroDataPackStore(storeDirectory: tmpDir.appendingPathComponent("store", isDirectory: true))
        let dates = try #require(Self.bundledCycleDates(in: store))
        let evalUtc = dates.validMidUtc
        let (packs, secPack, tier1Coord) = try Self.resolveOrSynthesizeSectionalPackSet(
            basePacks: store.resolvedPackSet(at: evalUtc),
            referenceDates: dates,
            directory: tmpDir
        )

        let cacheRoot = tmpDir.appendingPathComponent("tiles-cache", isDirectory: true)
        let proxy = AeroChartTileProxy(cacheRootDirectory: cacheRoot, enableUpstreamFetch: false)
        let port = try #require(proxy.startIfNeeded())
        proxy.configureActivePacks(packs)
        let template = try #require(
            proxy.tileTemplateUrl(for: .faaVfrSectional, effectiveDate: secPack.effectiveDate)
        )
        #expect(template == "http://127.0.0.1:\(port)/tiles/faa-vfr-sectional/\(secPack.effectiveDate)/{z}/{x}/{y}")

        // Pre-seed Sierra z12 (12/695/1585) in Tier-2 persistent disk cache using valid PNG magic bytes.
        let seededPng = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D])
        let seededUrl = cacheRoot
            .appendingPathComponent(AeroDataAuthority.faaVfrSectional.rawValue, isDirectory: true)
            .appendingPathComponent(secPack.effectiveDate, isDirectory: true)
            .appendingPathComponent("12/695/1585.tile")
        try FileManager.default.createDirectory(at: seededUrl.deletingLastPathComponent(), withIntermediateDirectories: true)
        try seededPng.write(to: seededUrl)

        // 1. Tier 1 (.pmtiles): -> 200 OK
        let ewrUrl = try #require(URL(string: "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/\(secPack.effectiveDate)/\(tier1Coord)"))
        let (ewrData, ewrResp) = try await URLSession.shared.data(from: ewrUrl)
        let ewrHttp = try #require(ewrResp as? HTTPURLResponse)
        #expect(ewrHttp.statusCode == 200)
        #expect(ewrData.count > 1_000)

        // 2. Tier 2 (disk cache): Sierra z12 -> 200 OK
        let sierraUrl = try #require(URL(string: "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/\(secPack.effectiveDate)/12/695/1585"))
        let (sierraData, sierraResp) = try await URLSession.shared.data(from: sierraUrl)
        let sierraHttp = try #require(sierraResp as? HTTPURLResponse)
        #expect(sierraHttp.statusCode == 200)
        #expect(sierraData == seededPng)

        // 3. Offline / no upstream fetch for uncached Salt Lake z12 (12/773/1538) -> 503 Retryable
        let slcUrl = try #require(URL(string: "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/\(secPack.effectiveDate)/12/773/1538"))
        let (_, slcResp) = try await URLSession.shared.data(from: slcUrl)
        let slcHttp = try #require(slcResp as? HTTPURLResponse)
        #expect(slcHttp.statusCode == 503)

        // 4. Mismatched / expired cycle effectiveDate -> 410 Gone
        let expiredUrl = try #require(URL(string: "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/1999-01-01/\(tier1Coord)"))
        let (_, expResp) = try await URLSession.shared.data(from: expiredUrl)
        let expHttp = try #require(expResp as? HTTPURLResponse)
        #expect(expHttp.statusCode == 410)

        // 5. Real-time UTC rollover past effectiveUntilUtc immediately blocks the active URL with 410 Gone.
        proxy.setReferenceUtcOverride(evalUtc)
        let (_, validAtEvalResp) = try await URLSession.shared.data(from: ewrUrl)
        #expect((validAtEvalResp as? HTTPURLResponse)?.statusCode == 200)

        let postExpiry = secPack.effectiveUntilUtc.addingTimeInterval(86_400)
        proxy.setReferenceUtcOverride(postExpiry)
        let (_, blockedAfterExpiryResp) = try await URLSession.shared.data(from: ewrUrl)
        #expect((blockedAfterExpiryResp as? HTTPURLResponse)?.statusCode == 410)

        // 6. Burst concurrent requests + listener recycling keeps Tier-1 PMTiles & Tier-2 cache hot on a fresh port.
        proxy.setReferenceUtcOverride(evalUtc)
        let newPort = try #require(proxy.recycleListener())
        #expect(newPort > 0)
        let recycledTemplate = try #require(
            proxy.tileTemplateUrl(for: .faaVfrSectional, effectiveDate: secPack.effectiveDate)
        )
        #expect(recycledTemplate == "http://127.0.0.1:\(newPort)/tiles/faa-vfr-sectional/\(secPack.effectiveDate)/{z}/{x}/{y}")
        let recycledEwr = try #require(URL(string: "http://127.0.0.1:\(newPort)/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/\(secPack.effectiveDate)/\(tier1Coord)"))
        let recycledSierra = try #require(URL(string: "http://127.0.0.1:\(newPort)/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/\(secPack.effectiveDate)/12/695/1585"))
        try await withThrowingTaskGroup(of: Int.self) { group in
            for idx in 0..<16 {
                let targetUrl = (idx % 2 == 0) ? recycledEwr : recycledSierra
                group.addTask {
                    let (bytes, resp) = try await URLSession.shared.data(from: targetUrl)
                    let http = try #require(resp as? HTTPURLResponse)
                    #expect(!bytes.isEmpty)
                    return http.statusCode
                }
            }
            for try await code in group {
                #expect(code == 200)
            }
        }
    }

    @Test("FlightPlan Undo/Redo (Ctrl-Z / Cmd-Z) reverses insert, altitude/turn edits, remove, and clear")
    @MainActor
    func testFlightPlanUndoAndRedo() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: Self.makeActiveCycleStore(tempDir: tempStore))
        controller.setFlightPlanCodes(["KEWR", "N51"])
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "N51"])

        let sbj = try #require(controller.resolveNavigationIdentifier("SBJ", near: nil))
        #expect(controller.insertFlightPlanPoint(sbj, at: 1))
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "SBJ", "N51"])

        controller.updateFlightPlanWaypoint(
            at: 1,
            altitudeConstraint: .at(feet: 3_000),
            turnType: .flyOver,
            turnDirection: .right
        )
        #expect(controller.flightPlanWaypoints[1].altitudeConstraint == .at(feet: 3_000))
        #expect(controller.flightPlanWaypoints[1].turnType == .flyOver)

        controller.removeFlightPlanWaypoint(at: 1)
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "N51"])

        controller.clearFlightPlan()
        #expect(controller.flightPlanWaypoints.isEmpty)

        #expect(controller.undoFlightPlanEdit())
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "N51"])

        #expect(controller.undoFlightPlanEdit())
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "SBJ", "N51"])
        #expect(controller.flightPlanWaypoints[1].altitudeConstraint == .at(feet: 3_000))
        #expect(controller.flightPlanWaypoints[1].turnType == .flyOver)

        #expect(controller.undoFlightPlanEdit())
        #expect(controller.flightPlanWaypoints[1].altitudeConstraint == .none)
        #expect(controller.flightPlanWaypoints[1].turnType == .flyBy)

        #expect(controller.undoFlightPlanEdit())
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "N51"])

        // Redo brings back the insertion and constraint cleanly.
        #expect(controller.redoFlightPlanEdit())
        #expect(controller.flightPlanWaypoints.map(\.ident) == ["KEWR", "SBJ", "N51"])
        #expect(controller.redoFlightPlanEdit())
        #expect(controller.flightPlanWaypoints[1].altitudeConstraint == .at(feet: 3_000))
    }

    @Test("Rust FFI navdata boundary classifies FAA icons, rasterizes sprites, and fails closed past cycle expiry")
    @MainActor
    func testRustNavdataBoundaryCycleEnforcementAndSprites() throws {
        let symbols = [
            "apt_xl_b_f_b_r030_x090",
            "apt_h_m_f_b_r060",
            "apt_h_m_r030",
            "apt_s_m_f",
            "apt_s_m",
            "apt_r_m",
            "apt_heli_m",
            "apt_sea_c",
            "apt_mil_b",
            "nav_vortac",
            "nav_vordme",
            "nav_vor",
            "nav_tacan",
            "nav_dme",
            "nav_ndb",
            "nav_ndb_ifr",
            "nav_ndb_dme",
            "nav_ndb_dme_ifr",
            "fix_rp_compulsory",
            "fix_rp_open",
            "fix_wp_compulsory",
            "fix_wp_open",
            "fix_vfr_wp",
            "fix_vfr_flag",
            "fix_cnf",
            "site_planetary",
        ]
        for sym in symbols {
            let rendered = try #require(FlightDeckAeroSpriteRenderer.renderRgba(spec: sym, pixelRatio: 2.0))
            #expect(rendered.width >= 32)
            #expect(rendered.width == rendered.height)
            #expect(rendered.rgba.count == rendered.width * rendered.height * 4)
        }
        // Soft airport interior must remain transparent (hollow circle with cardinal ticks).
        let hollowSoft = try #require(FlightDeckAeroSpriteRenderer.renderRgba(spec: "apt_s_m_f", pixelRatio: 2.0))
        let cx = hollowSoft.width / 2
        let cy = hollowSoft.height / 2
        let centerAlpha = hollowSoft.rgba[(cy * hollowSoft.width + cx) * 4 + 3]
        #expect(centerAlpha == 0)

        // Adaptive symbology scale across form factors (iPhone, iPad mini, iPad Pro 11", Desktop).
        let ipadPro = MapSymbologyScaleProfile.ipadPro11Default
        let ipadMini = MapSymbologyScaleProfile.compute(
            viewportWidthPt: 1133, viewportHeightPt: 744, pixelsPerInch: 326, backingScale: 2.0
        )
        let iphone = MapSymbologyScaleProfile.compute(
            viewportWidthPt: 852, viewportHeightPt: 393, pixelsPerInch: 460, backingScale: 3.0
        )
        let desktop = MapSymbologyScaleProfile.compute(
            viewportWidthPt: 1728, viewportHeightPt: 1117, pixelsPerInch: 254, backingScale: 2.0
        )
        #expect(abs(ipadPro.adaptiveScale - 1.0) < 0.02)
        #expect(ipadMini.adaptiveScale > 1.05)
        #expect(iphone.adaptiveScale >= 0.84 && iphone.adaptiveScale <= 0.95)
        #expect(desktop.adaptiveScale > 1.15)
        #expect(ipadPro.ownshipIconScale * 31.0 > ipadPro.trafficIconZ8 * 17.6)
        #expect(ipadPro.trafficIconZ8 * 17.6 > ipadPro.aeroIconZ7 * 16.8)

        #expect(FlightDeckAeroSpriteRenderer.renderRgba(spec: "invalid_sym", pixelRatio: 2.0) == nil)

        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("rust-navdata-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let store = AeroDataPackStore(storeDirectory: tmpDir)
        let dates = try #require(Self.bundledCycleDates(in: store))
        store.setReferenceUtcOverride(dates.validMidUtc)

        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)
        let geo = controller.aeroPointsGeoJson(
            minLat: 40.45,
            minLon: -74.90,
            maxLat: 40.82,
            maxLon: -73.90,
            zoom: 11.4,
            enabledMask: .all,
            chartStyle: .vfrPaper,
            opaquePaperChart: false
        )
        // Real SIMWPT02 fixtures: KEWR (extended runways + towered + fuel + beacon + L),
        // N51 (fuel ticks + part-time *L, no beacon star), 47N (fuel ticks + beacon + L),
        // 6N7 (seaplane base), SBJ (VOR-DME).
        #expect(geo.contains("\"ident\":\"KEWR\""))
        #expect(geo.contains("\"symbol_id\":\"apt_xl_b_f_b_"))
        #expect(geo.contains("aero_tag:apt_twr|KEWR|L"))
        #expect(geo.contains("\"ident\":\"N51\""))
        #expect(geo.contains("aero_tag:apt_ntwr|N51|*L"))
        #expect(geo.contains("\"ident\":\"47N\""))
        #expect(geo.contains("\"symbol_id\":\"apt_h_m_f_b_"))
        #expect(geo.contains("aero_tag:apt_ntwr|47N|L"))
        #expect(geo.contains("\"ident\":\"6N7\""))
        #expect(geo.contains("\"symbol_id\":\"apt_sea_c\""))
        #expect(geo.contains("\"ident\":\"SBJ\""))
        #expect(geo.contains("\"symbol_id\":\"nav_vordme\""))

        let picked = try #require(
            controller.pickNavPoint(
                latitudeDeg: 40.6895,
                longitudeDeg: -74.1745,
                maxRadiusMeters: 3_500.0,
                zoom: 11.0,
                enabledMask: .all
            )
        )
        #expect(picked.identifier == "KEWR")
        #expect(picked.kind == .airport)
        #expect(!picked.runways.isEmpty)

        // Advance past AIRAC 2612 expiration -> Rust navdata must fail closed everywhere.
        let postExpiry = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-25T12:00:00Z"))
        store.setReferenceUtcOverride(postExpiry)
        let expiredGeo = controller.aeroPointsGeoJson(
            minLat: 40.3,
            minLon: -75.0,
            maxLat: 40.9,
            maxLon: -73.9,
            zoom: 11.2,
            enabledMask: .all,
            chartStyle: .base,
            opaquePaperChart: false
        )
        #expect(expiredGeo == "{\"type\":\"FeatureCollection\",\"features\":[]}")
        #expect(
            controller.pickNavPoint(
                latitudeDeg: 40.6895,
                longitudeDeg: -74.1745,
                maxRadiusMeters: 3_500.0,
                zoom: 11.0,
                enabledMask: .all
            ) == nil
        )
    }

    @Test("AeroChartTileProxy durable Application Support storage, HTTP/1.1 keep-alive, in-memory LRU, and offline fast-fail")
    @MainActor
    func testChartProxyDurableStorageKeepAliveLruAndOfflineFastFail() async throws {
        // 1. Default cache directory lives under Application Support (NOT evictable Library/Caches) & excludes iCloud backup.
        let defaultProxy = AeroChartTileProxy(enableUpstreamFetch: false)
        #expect(defaultProxy.cacheRootDirectory.path.contains("Application Support/AeroDataStore/ChartTileCache"))
        #expect(!defaultProxy.cacheRootDirectory.path.contains("/Caches/"))
        let defaultVals = try defaultProxy.cacheRootDirectory.resourceValues(forKeys: [.isExcludedFromBackupKey])
        #expect(defaultVals.isExcludedFromBackup == true)

        // 2. Offline fast-fail via NWPathMonitor override (no 12s upstream hang when offline).
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("chart-proxy-keepalive-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let store = AeroDataPackStore(storeDirectory: tmpDir.appendingPathComponent("store", isDirectory: true))
        let dates = try #require(Self.bundledCycleDates(in: store))
        let evalUtc = dates.validMidUtc
        let (packs, secPack, tier1Coord) = try Self.resolveOrSynthesizeSectionalPackSet(
            basePacks: store.resolvedPackSet(at: evalUtc),
            referenceDates: dates,
            directory: tmpDir
        )

        let cacheRoot = tmpDir.appendingPathComponent("ChartTileCache", isDirectory: true)
        let proxy = AeroChartTileProxy(cacheRootDirectory: cacheRoot, enableUpstreamFetch: true)
        proxy.setNetworkReachableOverrideForTesting(false)
        proxy.configureActivePacks(packs, referenceUtcOverride: evalUtc)
        let port = try #require(proxy.startIfNeeded())

        let slcUrl = try #require(URL(string: "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/\(secPack.effectiveDate)/12/773/1538"))
        let t0 = ContinuousClock.now
        let (_, offlineResp) = try await URLSession.shared.data(from: slcUrl)
        let elapsed = ContinuousClock.now - t0
        let offlineHttp = try #require(offlineResp as? HTTPURLResponse)
        #expect(offlineHttp.statusCode == 503)
        #expect(offlineHttp.value(forHTTPHeaderField: "X-Sokoly-Tile-Tier") == "offline")
        #expect(elapsed < .seconds(6))

        // 3. Persistent HTTP/1.1 keep-alive over a SINGLE TCP socket + server-side LRU mem-cache hit.
        let path1 = "/tiles/\(AeroDataAuthority.faaVfrSectional.rawValue)/\(secPack.effectiveDate)/\(tier1Coord)"
        let (hdr1, body1) = try await Self.sendRawHttpOnSingleKeepAliveConnection(
            port: port,
            requests: [path1, path1]
        )
        #expect(hdr1.count == 2)
        #expect(body1.count == 2)
        #expect(hdr1[0].contains("HTTP/1.1 200 OK"))
        #expect(hdr1[0].lowercased().contains("connection: keep-alive"))
        #expect(hdr1[0].lowercased().contains("cache-control: no-store"))
        #expect(hdr1[0].lowercased().contains("x-sokoly-tile-tier: pmtiles"))
        #expect(hdr1[1].contains("HTTP/1.1 200 OK"))
        #expect(hdr1[1].lowercased().contains("connection: keep-alive"))
        #expect(hdr1[1].lowercased().contains("x-sokoly-tile-tier: mem-cache"))
        #expect(body1[0] == body1[1])
        #expect(body1[0].count > 1_000)

        // 4. Advancing UTC past 09:01Z must immediately reject even mem-cached tiles with 410 Gone + no-store.
        let postExpiry = secPack.effectiveUntilUtc.addingTimeInterval(86_400)
        proxy.setReferenceUtcOverride(postExpiry)
        let reqUrl = try #require(URL(string: "http://127.0.0.1:\(port)\(path1)"))
        let (_, expResp) = try await URLSession.shared.data(from: reqUrl)
        let expHttp = try #require(expResp as? HTTPURLResponse)
        #expect(expHttp.statusCode == 410)
        #expect((expHttp.value(forHTTPHeaderField: "Cache-Control") ?? "").lowercased().contains("no-store"))
    }

    @Test("US VFR/IFR 56-day charts sync over publishing cycle like NASR, fix Offload->Download, and protect sentinels")
    @MainActor
    func testChartCycleDownloadParityOffloadAndSentinelProtection() async throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("chart-cycle-parity-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }

        let tinyPmtilesCurrent = Self.makeMinimalValidPmtilesData(maxZoom: 12)
        let tinyPmtilesNext = Self.makeMinimalValidPmtilesData(maxZoom: 12, saltByte: 0x2A)
        let shaCurrent = Self.sha256Hex(tinyPmtilesCurrent)
        let shaNext = Self.sha256Hex(tinyPmtilesNext)

        let htmlPayload = Data("<html><body>Gateway interstitial</body></html>".utf8)
        let corruptPayload = Data("NOT_A_VALID_PMTILES_ARCHIVE_1234567890".utf8)
        let corruptSha = Self.sha256Hex(corruptPayload)

        let server = try LocalMockHttpServer(routes: [:])
        defer { server.stop() }
        let baseUrl = "http://127.0.0.1:\(server.port)"

        let manifestJson = """
        {
          "schema_version": 2,
          "entries": [
            {
              "authority": "faa_vfr_sectional",
              "airac": "2611",
              "effective_on": "2026-10-29",
              "next_effective_on": "2026-12-24",
              "effective_from_utc": "2026-10-29T09:01:00Z",
              "effective_until_utc": "2026-12-24T09:01:00Z",
              "file": "vfr_sectional.pmtiles",
              "url": "\(baseUrl)/sec_current.pmtiles",
              "sha256": "\(shaCurrent)",
              "bytes": \(tinyPmtilesCurrent.count),
              "min_zoom": 0,
              "max_zoom": 12
            },
            {
              "authority": "faa_vfr_sectional",
              "airac": "2613",
              "effective_on": "2026-12-24",
              "next_effective_on": "2027-02-18",
              "effective_from_utc": "2026-12-24T09:01:00Z",
              "effective_until_utc": "2027-02-18T09:01:00Z",
              "file": "vfr_sectional.pmtiles",
              "url": "\(baseUrl)/sec_next.pmtiles",
              "sha256": "\(shaNext)",
              "bytes": \(tinyPmtilesNext.count),
              "min_zoom": 0,
              "max_zoom": 12
            },
            {
              "authority": "faa_ifr_low",
              "airac": "2611",
              "effective_on": "2026-10-29",
              "next_effective_on": "2026-12-24",
              "effective_from_utc": "2026-10-29T09:01:00Z",
              "effective_until_utc": "2026-12-24T09:01:00Z",
              "file": "ifr_low.pmtiles",
              "url": "\(baseUrl)/ifr_low_current.pmtiles",
              "sha256": "\(shaCurrent)",
              "bytes": \(tinyPmtilesCurrent.count),
              "min_zoom": 0,
              "max_zoom": 11
            },
            {
              "authority": "faa_ifr_high",
              "airac": "2611",
              "effective_on": "2026-10-29",
              "next_effective_on": "2026-12-24",
              "effective_from_utc": "2026-10-29T09:01:00Z",
              "effective_until_utc": "2026-12-24T09:01:00Z",
              "file": "ifr_high.pmtiles",
              "url": "\(baseUrl)/ifr_high_current.pmtiles",
              "sha256": "\(shaCurrent)",
              "bytes": \(tinyPmtilesCurrent.count),
              "min_zoom": 0,
              "max_zoom": 9
            }
          ]
        }
        """

        let badManifestJson = """
        {
          "schema_version": 2,
          "entries": [
            {
              "authority": "faa_vfr_terminal",
              "airac": "2611",
              "effective_on": "2026-10-29",
              "next_effective_on": "2026-12-24",
              "effective_from_utc": "2026-10-29T09:01:00Z",
              "effective_until_utc": "2026-12-24T09:01:00Z",
              "file": "vfr_terminal.pmtiles",
              "url": "\(baseUrl)/bad-html.pmtiles",
              "mirror_urls": ["\(baseUrl)/corrupt.pmtiles"],
              "sha256": "\(corruptSha)",
              "bytes": \(corruptPayload.count),
              "min_zoom": 10,
              "max_zoom": 12
            }
          ]
        }
        """

        server.updateRoutes([
            "/manifest.json": (.init(data: Data(manifestJson.utf8), contentType: "application/json")),
            "/bad-manifest.json": (.init(data: Data(badManifestJson.utf8), contentType: "application/json")),
            "/sec_current.pmtiles": (.init(data: tinyPmtilesCurrent, contentType: "application/octet-stream")),
            "/sec_next.pmtiles": (.init(data: tinyPmtilesNext, contentType: "application/octet-stream")),
            "/ifr_low_current.pmtiles": (.init(data: tinyPmtilesCurrent, contentType: "application/octet-stream")),
            "/ifr_high_current.pmtiles": (.init(data: tinyPmtilesCurrent, contentType: "application/octet-stream")),
            "/bad-html.pmtiles": (.init(data: htmlPayload, contentType: "text/html")),
            "/corrupt.pmtiles": (.init(data: corruptPayload, contentType: "application/octet-stream")),
        ])

        let storeDir = tmpDir.appendingPathComponent("AeroDataStore", isDirectory: true)
        let store = AeroDataPackStore(storeDirectory: storeDir)
        let evalUtc = try #require(AiracCycleGrid.parseIso8601Utc("2026-11-28T23:00:00Z"))
        store.setReferenceUtcOverride(evalUtc)

        // 1. Offload bundled seeds, verify `.notDownloaded`, then sync 56-day chart cycles like NASR.
        store.removeOrOffloadPack(for: .faaVfrSectional)
        store.removeOrOffloadPack(for: .faaIfrLow)
        store.removeOrOffloadPack(for: .faaIfrHigh)
        #expect(store.validity(for: .faaVfrSectional, at: evalUtc) == .notDownloaded)

        let manifestUrl = try #require(URL(string: "\(baseUrl)/manifest.json"))
        await store.syncFromManifest(
            primaryUrl: manifestUrl,
            fallbackUrl: nil,
            onlyAuthorities: [.faaVfrSectional, .faaIfrLow, .faaIfrHigh]
        )

        let secValidity = store.validity(for: .faaVfrSectional, at: evalUtc)
        let secPack = try #require(secValidity.activePack)
        #expect(!secPack.isBundledSeed)
        #expect(secPack.isFullArchive)
        #expect(secPack.effectiveDate == "2026-10-29")
        #expect(store.prefetchedUpcomingPack(for: .faaVfrSectional, at: evalUtc)?.effectiveDate == "2026-12-24")
        #expect(store.validity(for: .faaIfrLow, at: evalUtc).activePack?.isBundledSeed == false)
        #expect(store.validity(for: .faaIfrHigh, at: evalUtc).activePack?.isBundledSeed == false)

        let secFileVals = try URL(fileURLWithPath: secPack.filePath).resourceValues(forKeys: [.isExcludedFromBackupKey])
        #expect(secFileVals.isExcludedFromBackup == true)

        // 2. Calling `downloadOfflineChartRegion` when full `.pmtiles` is active must NOT overwrite it with a sentinel.
        await store.downloadOfflineChartRegion(for: .faaVfrSectional, centerLat: 40.7, centerLon: -74.2, halfSpanDeg: 0.1, zooms: [0])
        let afterRegionPack = try #require(store.validity(for: .faaVfrSectional, at: evalUtc).activePack)
        #expect(afterRegionPack.isFullArchive)
        #expect(afterRegionPack.filePath == secPack.filePath)

        // 3. Re-creating AeroDataPackStore from disk preserves downloaded cycles & prefetched 2026-12-24 rollover.
        let reloadedStore = AeroDataPackStore(storeDirectory: storeDir)
        let reloadedSec = try #require(reloadedStore.validity(for: .faaVfrSectional, at: evalUtc).activePack)
        #expect(!reloadedSec.isBundledSeed)
        #expect(reloadedSec.effectiveDate == "2026-10-29")

        let nextCycleUtc = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-25T12:00:00Z"))
        let rolledSec = try #require(reloadedStore.validity(for: .faaVfrSectional, at: nextCycleUtc).activePack)
        #expect(rolledSec.effectiveDate == "2026-12-24")
        #expect(!rolledSec.isBundledSeed)

        // 4. Rejects HTML & invalid PMTiles payloads even if SHA-256 matches non-PMTiles bytes.
        store.removeOrOffloadPack(for: .faaVfrTerminal)
        let badManifestUrl = try #require(URL(string: "\(baseUrl)/bad-manifest.json"))
        await store.syncFromManifest(
            primaryUrl: badManifestUrl,
            fallbackUrl: nil,
            onlyAuthorities: [.faaVfrTerminal]
        )
        #expect(store.validity(for: .faaVfrTerminal, at: evalUtc) == .notDownloaded)
    }

    // MARK: - Loopback HTTP & PMTiles Test Helpers

    private static func sha256Hex(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    private static func makeMinimalValidPmtilesData(
        maxZoom: UInt8,
        saltByte: UInt8 = 0x00,
        extraPayloadBytes: Int = 0
    ) -> Data {
        var png = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, saltByte])
        if extraPayloadBytes > 0 {
            png.append(Data(repeating: 0xAA, count: extraPayloadBytes))
        }
        func appendVarint(_ v: UInt64, to buf: inout Data) {
            var x = v
            while true {
                var byte = UInt8(x & 0x7F)
                x >>= 7
                if x != 0 { byte |= 0x80 }
                buf.append(byte)
                if x == 0 { break }
            }
        }
        var rootDir = Data()
        appendVarint(1, to: &rootDir)                // 1 entry
        appendVarint(0, to: &rootDir)                // tileId = 0
        appendVarint(1, to: &rootDir)                // runLength = 1
        appendVarint(UInt64(png.count), to: &rootDir)// length
        appendVarint(1, to: &rootDir)                // offset = 0 (stored as offset + 1)

        var header = Data(count: 127)
        let magic = Array("PMTiles".utf8)
        for (i, b) in magic.enumerated() { header[i] = b }
        header[7] = 3
        func writeU64LE(_ val: UInt64, at offset: Int) {
            for i in 0..<8 { header[offset + i] = UInt8((val >> (8 * i)) & 0xFF) }
        }
        writeU64LE(127, at: 8)                        // rootDirOffset
        writeU64LE(UInt64(rootDir.count), at: 16)     // rootDirLength
        writeU64LE(0, at: 40)                         // leafDirsOffset
        writeU64LE(UInt64(127 + rootDir.count), at: 56) // tileDataOffset
        header[97] = 1                                // internalCompression = none
        header[98] = 1                                // tileCompression = none
        header[100] = 0                               // minZoom
        header[101] = maxZoom                         // maxZoom

        var out = header
        out.append(rootDir)
        out.append(png)
        return out
    }

    private static func resolveOrSynthesizeSectionalPackSet(
        basePacks: ResolvedAeroPackSet,
        referenceDates: (airacCode: String, validMidUtc: Date, pre28dValid56dUtc: Date, allExpiredUtc: Date),
        directory: URL
    ) throws -> (packs: ResolvedAeroPackSet, secPack: InstalledAeroPack, tier1Coord: String) {
        if let realSec = basePacks.vfrSectional {
            return (basePacks, realSec, "12/1204/1541")
        }
        var template = try #require(basePacks.airspace ?? basePacks.waypoints)
        let data = makeMinimalValidPmtilesData(maxZoom: 12, extraPayloadBytes: 1_200)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let pmtilesUrl = directory.appendingPathComponent("synthetic_vfr_sec.pmtiles")
        try data.write(to: pmtilesUrl)
        template.authority = .faaVfrSectional
        template.filePath = pmtilesUrl.path
        template.sizeBytes = Int64(data.count)
        template.sha256Hex = sha256Hex(data)
        template.minZoom = 0
        template.maxZoom = 12
        template.bounds = [-180.0, -85.0, 180.0, 85.0]
        _ = referenceDates
        let updated = ResolvedAeroPackSet(
            airspace: basePacks.airspace,
            waypoints: basePacks.waypoints,
            airportSurface: basePacks.airportSurface,
            cifpProcedures: basePacks.cifpProcedures,
            dtppPlates: basePacks.dtppPlates,
            vfrSectional: template,
            vfrTerminal: basePacks.vfrTerminal,
            ifrLow: basePacks.ifrLow,
            ifrHigh: basePacks.ifrHigh
        )
        return (updated, template, "0/0/0")
    }

    private static func sendRawHttpOnSingleKeepAliveConnection(
        port: UInt16,
        requests: [String]
    ) async throws -> ([String], [Data]) {
        final class ConnBox: @unchecked Sendable {
            private let lock = NSLock()
            private var readyCont: CheckedContinuation<Void, Error>?
            func setReadyContinuation(_ cont: CheckedContinuation<Void, Error>, startConn: @escaping () -> Void) {
                lock.withLock {
                    readyCont = cont
                }
                startConn()
            }
            func resumeReady(_ err: Error? = nil) {
                let c: CheckedContinuation<Void, Error>? = lock.withLock {
                    let existing = readyCont
                    readyCont = nil
                    return existing
                }
                if let err { c?.resume(throwing: err) } else { c?.resume(returning: ()) }
            }
        }
        let endpoint = NWEndpoint.hostPort(host: .ipv4(IPv4Address("127.0.0.1")!), port: NWEndpoint.Port(rawValue: port)!)
        let conn = NWConnection(to: endpoint, using: .tcp)
        let q = DispatchQueue(label: "test.keepalive.client")
        let box = ConnBox()
        conn.stateUpdateHandler = { state in
            switch state {
            case .ready:
                box.resumeReady()
            case .failed(let err):
                box.resumeReady(err)
            default:
                break
            }
        }
        try await withCheckedThrowingContinuation { cont in
            box.setReadyContinuation(cont) {
                conn.start(queue: q)
            }
        }
        defer { conn.cancel() }

        var headers: [String] = []
        var bodies: [Data] = []
        var buffer = Data()

        for path in requests {
            let reqStr = "GET \(path) HTTP/1.1\r\nHost: 127.0.0.1:\(port)\r\nConnection: keep-alive\r\n\r\n"
            try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
                conn.send(content: Data(reqStr.utf8), completion: .contentProcessed { err in
                    if let err { cont.resume(throwing: err) } else { cont.resume(returning: ()) }
                })
            }

            while buffer.range(of: Data("\r\n\r\n".utf8)) == nil {
                let chunk: Data = try await withCheckedThrowingContinuation { cont in
                    conn.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { data, _, isComplete, err in
                        if let err { cont.resume(throwing: err); return }
                        if let data, !data.isEmpty { cont.resume(returning: data); return }
                        if isComplete {
                            cont.resume(throwing: NSError(domain: "TestHTTP", code: 1))
                        } else {
                            cont.resume(returning: Data())
                        }
                    }
                }
                buffer.append(chunk)
            }
            let sep = buffer.range(of: Data("\r\n\r\n".utf8))!
            let hdrData = buffer.subdata(in: 0..<sep.lowerBound)
            buffer.removeSubrange(0..<sep.upperBound)
            let hdrStr = String(data: hdrData, encoding: .utf8) ?? ""
            var contentLen = 0
            for line in hdrStr.components(separatedBy: "\r\n") {
                if line.lowercased().hasPrefix("content-length:") {
                    contentLen = Int(line.split(separator: ":").last?.trimmingCharacters(in: .whitespaces) ?? "0") ?? 0
                }
            }
            while buffer.count < contentLen {
                let chunk: Data = try await withCheckedThrowingContinuation { cont in
                    conn.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { data, _, _, err in
                        if let err { cont.resume(throwing: err); return }
                        cont.resume(returning: data ?? Data())
                    }
                }
                buffer.append(chunk)
            }
            let bodyData = buffer.subdata(in: 0..<contentLen)
            buffer.removeSubrange(0..<contentLen)
            headers.append(hdrStr)
            bodies.append(bodyData)
        }
        return (headers, bodies)
    }

    private final class LocalMockHttpServer: @unchecked Sendable {
        struct Response {
            let data: Data
            let contentType: String
        }
        private let lock = NSLock()
        private var routes: [String: Response]
        private var listener: NWListener?
        private let queue = DispatchQueue(label: "test.mock.http.server")
        private(set) var port: UInt16 = 0

        init(routes: [String: Response]) throws {
            self.routes = routes
            let params = NWParameters.tcp
            params.allowLocalEndpointReuse = true
            params.requiredLocalEndpoint = NWEndpoint.hostPort(host: .ipv4(IPv4Address("127.0.0.1")!), port: .any)
            let listener = try NWListener(using: params)
            self.listener = listener
            final class PortBox: @unchecked Sendable {
                private let lock = NSLock()
                var port: UInt16 = 0
                func set(_ v: UInt16) { lock.withLock { port = v } }
                func get() -> UInt16 { lock.withLock { port } }
            }
            let sem = DispatchSemaphore(value: 0)
            let portBox = PortBox()
            listener.stateUpdateHandler = { state in
                if case .ready = state {
                    portBox.set(listener.port?.rawValue ?? 0)
                    sem.signal()
                }
            }
            listener.newConnectionHandler = { [weak self] conn in
                self?.serve(conn)
            }
            listener.start(queue: queue)
            _ = sem.wait(timeout: .now() + .seconds(2))
            self.port = portBox.get()
        }

        func updateRoutes(_ newRoutes: [String: Response]) {
            lock.lock()
            routes = newRoutes
            lock.unlock()
        }

        func stop() {
            listener?.cancel()
            listener = nil
        }

        private func serve(_ conn: NWConnection) {
            conn.start(queue: queue)
            readRequest(on: conn, accumulated: Data())
        }

        private func readRequest(on conn: NWConnection, accumulated: Data) {
            conn.receive(minimumIncompleteLength: 1, maximumLength: 16_384) { [weak self] data, _, isComplete, _ in
                guard let self else { conn.cancel(); return }
                var buf = accumulated
                if let data { buf.append(data) }
                guard let end = buf.range(of: Data("\r\n\r\n".utf8)) else {
                    if isComplete { conn.cancel() } else { self.readRequest(on: conn, accumulated: buf) }
                    return
                }
                let reqStr = String(data: buf.subdata(in: 0..<end.lowerBound), encoding: .utf8) ?? ""
                let firstLine = reqStr.components(separatedBy: "\r\n").first ?? ""
                let rawPath = firstLine.split(separator: " ").dropFirst().first.map(String.init) ?? "/"
                let path = rawPath.split(separator: "?").first.map(String.init) ?? "/"
                self.lock.lock()
                let matched = self.routes[path]
                self.lock.unlock()

                let body = matched?.data ?? Data()
                let status = matched == nil ? "404 Not Found" : "200 OK"
                let ctype = matched?.contentType ?? "text/plain"
                let hdr = "HTTP/1.1 \(status)\r\nContent-Type: \(ctype)\r\nContent-Length: \(body.count)\r\nConnection: close\r\n\r\n"
                var payload = Data(hdr.utf8)
                payload.append(body)
                conn.send(content: payload, contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { _ in
                    conn.cancel()
                })
            }
        }
    }

    @Test("CIFP enroute airways GeoJSON, great-circle subdivided flight plan legs, and IAC waypoint FFI sprites")
    @MainActor
    func testEnrouteAirwaysGeoJsonAndSubdividedRouteLegs() throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("airways-geojson-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let store = AeroDataPackStore(storeDirectory: tmpDir)
        let dates = try #require(Self.bundledCycleDates(in: store))
        store.setReferenceUtcOverride(dates.validMidUtc)

        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)
        let lowAirways = controller.enrouteAirwaysGeoJson(
            minLat: 40.0,
            minLon: -75.5,
            maxLat: 41.2,
            maxLon: -73.5,
            includeLow: true,
            includeHigh: false
        )
        #expect(lowAirways.contains("\"ident\":\"V3\""))
        #expect(lowAirways.contains("\"family\":\"victor\""))
        #expect(!lowAirways.contains("\"family\":\"jet\""))

        let highAirways = controller.enrouteAirwaysGeoJson(
            minLat: 39.5,
            minLon: -76.5,
            maxLat: 41.5,
            maxLon: -73.0,
            includeLow: false,
            includeHigh: true
        )
        #expect(highAirways.contains("\"family\":\"jet\""))

        // Subdivided great-circle flight-plan leg (`KEWR` -> `KORD` > 300 NM -> > 2 coordinates in LineString).
        controller.setFlightPlanCodes(["KEWR", "KORD"])
        let routeJson = controller.flightPlanGeoJson()
        let routeObj = try #require(
            try JSONSerialization.jsonObject(with: Data(routeJson.utf8)) as? [String: Any]
        )
        let features = try #require(routeObj["features"] as? [[String: Any]])
        let legFeat = try #require(features.first {
            (($0["properties"] as? [String: Any])?["kind"] as? String) == "active_leg"
        })
        let coords = try #require((legFeat["geometry"] as? [String: Any])?["coordinates"] as? [[Double]])
        #expect(coords.count >= 10)

        // Newly refined IAC 1 hollow open RNAV waypoint sprite renders cleanly via Swift-FFI bridge.
        let openStar = try #require(FlightDeckAeroSpriteRenderer.renderRgba(spec: "fix_wp_open", pixelRatio: 2.0))
        #expect(openStar.width >= 32)
        let cx = Int(openStar.width / 2)
        let cy = Int(openStar.height / 2)
        let centerAlpha = openStar.rgba[(cy * Int(openStar.width) + cx) * 4 + 3]
        #expect(centerAlpha == 0)

        // Past CIFP cycle expiry -> enroute airways must fail closed.
        let expiredUtc = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-25T12:00:00Z"))
        store.setReferenceUtcOverride(expiredUtc)
        let expiredAirways = controller.enrouteAirwaysGeoJson(
            minLat: 40.0,
            minLon: -75.5,
            maxLat: 41.2,
            maxLon: -73.5,
            includeLow: true,
            includeHigh: true
        )
        #expect(expiredAirways == "{\"type\":\"FeatureCollection\",\"features\":[]}")
    }

    @Test("AeroChartTileProxy serves bundled OpenMapTiles z0..z5 + Noto Sans fonts offline and fast-fails uncached z14")
    func testOfflineBasemapPmtilesBundledFontsAndFastFail() async throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("offline-basemap-proxy-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }

        let proxy = AeroChartTileProxy(cacheRootDirectory: tmpDir, enableUpstreamFetch: false)
        proxy.setNetworkReachableOverrideForTesting(false)

        let fontsDir = URL(fileURLWithPath: "/Users/fangluo/FSgame-wt-flightdeck/target/ipad-bundle-resources/fonts", isDirectory: true)
        let fontSampleUrl = fontsDir
            .appendingPathComponent("Noto Sans Regular", isDirectory: true)
            .appendingPathComponent("0-255.pbf")
        if FileManager.default.fileExists(atPath: fontSampleUrl.path) {
            proxy.configureBundledFontsDirectory(fontsDir)
        } else {
            let syntheticFonts = tmpDir.appendingPathComponent("bundled-fonts/Noto Sans Regular", isDirectory: true)
            try FileManager.default.createDirectory(at: syntheticFonts, withIntermediateDirectories: true)
            try Data("FAKEPBF".utf8).write(to: syntheticFonts.appendingPathComponent("0-255.pbf"))
            proxy.configureBundledFontsDirectory(tmpDir.appendingPathComponent("bundled-fonts", isDirectory: true))
        }

        let basemapPath = "/Users/fangluo/FSgame-wt-flightdeck/target/ipad-bundle-resources/world_basemap.pmtiles"
        if FileManager.default.fileExists(atPath: basemapPath) {
            proxy.configureBasemapArchive(filePath: basemapPath)
            #expect(proxy.maxAvailableOfflineBasemapZoom() == 5)
        } else {
            #expect(proxy.maxAvailableOfflineBasemapZoom() == 5)
        }

        let glyphsTemplate = try #require(proxy.glyphsTemplateUrl())
        let basemapTemplate = try #require(proxy.basemapTileTemplateUrl())

        let fontUrlStr = glyphsTemplate
            .replacingOccurrences(of: "{fontstack}", with: "Noto%20Sans%20Regular")
            .replacingOccurrences(of: "{range}", with: "0-255")
        let (fontData, fontResp) = try await URLSession.shared.data(from: try #require(URL(string: fontUrlStr)))
        let fontHttp = try #require(fontResp as? HTTPURLResponse)
        #expect(fontHttp.statusCode == 200)
        #expect(!fontData.isEmpty)

        if FileManager.default.fileExists(atPath: basemapPath) {
            let z0UrlStr = basemapTemplate
                .replacingOccurrences(of: "{z}", with: "0")
                .replacingOccurrences(of: "{x}", with: "0")
                .replacingOccurrences(of: "{y}", with: "0")
            let (z0Data, z0Resp) = try await URLSession.shared.data(from: try #require(URL(string: z0UrlStr)))
            let z0Http = try #require(z0Resp as? HTTPURLResponse)
            #expect(z0Http.statusCode == 200)
            #expect(!z0Data.isEmpty)
        }

        let z14UrlStr = basemapTemplate
            .replacingOccurrences(of: "{z}", with: "14")
            .replacingOccurrences(of: "{x}", with: "4816")
            .replacingOccurrences(of: "{y}", with: "6161")
        let (_, z14Resp) = try await URLSession.shared.data(from: try #require(URL(string: z14UrlStr)))
        let z14Http = try #require(z14Resp as? HTTPURLResponse)
        #expect(z14Http.statusCode == 404)
    }

    @Test("MapStylePolicy andFilter merges empty, single, and compound filters flatly without duplicates")
    func mapStylePolicyAndFilter() throws {
        let extras = MapStylePolicy.regularBoundaryFilterClauses

        let single = try #require(MapStylePolicy.andFilter(nil, extra: Array(extras.prefix(1))))
        #expect(MapStylePolicy.valuesStructurallyEqual(single, ["!=", ["get", "maritime"], 1]))

        let multi = try #require(MapStylePolicy.andFilter(nil, extra: extras) as? [Any])
        #expect(multi.first as? String == "all")
        #expect(multi.count == 4)

        let baseSingle: [Any] = ["==", ["get", "admin_level"], 2]
        let wrapped = try #require(MapStylePolicy.andFilter(baseSingle, extra: extras) as? [Any])
        #expect(wrapped.first as? String == "all")
        #expect(wrapped.count == 5)
        #expect(MapStylePolicy.valuesStructurallyEqual(wrapped[1], baseSingle))

        let compound: [Any] = ["all", ["==", ["get", "admin_level"], 2], ["!=", ["get", "maritime"], 1]]
        let flat = try #require(MapStylePolicy.andFilter(compound, extra: extras) as? [Any])
        #expect(flat.first as? String == "all")
        #expect(flat.count == 5)
        for clause in flat.dropFirst() {
            if let arr = clause as? [Any] {
                #expect(arr.first as? String != "all")
            }
        }
    }

    @Test("MapStylePolicy applyDefaultStylePolicy covers place, disputed boundary, regular boundary, and is idempotent")
    func mapStylePolicyIdempotent() throws {
        let style: [String: Any] = [
            "version": 8,
            "layers": [
                [
                    "id": "country-no-filter",
                    "type": "symbol",
                    "source": "openmaptiles",
                    "source-layer": "place",
                ],
                [
                    "id": "state-single-filter",
                    "type": "symbol",
                    "source": "openmaptiles",
                    "source-layer": "place",
                    "filter": ["==", ["get", "class"], "state"],
                ],
                [
                    "id": "boundary_disputed",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                ],
                [
                    "id": "custom_disputed_pred",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "filter": ["all", ["==", ["get", "admin_level"], 2], ["==", ["get", "disputed"], 1]],
                ],
                [
                    "id": "country-boundaries",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "filter": ["all", ["==", ["get", "admin_level"], 2], ["!=", ["get", "maritime"], 1]],
                ],
                [
                    "id": "roads",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "transportation",
                    "filter": ["==", ["get", "class"], "motorway"],
                ],
            ],
        ]

        let first = MapStylePolicy.applyDefaultStylePolicy(style)
        let second = MapStylePolicy.applyDefaultStylePolicy(first)
        #expect(MapStylePolicy.valuesStructurallyEqual(first, second))

        let layers = try #require(first["layers"] as? [[String: Any]])
        for placeIdx in [0, 1] {
            let filterArr = try #require(layers[placeIdx]["filter"] as? [Any])
            #expect(filterArr.first as? String == "all")
            for clause in MapStylePolicy.placeFilterClauses {
                #expect(filterArr.dropFirst().contains { MapStylePolicy.valuesStructurallyEqual($0, clause) })
            }
        }

        let disputedExpected: [Any] = ["!", ["in", ["get", "claimed_by"], ["literal", ["RU", "UA"]]]]
        #expect(MapStylePolicy.valuesStructurallyEqual(layers[2]["filter"] as Any, disputedExpected))

        let customDisputedArr = try #require(layers[3]["filter"] as? [Any])
        #expect(customDisputedArr.dropFirst().contains { MapStylePolicy.valuesStructurallyEqual($0, disputedExpected) })

        let regularArr = try #require(layers[4]["filter"] as? [Any])
        #expect(regularArr.count == 5)
        #expect(regularArr.dropFirst().contains { MapStylePolicy.valuesStructurallyEqual($0, ["!=", ["get", "disputed"], 1]) })
        #expect(regularArr.dropFirst().contains { MapStylePolicy.valuesStructurallyEqual($0, ["!", ["has", "claimed_by"]]) })

        #expect((layers[5]["id"] as? String) == MapStylePolicy.kerchBorderLayerId)
        #expect((layers[5]["type"] as? String) == "line")
        #expect((layers[5]["source"] as? String) == MapStylePolicy.kerchBorderSourceId)
        let sources = try #require(first["sources"] as? [String: Any])
        let kerchSource = try #require(sources[MapStylePolicy.kerchBorderSourceId] as? [String: Any])
        #expect((kerchSource["type"] as? String) == "geojson")
        let kerchData = try #require(kerchSource["data"] as? [String: Any])
        let kerchFeatures = try #require(kerchData["features"] as? [[String: Any]])
        #expect((kerchFeatures.first?["id"] as? Int) == 900_001)
        let kerchGeom = try #require(kerchFeatures.first?["geometry"] as? [String: Any])
        let kerchCoords = try #require(kerchGeom["coordinates"] as? [[Double]])
        #expect(kerchCoords.count == 15)

        #expect((layers[6]["id"] as? String) == "roads")
        #expect(MapStylePolicy.valuesStructurallyEqual(layers[6]["filter"] as Any, ["==", ["get", "class"], "motorway"]))

        let rawData = try JSONSerialization.data(withJSONObject: style, options: [.sortedKeys])
        let rawJson = try #require(String(data: rawData, encoding: .utf8))
        let jsonOnce = MapStylePolicy.applyDefaultStylePolicy(json: rawJson)
        let jsonTwice = MapStylePolicy.applyDefaultStylePolicy(json: jsonOnce)
        #expect(jsonOnce == jsonTwice)

        let noCountryStyle: [String: Any] = [
            "version": 8,
            "sources": [:] as [String: Any],
            "layers": [
                [
                    "id": "state-boundaries",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "filter": ["==", ["get", "admin_level"], 4],
                ],
                [
                    "id": "boundary_disputed",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "filter": ["==", ["get", "admin_level"], 2],
                ],
            ],
        ]
        let noCountryApplied = MapStylePolicy.applyDefaultStylePolicy(noCountryStyle)
        let noCountrySources = try #require(noCountryApplied["sources"] as? [String: Any])
        #expect(noCountrySources[MapStylePolicy.kerchBorderSourceId] == nil)
        let noCountryLayers = try #require(noCountryApplied["layers"] as? [[String: Any]])
        #expect(!noCountryLayers.contains { ($0["id"] as? String) == MapStylePolicy.kerchBorderLayerId })

        let splitZoomStyle: [String: Any] = [
            "version": 8,
            "layers": [
                [
                    "id": "boundary_country_z0-4",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "maxzoom": 5,
                    "filter": ["==", ["get", "admin_level"], 2],
                    "paint": ["line-color": "#112233", "line-width": 0.6],
                ],
                [
                    "id": "boundary_country_z5-",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "minzoom": 5,
                    "filter": ["==", ["get", "admin_level"], 2],
                    "paint": ["line-color": "#445566", "line-width": 1.2],
                ],
            ],
        ]
        let splitOnce = MapStylePolicy.applyDefaultStylePolicy(splitZoomStyle)
        let splitTwice = MapStylePolicy.applyDefaultStylePolicy(splitOnce)
        #expect(MapStylePolicy.valuesStructurallyEqual(splitOnce, splitTwice))
        let splitLayers = try #require(splitOnce["layers"] as? [[String: Any]])
        let injected = try #require(splitLayers.last)
        #expect((injected["id"] as? String) == MapStylePolicy.kerchBorderLayerId)
        #expect(injected["minzoom"] == nil)
        #expect(injected["maxzoom"] == nil)
        let injectedPaint = try #require(injected["paint"] as? [String: Any])
        #expect((injectedPaint["line-color"] as? String) == "#445566")
    }

    @Test("AeroDataPackStore.computeFileSha256Hex hashes multi-chunk files accurately and throws when missing")
    func computeFileSha256HexMultiChunkAndMissing() throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("sha256-stream-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)

        // > 4 MiB so the POSIX 4 MiB reader executes multiple loop iterations.
        let payloadSize = 5 * 1024 * 1024 + 137
        var payload = Data(count: payloadSize)
        payload.withUnsafeMutableBytes { rawBuf in
            guard let ptr = rawBuf.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            for i in 0..<payloadSize {
                ptr[i] = UInt8((i &* 31 &+ 7) & 0xff)
            }
        }
        let sampleUrl = tmpDir.appendingPathComponent("sample.bin")
        try payload.write(to: sampleUrl)

        let expected = Self.sha256Hex(payload)
        let actual = try AeroDataPackStore.computeFileSha256Hex(at: sampleUrl)
        #expect(actual == expected)

        let missingUrl = tmpDir.appendingPathComponent("does-not-exist.bin")
        var didThrow = false
        do {
            _ = try AeroDataPackStore.computeFileSha256Hex(at: missingUrl)
        } catch {
            didThrow = true
        }
        #expect(didThrow)
    }

    @Test("AeroChartTileProxy reloads reader and bumps sourceGeneration on same-path SHA-256 replacement")
    func tileProxyReloadsOnSamePathSha256Change() throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("proxy-reload-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)

        let archiveUrl = tmpDir.appendingPathComponent("vfr_sectional.pmtiles")
        let dataA = Self.makeMinimalValidPmtilesData(maxZoom: 12, saltByte: 0x01)
        try dataA.write(to: archiveUrl)
        let shaA = Self.sha256Hex(dataA)

        let effFrom = try #require(AiracCycleGrid.parseIso8601Utc("2026-10-29T09:01:00Z"))
        let effUntil = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-24T09:01:00Z"))

        let proxy = AeroChartTileProxy(cacheRootDirectory: tmpDir.appendingPathComponent("cache"), enableUpstreamFetch: false)
        let gen0 = proxy.currentSourceGeneration

        let packA = InstalledAeroPack(
            authority: .faaVfrSectional,
            airacCode: "2611",
            effectiveDate: "2026-10-29",
            expiresDate: "2026-12-24",
            effectiveFromUtc: effFrom,
            effectiveUntilUtc: effUntil,
            sha256Hex: shaA,
            sizeBytes: Int64(dataA.count),
            minZoom: 0,
            maxZoom: 12,
            bounds: [-180.0, 16.6, -63.2, 72.0],
            filePath: archiveUrl.path,
            isBundledSeed: false
        )
        let setA = ResolvedAeroPackSet(
            airspace: nil,
            waypoints: nil,
            vfrSectional: packA,
            vfrTerminal: nil,
            ifrLow: nil,
            ifrHigh: nil
        )
        proxy.configureActivePacks(setA)
        let genAfterA = proxy.currentSourceGeneration
        #expect(genAfterA == gen0 &+ 1)

        // Identical SHA + path -> no-op.
        proxy.configureActivePacks(setA)
        #expect(proxy.currentSourceGeneration == genAfterA)

        // Overwrite same path with new bytes & SHA -> must reload and increment generation.
        let dataB = Self.makeMinimalValidPmtilesData(maxZoom: 12, saltByte: 0x02)
        try dataB.write(to: archiveUrl, options: .atomic)
        let shaB = Self.sha256Hex(dataB)
        #expect(shaB != shaA)

        let packB = InstalledAeroPack(
            authority: .faaVfrSectional,
            airacCode: "2611",
            effectiveDate: "2026-10-29",
            expiresDate: "2026-12-24",
            effectiveFromUtc: effFrom,
            effectiveUntilUtc: effUntil,
            sha256Hex: shaB,
            sizeBytes: Int64(dataB.count),
            minZoom: 0,
            maxZoom: 12,
            bounds: [-180.0, 16.6, -63.2, 72.0],
            filePath: archiveUrl.path,
            isBundledSeed: false
        )
        let setB = ResolvedAeroPackSet(
            airspace: nil,
            waypoints: nil,
            vfrSectional: packB,
            vfrTerminal: nil,
            ifrLow: nil,
            ifrHigh: nil
        )
        proxy.configureActivePacks(setB)
        #expect(proxy.currentSourceGeneration == genAfterA &+ 1)
    }

    @Test("AeroChartTileProxy classifies complete offline archives and fast-fails misses with 404 pmtiles-miss")
    func tileProxyCompleteArchiveFast404() async throws {
        #expect(AeroChartTileProxy.isCompleteOfflineArchive(authority: .faaVfrTerminal, sizeBytes: 185_379_347))
        #expect(AeroChartTileProxy.isCompleteOfflineArchive(authority: .faaIfrHigh, sizeBytes: 73_311_550))
        #expect(AeroChartTileProxy.isCompleteOfflineArchive(authority: .faaVfrSectional, sizeBytes: 7_282_426_365))
        #expect(AeroChartTileProxy.isCompleteOfflineArchive(authority: .faaIfrLow, sizeBytes: 609_482_330))
        #expect(!AeroChartTileProxy.isCompleteOfflineArchive(authority: .faaVfrSectional, sizeBytes: 1_235_326_444))
        #expect(!AeroChartTileProxy.isCompleteOfflineArchive(authority: .faaIfrLow, sizeBytes: 173_147_743))

        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("proxy-complete-404-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)

        let tacUrl = tmpDir.appendingPathComponent("vfr_terminal.pmtiles")
        let tacData = Self.makeMinimalValidPmtilesData(maxZoom: 12, saltByte: 0x05)
        try tacData.write(to: tacUrl)

        let effFrom = try #require(AiracCycleGrid.parseIso8601Utc("2026-10-29T09:01:00Z"))
        let effUntil = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-24T09:01:00Z"))
        let evalUtc = try #require(AiracCycleGrid.parseIso8601Utc("2026-11-28T23:00:00Z"))

        let tacPack = InstalledAeroPack(
            authority: .faaVfrTerminal,
            airacCode: "2611",
            effectiveDate: "2026-10-29",
            expiresDate: "2026-12-24",
            effectiveFromUtc: effFrom,
            effectiveUntilUtc: effUntil,
            sha256Hex: Self.sha256Hex(tacData),
            sizeBytes: Int64(tacData.count),
            minZoom: 0,
            maxZoom: 12,
            bounds: [-123.75, 31.65, -68.90, 49.15],
            filePath: tacUrl.path,
            isBundledSeed: true
        )

        let proxy = AeroChartTileProxy(
            cacheRootDirectory: tmpDir.appendingPathComponent("cache"),
            enableUpstreamFetch: false
        )
        proxy.setNetworkReachableOverrideForTesting(false)
        proxy.configureActivePacks(
            ResolvedAeroPackSet(
                airspace: nil,
                waypoints: nil,
                vfrSectional: nil,
                vfrTerminal: tacPack,
                ifrLow: nil,
                ifrHigh: nil
            ),
            referenceUtcOverride: evalUtc
        )
        let port = try #require(proxy.startIfNeeded())

        // Requesting a tile outside the sparse TAC footprint inside [0, 12] must return 404 immediately
        // instead of 503 offline retry stall.
        let missUrl = try #require(
            URL(string: "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrTerminal.rawValue)/2026-10-29/12/1198/1520")
        )
        let (_, resp) = try await URLSession.shared.data(from: missUrl)
        let http = try #require(resp as? HTTPURLResponse)
        #expect(http.statusCode == 404)
        #expect(http.value(forHTTPHeaderField: "X-Sokoly-Tile-Tier") == "pmtiles-miss")
    }

    @Test("FlightDeckAeroStyleLayers exports canonical mag-rose map alignment, horizon fallback, and beacon gating")
    func rustAeroStyleLayersFfiBridge() throws {
        let iac = FlightDeckAeroStyleLayers.iacRunwayLayers(sourceName: "aero_nav_points", onPaperChart: false)
        #expect(iac.isEmpty)

        let symbols = FlightDeckAeroStyleLayers.symbolLayers(sourceName: "aero_nav_points", onPaperChart: false)
        let rose = try #require(symbols.first { ($0["id"] as? String) == "aero-navaid-mag-rose" })
        let roseLayout = try #require(rose["layout"] as? [String: Any])
        #expect(roseLayout["icon-pitch-alignment"] as? String == "map")
        #expect(roseLayout["icon-rotation-alignment"] as? String == "map")

        let fallback = try #require(symbols.first { ($0["id"] as? String) == "aero-point-distant-fallback" })
        #expect(fallback["maxzoom"] as? Double == 8.5)
        let preT0 = try #require(symbols.first { ($0["id"] as? String) == "aero-airport-pre-upright-t0" })
        #expect(preT0["maxzoom"] as? Double == 8.5)
        let detail = try #require(symbols.first { ($0["id"] as? String) == "aero-airport-detail-symbol" })
        #expect(detail["minzoom"] as? Double == 12.2)

        let briefingResolved = FlightDeckAeroStyleLayers.resolveStyleConfig(
            preset: .briefing,
            overrides: MapStyleOverridesModel(casingWidthScale: 0.8, showDetailArpCircle: false)
        )
        #expect(briefingResolved.preset == "briefing")
        #expect(!briefingResolved.airport.showDetailArpCircle)
        #expect(briefingResolved.airspace.showControlledAltitudeLabels)

        let ifrHighResolved = FlightDeckAeroStyleLayers.resolveStyleConfig(preset: .ifrHigh)
        #expect(ifrHighResolved.preset == "ifr_high")
        #expect(!ifrHighResolved.airspace.showControlledAltitudeLabels)
        #expect(ifrHighResolved.airspace.highAltitudeSuaOnly)
        #expect(ifrHighResolved.navdata.minAirportRunwayFt == 5_000)
        #expect(ifrHighResolved.navdata.hardSurfaceAirportsOnly)
        #expect(!ifrHighResolved.navdata.showVfrWaypoints)

        let ifrOverrideResolved = FlightDeckAeroStyleLayers.resolveStyleConfig(
            preset: .ifrLow,
            overrides: MapStyleOverridesModel(
                showControlledAirspaceLabels: true,
                minAirportRunwayFt: 3_000
            )
        )
        #expect(ifrOverrideResolved.airspace.showControlledAltitudeLabels)
        #expect(ifrOverrideResolved.navdata.minAirportRunwayFt == 3_000)
        let briefingSymbols = FlightDeckAeroStyleLayers.symbolLayers(
            sourceName: "aero_nav_points",
            onPaperChart: false,
            preset: .briefing,
            overrides: MapStyleOverridesModel(showDetailArpCircle: false)
        )
        #expect(!briefingSymbols.contains { ($0["id"] as? String) == "aero-airport-detail-symbol" })

        let beacons = FlightDeckAeroStyleLayers.physicalBeaconLayers(sourceName: "airport_beacons", onPaperChart: false)
        let labelIdx = try #require(beacons.firstIndex { ($0["id"] as? String) == "aero-airport-beacon-label" })
        let starIdx = try #require(beacons.firstIndex { ($0["id"] as? String) == "aero-airport-beacon-physical" })
        #expect(labelIdx < starIdx)
        let star = beacons[starIdx]
        let starMinZoom = try #require(star["minzoom"] as? Double)
        #expect(starMinZoom >= 10.5)
        let starLayout = try #require(star["layout"] as? [String: Any])
        #expect(starLayout["icon-allow-overlap"] as? Bool == true)
        #expect(starLayout["icon-ignore-placement"] as? Bool == true)
    }

    @Test("RouteLegMetrics.greatCircleSamples bows long arcs north, preserves endpoints, and handles zero-length legs")
    func greatCircleSamplesMatchesLongArcAndDegenerateEndpoints() throws {
        let earthR = 6_371_008.8
        let samples = RouteLegMetrics.greatCircleSamples(
            fromLatDeg: 40.6895,
            fromLonDeg: -74.1687,
            toLatDeg: 39.1803,
            toLonDeg: -120.1322,
            radiusMeters: earthR
        )
        #expect(samples.count <= 129)
        #expect(samples.count >= 100)
        #expect(samples.first?.latDeg == 40.6895)
        #expect(samples.first?.lonDeg == -74.1687)
        #expect(samples.last?.latDeg == 39.1803)
        #expect(samples.last?.lonDeg == -120.1322)
        let mid = samples[samples.count / 2]
        #expect(mid.latDeg > 42.0)

        let degenerate = RouteLegMetrics.greatCircleSamples(
            fromLatDeg: 39.1803,
            fromLonDeg: -120.1322,
            toLatDeg: 39.1803,
            toLonDeg: -120.1322,
            radiusMeters: earthR,
            minSteps: 1
        )
        #expect(degenerate.count == 2)
        #expect(degenerate[0].latDeg == 39.1803)
        #expect(degenerate[1].lonDeg == -120.1322)
    }

    @Test("KJAC ILS Z RWY 19 keeps missed approach after airport, excludes missed distance from ETE & FPN/RI, and emits 3D corridor + vertical profile")
    @MainActor
    func kjacApproachMissedSequencingCorridorAndVerticalProfile() throws {
        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("AeroDataStoreKjacTest-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }

        let store = AeroDataPackStore(storeDirectory: tempStore)
        if let dates = Self.bundledCycleDates(in: store) {
            store.setReferenceUtcOverride(dates.validMidUtc)
        } else if let cifpPack = store.installedPacks.first(where: { $0.authority == .faaCifp }) {
            let mid = Date(
                timeIntervalSince1970: 0.5 * (
                    cifpPack.effectiveFromUtc.timeIntervalSince1970
                        + cifpPack.effectiveUntilUtc.timeIntervalSince1970
                )
            )
            store.setReferenceUtcOverride(mid)
        }
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)

        #expect(CifpProcedureDatabase.parseAltitudeConstraintFeet(from: "+11000 FT") == (11_000, nil))
        #expect(CifpProcedureDatabase.parseAltitudeConstraintFeet(from: "-10000 FT") == (nil, 10_000))
        #expect(CifpProcedureDatabase.parseAltitudeConstraintFeet(from: "6200 FT-10000 FT") == (6_200, 10_000))
        #expect(CifpProcedureDatabase.parseAltitudeConstraintFeet(from: "FL180") == (18_000, nil))

        let kjacApproaches = controller.availableCifpProcedures(forAirport: "KJAC", kind: .approach)
        let ilsz = try #require(kjacApproaches.first { $0.procedureIdent == "I19-Z" || $0.humanTitle.contains("ILS Z") })
        #expect(ilsz.associatedRunwayLabel == "RWY 19")
        let viaMosss = try #require(ilsz.enrouteOrFeederTransitions.first { $0.ident == "MOSSS" }).ident

        controller.setProcedurePreview(ilsz, enrouteOrFeederTransitionIdent: viaMosss, includeMissedApproach: true)
        let previewJson = controller.flightPlanGeoJson()
        #expect(previewJson.contains("\"preview_leg\""))
        #expect(previewJson.contains("\"corridor_wall\""))
        #expect(previewJson.contains("\"corridor_centerline\""))

        controller.setFlightPlanCodes(["MOSSS", "DNW", "KJAC"])
        _ = controller.applyCifpProcedure(ilsz, enrouteOrFeederTransitionIdent: viaMosss, includeMissedApproach: false)
        let distWithoutMissed = controller.totalFlightPlanDistanceNm

        _ = controller.applyCifpProcedure(ilsz, enrouteOrFeederTransitionIdent: viaMosss, includeMissedApproach: true)
        let distWithMissed = controller.totalFlightPlanDistanceNm
        #expect(abs(distWithMissed - distWithoutMissed) < 0.05)

        let idents = controller.flightPlanWaypoints.map(\.ident)
        let kjacIdx = try #require(idents.firstIndex(of: "KJAC"))
        #expect(idents.filter { $0 == "MOSSS" }.count == 1)
        #expect(idents.filter { $0 == "DNW" }.count == 1)
        #expect(controller.flightPlanWaypoints.contains { $0.isMissedApproach })
        if let firstMissedIdx = controller.flightPlanWaypoints.firstIndex(where: { $0.isMissedApproach }) {
            #expect(firstMissedIdx > kjacIdx)
        }

        let summary = controller.compactFlightPlanSummary(from: nil)
        #expect(summary.hasRoute)
        let committedJson = controller.flightPlanGeoJson()
        #expect(committedJson.contains("\"missed_leg\""))
        #expect(committedJson.contains("\"corridor_wall\""))
        #expect(committedJson.contains("\"corridor_centerline\""))

        let packets = controller.sendPlanToPanel(mode: .enrouteFixesOnly)
        #expect(!packets.isEmpty)
        controller.refreshPanelAndSurveillanceStatus()
        #expect(controller.panelStatus.panelLastTxFpnRaw.hasPrefix("FPN/RI:F:MOSSS"))
        #expect(controller.panelStatus.panelLastTxFpnRaw.contains(":F:KJAC"))
        #expect(!controller.panelStatus.panelLastTxFpnRaw.contains("KICNE"))

        let zibiv = try #require(controller.flightPlanWaypoints.first { $0.ident == "ZIBIV" })
        let own = OwnshipSnapshot(latitudeDeg: zibiv.latitudeDeg, longitudeDeg: zibiv.longitudeDeg, altitudeMslM: 11_000.0 / 3.28084)
        let gsSnap = try #require(controller.buildVerticalProfileSnapshot(ownship: own))
        #expect(gsSnap.fixes.count >= 4)
        #expect(gsSnap.totalDistanceNm > 10.0)
        #expect(gsSnap.ownshipDistanceNm != nil)
        for i in 1..<gsSnap.fixes.count {
            #expect(gsSnap.fixes[i].distanceNm >= gsSnap.fixes[i - 1].distanceNm)
        }

        controller.approachGuidanceMode = .nonPrecisionStepdown
        let stepJson = controller.flightPlanGeoJson()
        #expect(stepJson.contains("\"stepdown\""))
        let stepSnap = try #require(controller.buildVerticalProfileSnapshot(ownship: own))
        #expect(stepSnap.guidanceMode == ApproachVerticalGuidanceMode.nonPrecisionStepdown)
        #expect(stepSnap.vdpDistanceNm != nil)
    }

    @Test("NATO phonetic parser normalizes spoken Siri fixes and tail numbers")
    func phoneticParserNormalizesSpokenIdentifiers() {
        #expect(AviationPhoneticParser.normalizeIdentifier("November five one") == "N51")
        #expect(AviationPhoneticParser.normalizeIdentifier("Kilo Delta Oscar Victor") == "KDOV")
        #expect(AviationPhoneticParser.normalizeIdentifier("four seven november") == "47N")
        #expect(AviationPhoneticParser.normalizeIdentifier("N51") == "N51")
        #expect(AviationPhoneticParser.normalizeIdentifier("niner tree fife") == "935")
    }

    @MainActor
    @Test("User aircraft fleet store, default tail management, and route briefing draft sync")
    func aircraftFleetAndRouteDraftSync() throws {
        let suiteName = "FlightDeckKitTests.fleet.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let fleetStore = AircraftFleetStore(defaults: defaults)
        let settingsStore = BriefingSettingsStore(defaults: defaults, useKeychain: false)
        let routeStore = RouteSnapshotStore(defaults: defaults)

        let custom = UserAircraftProfile(
            tailNumber: "n999sr",
            icaoType: "sr22",
            displayName: "Cirrus Demo",
            cruiseKtas: 172.0,
            fuelFlowGph: 14.2,
            defaultCruiseAltitudeFt: 8500,
            defaultFlightRules: .ifr,
            isDefault: true
        )
        _ = fleetStore.upsert(custom)

        let tempStore = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckKitTests.fleetStore.\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tempStore, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tempStore) }

        let store = AeroDataPackStore(storeDirectory: tempStore)
        let dates = try #require(Self.bundledCycleDates(in: store))
        store.setReferenceUtcOverride(dates.validMidUtc)

        let controller = FlightDeckController(
            body: .earthWgs84Egm96,
            dataPackStore: store,
            fleetStore: fleetStore,
            briefingSettingsStore: settingsStore,
            routeSnapshotStore: routeStore
        )

        #expect(controller.selectedAircraft.tailNumber == "N999SR")
        #expect(controller.plannedCruiseKtas == 172.0)
        #expect(controller.plannedFuelFlowGph == 14.2)

        controller.setFlightPlanCodes(["KEWR", "SBJ", "N51"])
        let draft = try #require(controller.buildCurrentRouteBriefingDraft())
        #expect(draft.departure == "KEWR")
        #expect(draft.destination == "N51")
        #expect(draft.routeString == "SBJ")
        #expect(draft.aircraftTailNumber == "N999SR")
        #expect(draft.aircraftType == "SR22")
        #expect(draft.flightRules == .ifr)
        #expect(draft.altitudeFt == 8500)

        let persisted = try #require(routeStore.load())
        #expect(persisted.departure == "KEWR")
        #expect(persisted.destination == "N51")
    }

    @Test("Leidos NGB Jackson JSON parser extracts TFR polygons, circles, NOTAMs, METARs, and spoken digest")
    func leidosNgbParserAndGeoJson() throws {
        let sampleJson: [String: Any] = [
            "tfr": [
                "isEmpty": false,
                "temporaryFlightRestrictionList": [
                    [
                        "notamRecord": [
                            "notamNumber": "4/1234",
                            "notamTextPlainText": "TFR over Stadium 3000 ft MSL",
                        ],
                        "geometry": [
                            "shape": [
                                [
                                    "center": ["latitude": 40.6, "longitude": -74.5],
                                    "radius": 3.0,
                                ]
                            ]
                        ],
                    ]
                ],
            ],
            "ddntm": [
                "isEmpty": false,
                "closedUnsafeNotam": [
                    [
                        "location": "N51",
                        "notamRecord": [
                            [
                                "notamLocation": "N51",
                                "notamNumber": "12/001",
                                "notamTextPlainText": "RWY 04/22 CLSD",
                                "notamTextEncoded": "!N51 12/001 N51 RWY 04/22 CLSD",
                                "geometry": [
                                    "location": ["latitude": 40.578, "longitude": -74.736]
                                ],
                            ]
                        ],
                    ]
                ],
            ],
            "metar": [
                "isEmpty": false,
                "metarSection": [
                    [
                        "metars": [
                            [
                                "airportId": "KDOV",
                                "geometry": ["location": ["latitude": 39.1295, "longitude": -75.4659]],
                                "currentMetar": [
                                    "condition": "VFR",
                                    "text": [
                                        "encodedText": "30014G24KT 10SM CLR 10/M02 A2999",
                                        "plainText": "Wind 300&#176; at 14 knots",
                                    ],
                                ],
                            ]
                        ]
                    ]
                ],
            ],
        ]

        let items = LeidosNgbParser.parseAttentionItems(from: sampleJson)
        #expect(items.count == 3)
        #expect(items.contains { $0.category == .tfr && $0.title == "TFR 4/1234" })
        #expect(items.contains { $0.category == .closedUnsafeNotam && $0.code == "N51" })
        let metar = try #require(items.first { $0.category == .metar })
        #expect(metar.flightCategory == "VFR")
        #expect(metar.plainText.contains("300°"))

        let geoJson = BriefingGeoJsonBuilder.buildGeoJson(
            items: items,
            visibleGroups: Set(BriefingFilterGroup.allCases)
        )
        #expect(geoJson.contains("\"tfr_area\""))
        #expect(geoJson.contains("\"airport_badge\""))
        #expect(geoJson.contains("\"metar_ring\""))

        // Every feature carries the attention item id it was built from (map selection / tap).
        let collection = try #require(
            try JSONSerialization.jsonObject(with: Data(geoJson.utf8)) as? [String: Any]
        )
        let features = try #require(collection["features"] as? [[String: Any]])
        #expect(!features.isEmpty)
        let itemIds = Set(items.map(\.id))
        for feature in features {
            let props = try #require(feature["properties"] as? [String: Any])
            let itemId = try #require(props["item_id"] as? String)
            #expect(itemIds.contains(itemId))
        }

        let hiddenTfr = BriefingGeoJsonBuilder.buildGeoJson(
            items: items,
            visibleGroups: Set(BriefingFilterGroup.allCases).subtracting([.tfr])
        )
        #expect(!hiddenTfr.contains("\"tfr_area\""))

        let digest = RustBriefingSummarizer().summarize(
            kind: .area(fixName: "N51", radiusNm: 25),
            tailNumber: "N172SP",
            items: items
        )
        #expect(digest.tfrCount == 1)
        #expect(digest.closedUnsafeNotamCount == 1)
        #expect(digest.spokenSummary.contains("N51"))
        #expect(digest.spokenSummary.contains("N172SP"))
        #expect(digest.spokenSummary.contains("KDOV is VFR"))
    }

    @Test("BriefingSettingsStore tracks auth state and 403 vendor authorization errors surface guidance")
    func briefingAuthStateAndVendorAuthError() throws {
        let suiteName = "FlightDeckKitTests.authState.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let store = BriefingSettingsStore(defaults: defaults, useKeychain: false)
        #expect(store.currentAuthState() == .signedOut)

        let err = BriefingClientError.pilotVendorNotAuthorized(message: "Vendor not authorized")
        let desc = err.errorDescription ?? ""
        #expect(!desc.contains("1800wxbrief"))
        #expect(!desc.contains("Leidos"))
        #expect(desc.contains("Service Provider Authorization"))
    }

    @Test("LeidosBriefingClient omits aircraftIdentifier and webUserName when notABriefing is true")
    func leidosBriefingPayloadsRespectNotABriefingRule() throws {
        let draft = CurrentRouteBriefingDraft(
            departure: "KDOV",
            destination: "KPHL",
            routeString: "DCT",
            flightDurationIso: "PT35M",
            altitudeFt: 5500,
            speedKt: 120,
            aircraftTailNumber: "N172SP",
            aircraftType: "C172",
            flightRules: .vfr
        )
        let aircraft = UserAircraftProfile(
            tailNumber: "N172SP",
            icaoType: "C172",
            defaultFlightRules: .vfr
        )
        let nonRetainedSettings = BriefingRelaySettings(
            webUserName: "pilot@example.com",
            notABriefing: true
        )
        let depUnix = Int64(try #require(ISO8601DateFormatter().date(from: "2026-12-08T15:00:00Z")).timeIntervalSince1970)

        let routeNonRetained = try LeidosBriefingClient.routePayload(
            draft: draft,
            settings: nonRetainedSettings,
            departureUnix: depUnix,
            includeNgbType: true
        )
        #expect(routeNonRetained.body["notABriefing"] as? Bool == true)
        #expect(routeNonRetained.body["departureInstant"] as? String == "2026-12-08T15:00:00Z")
        #expect(routeNonRetained.body["aircraftIdentifier"] == nil)
        #expect(routeNonRetained.body["webUserName"] == nil)
        #expect(routeNonRetained.headerWebUserName.isEmpty)

        let areaNonRetained = try LeidosBriefingClient.areaPayload(
            fixName: "N51",
            radiusNm: 25,
            aircraft: aircraft,
            settings: nonRetainedSettings,
            departureUnix: depUnix,
            includeNgbType: false
        )
        #expect(areaNonRetained.body["notABriefing"] as? Bool == true)
        #expect(areaNonRetained.body["departureInstant"] as? String == "2026-12-08T15:00:00Z")
        #expect(areaNonRetained.body["aircraftIdentifier"] == nil)
        #expect(areaNonRetained.body["webUserName"] == nil)
        #expect(areaNonRetained.headerWebUserName.isEmpty)

        let retainedSettings = BriefingRelaySettings(
            webUserName: "pilot@example.com",
            notABriefing: false
        )

        let routeRetained = try LeidosBriefingClient.routePayload(
            draft: draft,
            settings: retainedSettings,
            departureUnix: depUnix,
            includeNgbType: true
        )
        #expect(routeRetained.body["notABriefing"] as? Bool == false)
        #expect(routeRetained.body["aircraftIdentifier"] as? String == "N172SP")
        #expect(routeRetained.body["webUserName"] as? String == "pilot@example.com")
        #expect(routeRetained.headerWebUserName == "pilot@example.com")

        let areaRetained = try LeidosBriefingClient.areaPayload(
            fixName: "N51",
            radiusNm: 25,
            aircraft: aircraft,
            settings: retainedSettings,
            departureUnix: depUnix,
            includeNgbType: false
        )
        #expect(areaRetained.body["notABriefing"] as? Bool == false)
        #expect(areaRetained.body["aircraftIdentifier"] as? String == "N172SP")
        #expect(areaRetained.body["webUserName"] as? String == "pilot@example.com")
        #expect(areaRetained.headerWebUserName == "pilot@example.com")
    }

    @Test("PR 5A FFI helpers: BriefingGeometry ring, FPL comment metadata, AIRAC 56d cycle, and 503 auth_unavailable")
    func pr5aRustMigrationsAndAuthUnavailable() async throws {
        let ring = try #require(
            BriefingGeometry.circle(centerLatitudeDeg: 40.7, centerLongitudeDeg: -74.2, radiusNm: 5.0)
                .closedPolygonRingLonLat(segments: 12)
        )
        #expect(ring.count == 13)
        #expect(BriefingGeometry.point(latitudeDeg: 40.7, longitudeDeg: -74.2).closedPolygonRingLonLat() == nil)

        let meta = FlightPlanExchange.parseFplCommentMetadata("Fix | ALT:>=3000 | TURN:FO·L")
        #expect(meta.cleanName == "Fix")
        #expect(meta.turnType == .flyOver)
        #expect(meta.turnDirection == .left)

        let oct29 = Date(timeIntervalSince1970: 1_793_264_460)
        let cycle56 = AiracCycleGrid.current56DayChartCycle(at: oct29)
        #expect(cycle56.airacCode == "2611")
        #expect(cycle56.effectiveDate == "2026-10-29")
        #expect(cycle56.expiresDate == "2026-12-24")

        let host = "leidos-auth-unavail.example.test"
        final class ModeBox: @unchecked Sendable {
            var code = "auth_unavailable"
        }
        final class CountingAuth: RelayAuthorizationProvider, @unchecked Sendable {
            var unauthorizedCount = 0
            var retriesOnUnauthorized: Bool { true }
            func authorize(_ request: inout URLRequest) async throws {
                request.setValue("Bearer stub", forHTTPHeaderField: "Authorization")
            }
            func didReceiveUnauthorized() async { unauthorizedCount += 1 }
        }
        let box = ModeBox()
        MockRelayURLProtocol.register(host: host) { _ in
            if box.code == "auth_unavailable" {
                return (503, ["Retry-After": "9"], #"{"error":{"code":"auth_unavailable","message":"oidc jwks unavailable"}}"#)
            }
            return (503, [:], #"{"error":{"code":"leidos_not_configured","message":"not configured"}}"#)
        }
        defer { MockRelayURLProtocol.unregister(host: host) }

        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [MockRelayURLProtocol.self]
        let client = LeidosBriefingClient(session: URLSession(configuration: config))
        let auth = CountingAuth()
        let settings = BriefingRelaySettings(baseURLString: "https://\(host)")

        await #expect(throws: BriefingClientError.authUnavailable(retryAfterSecs: 9, message: "oidc jwks unavailable")) {
            _ = try await client.checkHealth(settings: settings)
        }
        let draft = CurrentRouteBriefingDraft(
            departure: "KTEB", destination: "KPHL", routeString: "DCT",
            flightDurationIso: "PT35M", altitudeFt: 5500, speedKt: 120,
            aircraftTailNumber: "N172SP", aircraftType: "C172", flightRules: .vfr
        )
        let plan = try client.planRouteBriefing(draft: draft, settings: settings)
        await #expect(throws: BriefingClientError.authUnavailable(retryAfterSecs: 9, message: "oidc jwks unavailable")) {
            _ = try await client.fetchNgb(plan, authorizer: auth)
        }
        #expect(auth.unauthorizedCount == 0)

        box.code = "leidos_not_configured"
        await #expect(throws: BriefingClientError.leidosNotConfigured) {
            _ = try await client.fetchNgb(plan, authorizer: auth)
        }
    }
}

private final class MockRelayURLProtocol: URLProtocol, @unchecked Sendable {
    private final class HandlerStore: @unchecked Sendable {
        let lock = NSLock()
        var handlers: [String: (URLRequest) -> (Int, [String: String], String)] = [:]
    }
    private static let store = HandlerStore()

    static func register(host: String, handler: @escaping (URLRequest) -> (Int, [String: String], String)) {
        store.lock.lock()
        store.handlers[host] = handler
        store.lock.unlock()
    }

    static func unregister(host: String) {
        store.lock.lock()
        store.handlers.removeValue(forKey: host)
        store.lock.unlock()
    }

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        guard let url = request.url, let host = url.host else {
            client?.urlProtocol(self, didFailWithError: URLError(.badURL))
            return
        }
        Self.store.lock.lock()
        let handler = Self.store.handlers[host]
        Self.store.lock.unlock()
        guard let handler else {
            client?.urlProtocol(self, didFailWithError: URLError(.cannotFindHost))
            return
        }
        let (status, headers, body) = handler(request)
        let response = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: headers)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }

    override func stopLoading() {}
}
