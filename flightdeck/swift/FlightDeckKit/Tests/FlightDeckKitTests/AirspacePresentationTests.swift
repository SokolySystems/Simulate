import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("Airspace placement on FlightDeckPad")
struct AirspacePresentationTests {
    @Test("Chart and inspection styles carry the same translucent signals across the Apple bridge")
    func airspaceLayerBridge() throws {
        let layers = FlightDeckAeroStyleLayers.airspace(
            paper: false, ifr: false, high: false, labels: true,
            classG: false, transition: true, restricted: true, military: true, capEnabled: true
        )
        for stack in [layers, FlightDeckAeroStyleLayers.inspectedAirspace()] {
            let json = try JSONSerialization.data(withJSONObject: stack)
            let parsed = try #require(JSONSerialization.jsonObject(with: json) as? [[String: Any]])
            let paints = parsed.compactMap { $0["paint"] as? [String: Any] }
            let unbounded = try #require(paints.first { $0["fill-extrusion-translucent-profile"] as? String == "fade-top" })
            #expect(unbounded["fill-extrusion-part"] as? String == "walls")
            #expect(unbounded["fill-extrusion-height"] as? Double == 100_000)
            #expect(paints.contains { $0["fill-extrusion-translucent-profile"] as? String == "underside-grid" })
        }
    }

