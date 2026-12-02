import CryptoKit
import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Sectional chart-pack sheets")
struct SectionalChartpackTests {
    private struct Fixture {
        let gateway: URL
        let root: URL
        let body: Data
        let sha: String
        let cid: String
    }

    private static let now = Date(timeIntervalSince1970: 1_796_000_000) // inside 2026-10-29 cycle

    private static func fixture() throws -> Fixture {
        let base = FileManager.default.temporaryDirectory
            .appendingPathComponent("chartpack-test-\(UUID().uuidString)", isDirectory: true)
        let gateway = base.appendingPathComponent("ipfs", isDirectory: true)
        try FileManager.default.createDirectory(at: gateway, withIntermediateDirectories: true)
        let body = Data("MLCHART1".utf8) + Data((0..<4096).map { UInt8($0 % 251) })
        let cid = "bafytestsheet"
        try body.write(to: gateway.appendingPathComponent(cid))
        let sha = SHA256.hash(data: body).map { String(format: "%02x", $0) }.joined()
        return Fixture(gateway: gateway, root: base.appendingPathComponent("store", isDirectory: true),
                       body: body, sha: sha, cid: cid)
    }

    private static func manifest(sheet: String, url: String, sha: String, cid: String) -> Data {
        let json = """
        {"entries": [
          {"authority": "faa_vfr_sectional", "airac": "2610", "effective_on": "2026-10-29",
           "next_effective_on": "2026-12-24", "url": "https://example.invalid/vfr.pmtiles",
           "sha256": "\(String(repeating: "a", count: 64))", "bytes": 1},
          {"authority": "faa_vfr_sectional_chartpack", "airac": "2610", "effective_on": "2026-10-29",
           "next_effective_on": "2026-12-24", "effective_from_utc": "2026-10-29T09:01:00Z",
           "effective_until_utc": "2026-12-24T09:01:00Z", "file": "sectional-\(sheet).chartpack",
           "url": "\(url)", "ipfs_cid": "\(cid)", "sha256_hex": "\(sha)", "size_bytes": 4104,
           "bounds": [-122, 32, -114, 36]},
          {"authority": "faa_vfr_sectional_chartpack", "note": "missing every required field"}
        ]}
        """
        return Data(json.utf8)
    }

    private static func gatewayBase(_ fixture: Fixture) -> String {
        fixture.gateway.absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
    }

    @Test("A malformed manifest entry is skipped without hiding the others")
    func lenientManifest() throws {
        let f = try Self.fixture()
        let entries = AeroDataPackStore.parseRemoteManifestEntries(
            Self.manifest(sheet: "los-angeles", url: "file:///missing", sha: f.sha, cid: f.cid)
        )
        #expect(entries.count == 2)
        let sheets = SectionalChartpack.sheets(in: entries, at: Self.now)
        #expect(sheets.map(\.id) == ["los-angeles"])
        #expect(sheets.first?.title == "Los Angeles")
    }

    @Test("Falls back to the gateway by CID, verifies, and lists the sheet as installed")
    func installsThroughGateway() async throws {
        let f = try Self.fixture()
        let entries = AeroDataPackStore.parseRemoteManifestEntries(
            Self.manifest(sheet: "los-angeles", url: "file:///missing-primary", sha: f.sha, cid: f.cid)
        )
        let sheet = try #require(SectionalChartpack.sheets(in: entries, at: Self.now).first)
        #expect(SectionalChartpack.installedPaths(at: Self.now, root: f.root).isEmpty)
        let path = try await SectionalChartpack.install(sheet, gatewayBaseUrls: [Self.gatewayBase(f)], root: f.root)
        #expect(SectionalChartpack.isInstalled(sheet, root: f.root))
        let resolved = { (p: String) in URL(fileURLWithPath: p).resolvingSymlinksInPath().path }
        #expect(SectionalChartpack.installedPaths(at: Self.now, root: f.root).map(resolved) == [resolved(path)])
        #expect(try Data(contentsOf: URL(fileURLWithPath: path)) == f.body)
    }

    @Test("Rejects a download whose SHA-256 does not match and installs nothing")
    func rejectsWrongDigest() async throws {
        let f = try Self.fixture()
        let entries = AeroDataPackStore.parseRemoteManifestEntries(
            Self.manifest(sheet: "honolulu-inset", url: "file:///missing",
                          sha: String(repeating: "0", count: 64), cid: f.cid)
        )
        let sheet = try #require(SectionalChartpack.sheets(in: entries, at: Self.now).first)
        await #expect(throws: (any Error).self) {
            _ = try await SectionalChartpack.install(sheet, gatewayBaseUrls: [Self.gatewayBase(f)], root: f.root)
        }
        #expect(!SectionalChartpack.isInstalled(sheet, root: f.root))
        #expect(SectionalChartpack.installedPaths(at: Self.now, root: f.root).isEmpty)
    }

    @Test("An installed sheet drops out once its cycle has expired, and removal deletes it")
    func expiryAndRemoval() async throws {
        let f = try Self.fixture()
        let entries = AeroDataPackStore.parseRemoteManifestEntries(
            Self.manifest(sheet: "san-francisco", url: "file:///missing", sha: f.sha, cid: f.cid)
        )
        let sheet = try #require(SectionalChartpack.sheets(in: entries, at: Self.now).first)
        _ = try await SectionalChartpack.install(sheet, gatewayBaseUrls: [Self.gatewayBase(f)], root: f.root)
        #expect(SectionalChartpack.installedPaths(at: Self.now, root: f.root).count == 1)
        let afterCycle = Date(timeIntervalSince1970: 1_800_000_000)
        #expect(SectionalChartpack.sheets(in: entries, at: afterCycle).isEmpty)
        #expect(SectionalChartpack.installedPaths(at: afterCycle, root: f.root).isEmpty)
        try SectionalChartpack.remove(sheet, root: f.root)
        #expect(SectionalChartpack.installedPaths(at: Self.now, root: f.root).isEmpty)
    }
}
