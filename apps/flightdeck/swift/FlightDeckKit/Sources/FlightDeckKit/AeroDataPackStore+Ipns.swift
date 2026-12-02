import Foundation

extension AeroDataPackStore {
    /// Fixed IPNS names by manifest authority, each resolving to a manifest of that authority's
    /// current and upcoming cycles. Published manifests carry the same map under `ipns`, which
    /// takes precedence; this copy lets a fresh install find them with no manifest reachable.
    nonisolated public static let productIpnsNames: [String: String] = [
        "faa_cifp": "k51qzi5uqu5dgf3y2xw7ar4zsdx1kp2x94pbf6p1v4bmhl76dx12b6p9ag8qro",
        "faa_dtpp": "k51qzi5uqu5djhx6ub5dm2t0ori77tx6ahskndxrna1l84pvil8cyzt6m9aua0",
        "faa_ifr_high": "k51qzi5uqu5dk3nc6qac1h7tmyqff6a1cd3nsimp9dhu9eggfyjyj3mr7jnrj5",
        "faa_ifr_low": "k51qzi5uqu5diwapi0ypo94dqa78k4l226l5k04pe4p3zid76h5hkjy05p2p4q",
        "faa_nasr": "k51qzi5uqu5dm8o06lsac1g265hot6pwikp1lh29z4b09k4gyr6xwh4qam9l8o",
        "faa_nasr_waypoints": "k51qzi5uqu5di2o2s862t90duz8kpk9816kyhas8kcf3z5gduecrz0hjl2gxqw",
        "faa_vfr_sectional_chartpack": "k51qzi5uqu5dguvewwm9wzcrvngoyvj5p00gc0j01z7xb4sa57pmbtyspsunrj",
        "faa_vfr_terminal": "k51qzi5uqu5dkw5bmchdj8hk4zpfjx55ulor9hhblkdv6h4aporxqbkekfbws2",
        // World Terrain and every Detailed Terrain region, under one name.
        "world_terrain_dem": "k51qzi5uqu5dlqwy73iu9fd6jouc3zmcogggty2aavociug7klha0plmk3xu67",
    ]

    /// `…/ipns/<name>` on the gateway whose IPFS base is `ipfsGatewayBase` (`…/ipfs`), or `nil`
    /// when the base does not end in `/ipfs`.
    nonisolated public static func ipnsUrl(name: String, ipfsGatewayBase: String) -> URL? {
        let trimmed = ipfsGatewayBase.hasSuffix("/") ? String(ipfsGatewayBase.dropLast()) : ipfsGatewayBase
        guard trimmed.hasSuffix("/ipfs") else { return nil }
        return URL(string: "\(trimmed.dropLast("/ipfs".count))/ipns/\(name)")
    }

    /// The top-level `ipns` map (authority → IPNS name) of a manifest, empty when absent.
    nonisolated public static func parseIpnsNames(_ data: Data) -> [String: String] {
        let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        return (root?["ipns"] as? [String: String]) ?? [:]
    }

    /// Entries of every IPNS product manifest in `names` (authority → name). Each is fetched from
    /// the first gateway in `gateways` that answers in time; a product no gateway resolves falls
    /// back to the copy cached under `cacheDirectory` the last time it did.
    func fetchIpnsProductManifests(
        names: [String: String],
        gateways: [String],
        cacheDirectory: URL
    ) async -> [RemoteAeroManifestEntry] {
        let ordered = Self.ipnsGatewayOrder(gateways)
        let resolved = await withTaskGroup(of: (String, Data?).self) { group in
            for (authority, name) in names {
                group.addTask { (authority, await Self.resolveIpnsManifest(name: name, gateways: ordered)) }
            }
            var results: [String: Data?] = [:]
            for await (authority, data) in group { results[authority] = data }
            return results
        }
        var entries: [RemoteAeroManifestEntry] = []
        for authority in names.keys.sorted() {
            let cacheFile = cacheDirectory.appendingPathComponent("\(authority).json")
            if let data = resolved[authority] ?? nil {
                try? FileManager.default.createDirectory(at: cacheDirectory, withIntermediateDirectories: true)
                try? data.write(to: cacheFile, options: .atomic)
                entries += Self.parseRemoteManifestEntries(data)
            } else if let cached = try? Data(contentsOf: cacheFile) {
                entries += Self.parseRemoteManifestEntries(cached)
            }
        }
        return entries
    }

    /// Gateways for IPNS: Tailscale (`100.*`) ones first, since claw resolves its own names at
    /// once while LAN-only addresses time out away from home; the rest keep their order.
    nonisolated static func ipnsGatewayOrder(_ gateways: [String]) -> [String] {
        let tailnet = gateways.filter { URL(string: $0)?.host?.hasPrefix("100.") == true }
        return tailnet + gateways.filter { !tailnet.contains($0) }
    }

    /// The manifest bytes `name` resolves to on the first gateway that answers with a readable
    /// manifest. Timeouts are short: an unresolvable name must not stall the catalog.
    nonisolated private static func resolveIpnsManifest(name: String, gateways: [String]) async -> Data? {
        for base in gateways {
            guard let url = ipnsUrl(name: name, ipfsGatewayBase: base) else { continue }
            var request = URLRequest(
                url: url,
                cachePolicy: .reloadIgnoringLocalCacheData,
                timeoutInterval: isLocalOrPrivateUrl(url) ? 4.0 : 8.0
            )
            request.setValue("SokolyEFB/0.4 (AeroDataStore)", forHTTPHeaderField: "User-Agent")
            guard let (data, response) = try? await URLSession.shared.data(for: request),
                  (response as? HTTPURLResponse).map({ (200...299).contains($0.statusCode) }) ?? true,
                  !parseRemoteManifestEntries(data).isEmpty else {
                continue
            }
            return data
        }
        return nil
    }
}