    @Test("Point and catalog inspection use the same active NASR cycle as the globe")
    func activeAirspacePack() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = AeroDataPackStore(storeDirectory: dir)
        let seed = try #require(store.installedPacks.first { $0.authority == .faaNasrAirspace })
        store.setReferenceUtcOverride(seed.effectiveFromUtc.addingTimeInterval(60))
        let active = try #require(store.resolvedPackSet().airspace)
        #expect(PmtilesArchiveReader.preservesAirspaceDatums(atPath: active.filePath))
        let controller = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)
        if active.airacCode == "2612" {
            for (longitude, floor) in [(-74.015, 1800), (-73.999, 1300), (-73.989, 0)] {
                let hits = controller.airspacesAtPoint(latitudeDeg: 40.775, longitudeDeg: longitude)
                let b = try #require(hits.first { $0.classCode == "B" })
                #expect(b.lowerFt == floor)
                #expect(b.upperFt == 7000)
                #expect(b.upperDatum == "msl")
            }
            for (latitude, longitude, bands) in [
                (32.9084778, -117.2972004, [[1800, 3200], [6800, 10000]]),
                (32.8637742, -117.1931751, [[0, 3200], [4800, 10000]]),
                (30.0556019, -90.3619259, [[0, 1000], [2000, 7000]]),
                (30.0616697, -90.3629430, [[600, 1000], [2000, 7000]])
            ] {
                let hits = controller.airspacesAtPoint(latitudeDeg: latitude, longitudeDeg: longitude)
                let shelves = hits.filter { $0.classCode == "B" }.sorted { $0.lowerFt < $1.lowerFt }
                #expect(shelves.map { [$0.lowerFt, $0.upperFt] } == bands)
                #expect(shelves.allSatisfy { $0.upperDatum == "msl" })
                #expect(Set(shelves.map(\.id)).count == 2)
            }
            let tinker = controller.airspacesAtPoint(latitudeDeg: 35.4183456, longitudeDeg: -97.3703442)
            #expect(tinker.contains { $0.classCode == "C" && $0.ident == "TIK" })
            for (ident, datum) in [("R-6604B", "unl"), ("W-155A", "fl"), ("R-2601D", "msl")] {
                let hit = try #require(controller.searchAirspaces(ident).first)
                #expect(hit.upperDatum == datum)
                let geo = try JSONSerialization.jsonObject(with: Data(hit.outlineGeoJson.utf8))
                let features = try #require((geo as? [String: Any])?["features"] as? [[String: Any]])
                let props = try #require(features.first?["properties"] as? [String: Any])
                #expect(props["source_upper_datum"] as? String == datum)
            }
            for (name, datum) in [("KOTZEBUE CLASS E2", "aa"), ("POINT LAY CLASS E5", "aa"),
                                  ("YUMA CLASS E2", "unspecified")] {
                let matches = controller.searchAirspaces(name)
                #expect(matches.contains { $0.upperDatum == datum })
            }
        }
        store.setReferenceUtcOverride(seed.effectiveUntilUtc)
        #expect(store.resolvedPackSet().airspace == nil)
        #expect(controller.searchAirspaces("R-6604B").isEmpty)
        #expect(controller.airspacesAtPoint(latitudeDeg: 40.775, longitudeDeg: -73.999).isEmpty)
    }

    @Test("An otherwise readable PMTiles file without published vertical references cannot supply airspace")
    func incompatibleArchive() throws {
        let fm = FileManager.default
        let dir = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: dir) }
        let resources = dir.appendingPathComponent("resources")
        try fm.createDirectory(at: resources, withIntermediateDirectories: true)
        let store = AeroDataPackStore(storeDirectory: dir.appendingPathComponent("seed"))
        let surface = try #require(store.installedPacks.first { $0.authority == .faaAirportSurface })
        let nasr = try #require(store.installedPacks.first { $0.authority == .faaNasrAirspace })
        let source = URL(fileURLWithPath: nasr.filePath).deletingLastPathComponent()
        let manifest = "flightbag_nasr_manifest.json"
        try fm.copyItem(at: source.appendingPathComponent(manifest), to: resources.appendingPathComponent(manifest))
        let file = resources.appendingPathComponent("airspace.pmtiles")
        try fm.createSymbolicLink(at: file, withDestinationURL: URL(fileURLWithPath: surface.filePath))
        #expect(PmtilesArchiveReader(filePath: file.path) != nil)
        let bad = AeroDataPackStore(storeDirectory: dir.appendingPathComponent("test"), resourceDirectoryOverride: resources)
        #expect(bad.installedPacks.contains { $0.filePath == file.path })
        #expect(bad.resolvedPackSet(at: nasr.effectiveFromUtc).airspace == nil)
    }

    @Test("Camera fallback keeps pressure feet distinct from MSL")
    func ownshipHeight() {
        let mixed = OwnshipSnapshot(altitudeMslM: 335.28, pressureAltitudeFt: 1500)
        let baro = OwnshipSnapshot(pressureAltitudeFt: 1500)
        #expect(mixed.cameraHeightM == 335.28)
        #expect(mixed.mapAltitudeLabel == "1100FT")
        #expect(baro.cameraHeightM == 1500 * 0.3048)
        #expect(baro.mapAltitudeLabel == "1500FT PA")
        #expect(baro.altitudeMslM == nil)
        #expect(OwnshipSnapshot().cameraHeightM == nil)
        #expect(OwnshipSnapshot().mapAltitudeLabel == nil)
        #expect(OwnshipSnapshot(altitudeMslM: -30.48).mapAltitudeLabel == "-100FT")
        #expect(mixed.airspaceCapFt(aboveFt: 200) == 1300)
        #expect(baro.airspaceCapFt(aboveFt: 200) == nil)
        let invalid = OwnshipSnapshot(gnssValid: false, altitudeMslM: 335.28)
        #expect(invalid.airspaceCapFt(aboveFt: 200) == nil)
        #expect(invalid.cameraHeightM == nil)
    }

    @Test("A horizontal-only device fix clears the previous altitude through fusion and the frame bridge")
    func deviceAltitudeLoss() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dir) }
        let controller = FlightDeckController(
            body: .earthWgs84Egm96, dataPackStore: AeroDataPackStore(storeDirectory: dir)
        )
        controller.sourceMode = .connextLiveTcp
        controller.allowDeviceGnssFallback = true
        controller.deviceSensors.stop()
        for (time, accuracy) in [(UInt64(1_000), 5.0), (2_000, 0.0), (3_000, -1.0)] {
            controller.ingestDeviceGnss(
                latitudeDeg: 40.775, longitudeDeg: -73.999,
                gnssAltitudeM: DeviceSensorBridge.mslHeight(335.28, verticalAccuracy: accuracy),
                pressureAltitudeFt: 1500, groundSpeedKt: 0, nowMs: time
            )
            let own = try #require(controller.stepFrame(nowMs: time + 20)).ownship
            #expect(own.gnssValid)
            #expect(own.cameraHeightM == (accuracy > 0 ? 335.28 : 1500 * 0.3048))
            #expect(own.airspaceCapFt(aboveFt: 200) == (accuracy > 0 ? 1300 : nil))
        }
        controller.ingestDeviceGnss(
            latitudeDeg: 40.775, longitudeDeg: -73.999, gnssAltitudeM: nil,
            pressureAltitudeFt: nil, groundSpeedKt: 0, nowMs: 4_000
        )
        let horizontal = try #require(controller.stepFrame(nowMs: 4_020)).ownship
        #expect(horizontal.gnssValid)
        #expect(horizontal.cameraHeightM == nil)
        #expect(horizontal.mapAltitudeLabel == nil)
        #expect(DeviceSensorBridge.mslHeight(-22.3, verticalAccuracy: 1) == -22.3)
        #expect(DeviceSensorBridge.mslHeight(.nan, verticalAccuracy: 1) == nil)
    }

    @Test("Reported sea level and an absent or terrain-relative replay height stay distinct")
    func replayHeight() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dir) }
        let controller = FlightDeckController(
            body: .earthWgs84Egm96, dataPackStore: AeroDataPackStore(storeDirectory: dir)
        )
        for (mode, height, absolute) in [
            ("absolute", ",0", true), ("absolute", "", false), ("relativeToGround", ",335.28", false)
        ] {
            let xml = """
            <kml><Placemark><LineString><altitudeMode>\(mode)</altitudeMode>
            <coordinates>-74,40.77\(height) -74,40.78\(height)</coordinates></LineString></Placemark></kml>
            """
            try #require(controller.loadKmlData(Data(xml.utf8)))
            controller.setKmlPlayback(paused: true, speedMultiplier: 1)
            #expect(controller.kmlPlayback.coordinates.count == 2)
            #expect(controller.kmlPlayback.hasAltitudeProfile == absolute)
            let own = try #require(controller.latestFrame?.ownship)
            #expect(own.gnssValid)
            #expect(own.airspaceCapFt(aboveFt: 200) == (absolute ? 200 : nil))
        }
    }
}
