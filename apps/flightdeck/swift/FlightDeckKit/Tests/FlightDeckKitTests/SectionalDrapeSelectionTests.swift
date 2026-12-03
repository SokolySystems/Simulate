import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Tilted terrain Sectional drape selection")
struct SectionalDrapeSelectionTests {
    private static func makeSyntheticChartpack(
        at url: URL,
        boundsDeg: [Double],
        magic: Data = Data("MLCHART1".utf8),
        version: UInt32 = 2
    ) throws {
        let metaObj: [String: Any] = [
            "title": "Synthetic",
            "bounds_deg": boundsDeg,
        ]
        let metaData = try JSONSerialization.data(withJSONObject: metaObj)
        var file = Data(repeating: 0, count: 64)
        file.replaceSubrange(0..<min(magic.count, 8), with: magic.prefix(8))
        var v = version.littleEndian
        withUnsafeBytes(of: &v) { file.replaceSubrange(8..<12, with: $0) }
        var metaOff = UInt64(64).littleEndian
        withUnsafeBytes(of: &metaOff) { file.replaceSubrange(16..<24, with: $0) }
        var metaLen = UInt64(metaData.count).littleEndian
        withUnsafeBytes(of: &metaLen) { file.replaceSubrange(24..<32, with: $0) }
        file.append(metaData)
        try file.write(to: url)
    }

    @Test("ChartpackBoundsReader decodes bounds_deg offline from MLCHART1 v2 headers and rejects invalid files")
    func offlineChartpackBoundsReader() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cp-bounds-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        let validUrl = dir.appendingPathComponent("washington.chartpack")
        try Self.makeSyntheticChartpack(at: validUrl, boundsDeg: [-79.0, 36.0, -72.0, 40.0])
        #expect(ChartpackBoundsReader.boundsDeg(atPath: validUrl.path) == [-79.0, 36.0, -72.0, 40.0])

        let badMagicUrl = dir.appendingPathComponent("bad-magic.chartpack")
        try Self.makeSyntheticChartpack(at: badMagicUrl, boundsDeg: [0, 0, 1, 1], magic: Data("NOTCHART".utf8))
        #expect(ChartpackBoundsReader.readBoundsUncached(atPath: badMagicUrl.path) == nil)

