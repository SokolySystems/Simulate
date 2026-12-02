import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Public IPFS downloads")
@MainActor
struct IpfsGatewayTests {
    private static let cid = "bafybeiaxstwh74op6cpk6uoavwnsdgd7nljg66zo6fodeihy5x5dnaxiwm"
    private static let releaseUrl = "https://github.com/luofang34/Flightbag/releases/download/airac-2026-11-26/cifp_procedures.bin"

    private func entry() throws -> RemoteAeroManifestEntry {
        let json = """
        {"schema_version": 2, "entries": [{"authority": "faa_cifp", "airac": "2612",
          "effective_on": "2026-11-26", "next_effective_on": "2026-12-24", "url": "\(Self.releaseUrl)",
          "sha256": "\(String(repeating: "b", count: 64))", "bytes": 10, "ipfs_cid": "\(Self.cid)"}]}
        """
        return try #require(AeroDataPackStore.parseRemoteManifestEntries(Data(json.utf8)).first)
    }

    @Test("default gateways are public, so no operator gateway is needed")
    func defaultsArePublic() throws {
        let defaults = AeroDataPackStore.defaultIpfsGatewayBaseUrls
        #expect(defaults.first == "https://ipfs.filebase.io/ipfs")
        for base in defaults {
            let url = try #require(URL(string: base))
            #expect(url.scheme == "https", "\(base) is not HTTPS")
            #expect(!AeroDataPackStore.isLocalOrPrivateUrl(url), "\(base) is a private gateway")
        }
    }

    @Test("a content-addressed pack is fetched from IPFS before its Release URL")
    func ipfsBeforeRelease() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = AeroDataPackStore(storeDirectory: root)
        let saved = store.customIpfsGatewayBaseUrl
        store.customIpfsGatewayBaseUrl = ""
        defer { store.customIpfsGatewayBaseUrl = saved }

        let urls = store.buildCandidateDownloadUrls(for: try entry()).map(\.absoluteString)
        #expect(urls.first == "https://ipfs.filebase.io/ipfs/\(Self.cid)")
        #expect(urls.last == Self.releaseUrl)
        #expect(urls.allSatisfy { URL(string: $0).map { !AeroDataPackStore.isLocalOrPrivateUrl($0) } ?? false })
    }
}
