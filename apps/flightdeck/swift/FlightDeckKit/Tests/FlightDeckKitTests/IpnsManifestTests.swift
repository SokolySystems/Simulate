import Foundation
import Testing
@testable import FlightDeckKit

@Suite("IPNS product manifests")
struct IpnsManifestTests {
    private static let cifpManifest = """
    {"schema_version": 2, "entries": [{"authority": "faa_cifp", "airac": "2612",
      "effective_on": "2026-11-26", "next_effective_on": "2026-12-24",
      "url": "https://example.invalid/cifp.bin", "sha256": "\(String(repeating: "b", count: 64))", "bytes": 10}]}
    """

    private static func tempDirectory() -> URL {
        FileManager.default.temporaryDirectory.appendingPathComponent("ipns-test-\(UUID().uuidString)", isDirectory: true)
    }

    @Test("An IPFS gateway base maps to the same gateway's IPNS path")
    func ipnsUrlFromGatewayBase() {
        let name = "k51qzi5uqu5dexample"
        #expect(AeroDataPackStore.ipnsUrl(name: name, ipfsGatewayBase: "http://100.64.0.20:8080/ipfs")?.absoluteString
            == "http://100.64.0.20:8080/ipns/\(name)")
        #expect(AeroDataPackStore.ipnsUrl(name: name, ipfsGatewayBase: "https://dweb.link/ipfs/")?.absoluteString
            == "https://dweb.link/ipns/\(name)")
        #expect(AeroDataPackStore.ipnsUrl(name: name, ipfsGatewayBase: "https://example.com/files") == nil)
    }

    @Test("Tailscale gateways are tried first for IPNS, the rest keep their order")
    func tailnetGatewaysFirst() {
        let gateways = ["http://192.0.2.10:8080/ipfs", "http://claw.local:8080/ipfs",
                        "http://100.64.0.20:8080/ipfs", "https://ipfs.io/ipfs"]
        #expect(AeroDataPackStore.ipnsGatewayOrder(gateways) == [
            "http://100.64.0.20:8080/ipfs", "http://192.0.2.10:8080/ipfs",
            "http://claw.local:8080/ipfs", "https://ipfs.io/ipfs",
        ])
    }

    @Test("A manifest's top-level ipns map is read; a manifest without one gives none")
    func parsesPublishedNames() {
        let data = Data(#"{"ipns": {"faa_cifp": "k51cifp"}, "entries": []}"#.utf8)
        #expect(AeroDataPackStore.parseIpnsNames(data) == ["faa_cifp": "k51cifp"])
        #expect(AeroDataPackStore.parseIpnsNames(Data(#"{"entries": []}"#.utf8)).isEmpty)
    }

    @Test("Each product comes from the first gateway that serves it, and the cache covers a later miss")
    @MainActor
    func resolvesThenFallsBackToCache() async throws {
        let base = Self.tempDirectory()
        let ipns = base.appendingPathComponent("good/ipns", isDirectory: true)
        try FileManager.default.createDirectory(at: ipns, withIntermediateDirectories: true)
        try Data(Self.cifpManifest.utf8).write(to: ipns.appendingPathComponent("k51cifp"))
        let cache = base.appendingPathComponent("cache", isDirectory: true)
        let store = AeroDataPackStore(storeDirectory: base.appendingPathComponent("store", isDirectory: true))
        let names = ["faa_cifp": "k51cifp", "faa_dtpp": "k51missing"]
        let bad = base.appendingPathComponent("bad/ipfs").absoluteString
        let good = base.appendingPathComponent("good/ipfs").absoluteString

        let live = await store.fetchIpnsProductManifests(names: names, gateways: [bad, good], cacheDirectory: cache)
        #expect(live.map(\.authority) == ["faa_cifp"])

        let offline = await store.fetchIpnsProductManifests(names: names, gateways: [bad], cacheDirectory: cache)
        #expect(offline.map(\.authority) == ["faa_cifp"])
    }

    @Test("Every built-in IPNS name is keyed by an authority the app reads")
    func builtInNamesCoverKnownAuthorities() {
        let names = AeroDataPackStore.productIpnsNames
        #expect(names.count == 9)
        for (authority, name) in names {
            let known = AeroDataAuthority.fromManifestSlug(authority) != nil
                || authority == SectionalChartpack.manifestAuthority
                || ChartSet.all.contains { $0.manifestAuthority == authority }
            #expect(known, "unknown authority \(authority)")
            #expect(name.hasPrefix("k51"), "\(authority) is not an IPNS key name")
        }
    }
}