        let badVersionUrl = dir.appendingPathComponent("bad-version.chartpack")
        try Self.makeSyntheticChartpack(at: badVersionUrl, boundsDeg: [0, 0, 1, 1], version: 99)
        #expect(ChartpackBoundsReader.readBoundsUncached(atPath: badVersionUrl.path) == nil)
    }

    @Test("Selects covering East Coast sheets from offline .chartpack headers even without remote catalog bounds")
    func selectsCoveringSheetOfflineWithoutCatalogBounds() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cp-select-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        let sheets: [(String, [Double])] = [
            ("albuquerque", [-109.0, 32.0, -102.0, 36.0]),
            ("anchorage", [-154.0, 60.0, -144.0, 64.0]),
            ("atlanta", [-88.0, 32.0, -81.0, 36.0]),
            ("billings", [-112.0, 44.0, -104.0, 49.0]),
            ("brownsville", [-101.0, 24.0, -96.0, 28.0]),
            ("cheyenne", [-109.0, 40.0, -102.0, 44.0]),
            ("los-angeles", [-121.0, 32.0, -115.0, 36.0]),
            ("new-york", [-77.0, 40.0, -71.0, 44.0]),
            ("washington", [-79.0, 36.0, -72.0, 40.0]),
        ]
        var entries: [(id: String, path: String)] = []
        for (id, bounds) in sheets {
            let url = dir.appendingPathComponent("sectional-\(id).chartpack")
            try Self.makeSyntheticChartpack(at: url, boundsDeg: bounds)
            entries.append((id: id, path: url.path))
        }

        // Camera over Delaware (39.1N, -75.5W): must pick Washington & New York, NOT alphabetically-first Alaska/New Mexico!
        let picked = SectionalDrapeSelector.selectPaths(
            focusLat: 39.1,
            focusLon: -75.5,
            entries: entries,
            catalogBoundsById: [:]
        )
        #expect(!picked.isEmpty)
        #expect(picked.first?.hasSuffix("sectional-washington.chartpack") == true)
        #expect(picked.contains { $0.hasSuffix("sectional-new-york.chartpack") })
        #expect(!picked.contains { $0.hasSuffix("sectional-albuquerque.chartpack") })
    }

    @Test("Hysteresis preserves mounted sheet set on small pans and switches cleanly across regions")
    func hysteresisPreventsThrashOnSmallPans() {
        let entries = [
            (id: "los-angeles", path: "/tmp/la.chartpack"),
            (id: "new-york", path: "/tmp/ny.chartpack"),
            (id: "washington", path: "/tmp/dc.chartpack"),
        ]
        let bounds: [String: [Double]] = [
            "los-angeles": [-121.0, 32.0, -115.0, 36.0],
            "new-york": [-77.0, 40.0, -71.0, 44.0],
            "washington": [-79.0, 36.0, -72.0, 40.0],
        ]

        let initial = SectionalDrapeSelector.selectPaths(
            focusLat: 39.1,
            focusLon: -75.5,
            entries: entries,
            catalogBoundsById: bounds
        )
        #expect(initial.contains("/tmp/dc.chartpack"))

        // Small pan within DC sheet: exact array is preserved without reordering or recreation.
        let pannedSlightly = SectionalDrapeSelector.selectPaths(
            focusLat: 37.5,
            focusLon: -76.5,
            entries: entries,
            catalogBoundsById: bounds,
            previouslySelected: initial
        )
        #expect(pannedSlightly == initial)

        // Fly across CONUS to Los Angeles: must switch to include los-angeles first.
        let switched = SectionalDrapeSelector.selectPaths(
            focusLat: 34.0,
            focusLon: -118.4,
            entries: entries,
            catalogBoundsById: bounds,
            previouslySelected: initial
        )
        #expect(switched.first == "/tmp/la.chartpack")
    }

    @Test("Non-empty installed Sectional set always yields at least one sheet even when distant from catalog bounds")
    func alwaysReturnsNonEmptyWhenAnySheetInstalled() {
        let entries = [
            (id: "los-angeles", path: "/tmp/la.chartpack"),
            (id: "washington", path: "/tmp/dc.chartpack"),
        ]
        let bounds: [String: [Double]] = [
            "los-angeles": [-121.0, 32.0, -115.0, 36.0],
            "washington": [-79.0, 36.0, -72.0, 40.0],
        ]
        // Camera in Europe (far outside CONUS > 8 deg): still picks nearest sheet rather than empty.
        let europe = SectionalDrapeSelector.selectPaths(
            focusLat: 48.85,
            focusLon: 2.35,
            entries: entries,
            catalogBoundsById: bounds
        )
        #expect(!europe.isEmpty)
        #expect(europe.first == "/tmp/dc.chartpack")

        // Even with zero bounds metadata anywhere, still yields sheets deterministically.
        let unbounded = SectionalDrapeSelector.selectPaths(
            focusLat: 48.85,
            focusLon: 2.35,
            entries: entries,
            catalogBoundsById: [:],
            boundsLookup: { _, _ in nil }
        )
        #expect(unbounded == ["/tmp/dc.chartpack", "/tmp/la.chartpack"])
    }

    @Test("ChartsetManifestWriter builds deterministic chartset URL uniting sorted .chartpack files")
    func chartsetManifestWriterIsDeterministicAndValid() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("chartset-manifest-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        #expect(ChartsetManifestWriter.manifestUrl(forPaths: [], cacheDirectory: dir) == nil)

        let urlA = try #require(ChartsetManifestWriter.manifestUrl(
            forPaths: ["/charts/ny.chartpack", "/charts/dc.chartpack", "/charts/ny.chartpack"],
            cacheDirectory: dir
        ))
        let urlB = try #require(ChartsetManifestWriter.manifestUrl(
            forPaths: ["/charts/dc.chartpack", "/charts/ny.chartpack"],
            cacheDirectory: dir
        ))
        #expect(urlA == urlB)
        #expect(urlA.hasPrefix("chartpack://file://"))
        #expect(urlA.hasSuffix(".chartset"))

        let fileUrl = try #require(URL(string: String(urlA.dropFirst("chartpack://".count))))
        let raw = try Data(contentsOf: fileUrl)
        let obj = try #require(JSONSerialization.jsonObject(with: raw) as? [String: Any])
        let packs = try #require(obj["packs"] as? [String])
        #expect(packs == ["file:///charts/dc.chartpack", "file:///charts/ny.chartpack"])
    }
}
