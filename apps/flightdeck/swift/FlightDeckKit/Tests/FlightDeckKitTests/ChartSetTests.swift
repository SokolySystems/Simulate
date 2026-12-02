import CryptoKit
import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Chart sets")
struct ChartSetTests {
    private static let now = Date(timeIntervalSince1970: 1_796_000_000) // 2026-11-30, inside the 2026-11-26 cycle

    private static func manifest(volumeSha: String, volumeCid: String) -> Data {
        let window = """
        "airac": "2612", "effective_on": "2026-11-26", "next_effective_on": "2026-12-24",
        "effective_from_utc": "2026-11-26T09:01:00Z", "effective_until_utc": "2026-12-24T09:01:00Z"
        """
        let json = """
        {"entries": [
          {"authority": "faa_vfr_sectional_chartpack", \(window), "file": "sectional-ne-1.chartpack",
           "url": "file:///missing", "sha256": "\(String(repeating: "a", count: 64))", "bytes": 10},
          {"authority": "faa_dtpp_volume", \(window), "file": "dtpp-ne-1.bin", "title": "Northeast 1",
           "states": ["CT", "MA"], "url": "file:///missing", "cid": "\(volumeCid)",
           "sha256": "\(volumeSha)", "bytes": \(PlateSourcesTests.packData().count)}
        ]}
        """
        return Data(json.utf8)
    }

    @Test("Members of each set are listed apart, with published titles, states and distinct keys")
    func setsListedApart() throws {
        let entries = AeroDataPackStore.parseRemoteManifestEntries(Self.manifest(volumeSha: "b", volumeCid: "c"))
        let sheet = try #require(ChartSheets.sheets(in: entries, at: Self.now).first)
        let volume = try #require(ChartSheets.sheets(in: entries, at: Self.now, set: .dtppVolumes).first)
        #expect(ChartSheets.sheets(in: entries, at: Self.now).count == 1)
        #expect(sheet.id == "ne-1" && volume.id == "ne-1")
        #expect(volume.title == "Northeast 1" && volume.states == ["CT", "MA"])
        #expect(sheet.key != volume.key)
        #expect(ChartSet.sectional.ownsKey(sheet.key) && !ChartSet.sectional.ownsKey(volume.key))
        #expect(ChartSet.dtppVolumes.ownsKey(volume.key) && !ChartSet.dtppVolumes.ownsKey(sheet.key))
    }

    @Test("A volume entry as the Flightbag publisher writes it is listed with its title, states and CID")
    func publishedVolumeEntryShape() throws {
        let json = """
        {"entries": [{
          "authority": "faa_dtpp_volume", "effective_date": "2026-11-26", "expires_date": "2026-12-24",
          "airac_code": "2612", "effective_from_utc": "2026-11-26T09:01:00Z",
          "effective_until_utc": "2026-12-24T09:01:00Z", "file": "dtpp-ne-1.bin",
          "url": "https://github.com/luofang34/Flightbag/releases/download/airac-2026-11-26/dtpp-ne-1.bin",
          "storage": "release_only", "ipfs_cid": "bafybeifx4afmibq3mfytvwmgi34ohyzedblsabcart74ustgjm5qrxweu4",
          "mirror_urls": [], "size_bytes": 113406187,
          "sha256_hex": "07c27f13db9e31f29be78743c75510fe8b385150aa37ffdfc660e641476e2ca7",
          "upstream_sha256_hex": "0f0f97a668b19826d8f69f4bb88996455f51f0d0682534823168fbffa2793d61",
          "min_zoom": 0, "max_zoom": 16, "bounds": [-179.9, 17.5, -64.0, 71.6],
          "title": "Northeast 1", "states": ["CT", "MA", "ME", "NH", "RI", "VT"]
        }]}
        """
        let entries = AeroDataPackStore.parseRemoteManifestEntries(Data(json.utf8))
        let volume = try #require(ChartSheets.sheets(in: entries, at: Self.now, set: .dtppVolumes).first)
        #expect(volume.id == "ne-1" && volume.key == "dtpp/ne-1")
        #expect(volume.title == "Northeast 1" && volume.states.count == 6)
        #expect(volume.cid == "bafybeifx4afmibq3mfytvwmgi34ohyzedblsabcart74ustgjm5qrxweu4")
        #expect(volume.bytes == 113_406_187)
        #expect(ChartSheets.sheets(in: entries, at: Self.now).isEmpty)
    }

    @Test("Overlapping yearly terrain editions: the newer is listed, and installing it removes the older")
    func newerTerrainEditionReplacesOlder() async throws {
        func entry(_ from: String, _ until: String, cid: String, sha: String) -> String {
            """
            {"authority": "world_terrain_dem_region", "effective_date": "\(from.prefix(10))",
             "expires_date": "\(until.prefix(10))", "airac_code": "", "effective_from_utc": "\(from)",
             "effective_until_utc": "\(until)", "file": "dem-z3-1-2.pmtiles", "url": "file:///missing",
             "ipfs_cid": "\(cid)", "sha256_hex": "\(sha)", "size_bytes": 12, "min_zoom": 8, "max_zoom": 10,
             "title": "North America", "tile_format": "webp", "tile_size": 512, "encoding": "terrarium"}
            """
        }
        let old = Data("PMTiles-old!".utf8), new = Data("PMTiles-new!".utf8)
        let hex = { (d: Data) in SHA256.hash(data: d).map { String(format: "%02x", $0) }.joined() }
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("terrain-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: base) }
        let gateway = base.appendingPathComponent("ipfs", isDirectory: true)
        try FileManager.default.createDirectory(at: gateway, withIntermediateDirectories: true)
        try old.write(to: gateway.appendingPathComponent("bafyold"))
        try new.write(to: gateway.appendingPathComponent("bafynew"))
        // The newer edition is listed first, so keeping the last one seen would pick the older.
        let json = "{\"entries\": [" + entry("2026-09-11T00:00:00Z", "2027-09-11T00:00:00Z", cid: "bafynew", sha: hex(new))
            + "," + entry("2025-09-11T00:00:00Z", "2026-12-31T00:00:00Z", cid: "bafyold", sha: hex(old)) + "]}"
        let entries = AeroDataPackStore.parseRemoteManifestEntries(Data(json.utf8))
        let all = entries.compactMap { ChartSheets.Sheet(entry: $0, set: .terrainRegions) }
        let listed = try #require(ChartSheets.sheets(in: entries, at: Self.now, set: .terrainRegions).first)
        #expect(listed.cid == "bafynew" && listed.title == "North America")
        let root = base.appendingPathComponent("store", isDirectory: true)
        let gw = gateway.absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let older = try #require(all.first { $0.cid == "bafyold" })
        _ = try await ChartSheets.install(older, gatewayBaseUrls: [gw], root: root)
        _ = try await ChartSheets.install(listed, gatewayBaseUrls: [gw], root: root)
        #expect(ChartSheets.installedPaths(at: Self.now, set: .terrainRegions, root: root).count == 2)
        try ChartSheets.removeSupersededEditions(by: listed, at: Self.now, root: root)
        let paths = ChartSheets.installedPaths(at: Self.now, set: .terrainRegions, root: root)
        #expect(paths.count == 1)
        #expect(try Data(contentsOf: URL(fileURLWithPath: try #require(paths.first))) == new)
        // A newer edition not yet in effect leaves the one in use alone.
        let early = Date(timeIntervalSince1970: 1_780_000_000) // 2026-05, before the newer edition
        #expect(!ChartSheets.isInstalled(older, root: root))
        _ = try await ChartSheets.install(older, gatewayBaseUrls: [gw], root: root)
        try ChartSheets.removeSupersededEditions(by: listed, at: early, root: root)
        #expect(ChartSheets.isInstalled(older, root: root))
    }

    @Test("An installed d-TPP volume is found by date and serves its plates")
    func installedVolumeServesPlates() async throws {
        let body = PlateSourcesTests.packData()
        let sha = SHA256.hash(data: body).map { String(format: "%02x", $0) }.joined()
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("chartset-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: base) }
        let gateway = base.appendingPathComponent("ipfs", isDirectory: true)
        try FileManager.default.createDirectory(at: gateway, withIntermediateDirectories: true)
        try body.write(to: gateway.appendingPathComponent("bafyvolume"))
        let root = base.appendingPathComponent("store", isDirectory: true)

        let entries = AeroDataPackStore.parseRemoteManifestEntries(Self.manifest(volumeSha: sha, volumeCid: "bafyvolume"))
        let volume = try #require(ChartSheets.sheets(in: entries, at: Self.now, set: .dtppVolumes).first)
        let gatewayBase = gateway.absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        _ = try await ChartSheets.install(volume, gatewayBaseUrls: [gatewayBase], root: root)

        let paths = ChartSheets.installedPaths(at: Self.now, set: .dtppVolumes, root: root)
        #expect(paths.count == 1)
        #expect(ChartSheets.installedPaths(at: Self.now, root: root).isEmpty)
        let expired = Date(timeIntervalSince1970: 1_800_000_000)
        #expect(ChartSheets.installedPaths(at: expired, set: .dtppVolumes, root: root).isEmpty)

        let source = FaaDtppPlateSource(archives: paths.map { DtppPlateArchive(fileUrl: URL(fileURLWithPath: $0)) })
        let plate = try #require(source.plates(forAirport: "KDEN", kind: .approach).first)
        #expect(source.pdfData(for: plate) == Data("%PDF-plate".utf8))
    }
}
