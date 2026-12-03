import Foundation

/// Reads geographic bounding boxes directly from local `MLCHART1` v2 `.chartpack` headers so
/// offline tilted terrain draping selects the right Sectional sheets without a catalog download.
public enum ChartpackBoundsReader {
    private static let magic = Data("MLCHART1".utf8)
    private static let supportedFormatVersion: UInt32 = 2
    private static let headerBytes = 64
    private static let maxMetadataBytes = 4 * 1024 * 1024

    private final class BoundsCache: @unchecked Sendable {
        private let lock = NSLock()
        private var boundsByPath: [String: [Double]] = [:]

        func get(_ path: String) -> [Double]? {
            lock.withLock { boundsByPath[path] }
        }

        func set(_ path: String, bounds: [Double]) {
            lock.withLock { boundsByPath[path] = bounds }
        }
    }

    private static let cache = BoundsCache()

    private struct MetadataEnvelope: Decodable {
        let boundsDeg: [Double]?

        enum CodingKeys: String, CodingKey {
            case boundsDeg = "bounds_deg"
        }
    }

    /// Returns `[west, south, east, north]` degrees from the `.chartpack` header, cached in memory
    /// by file path. Returns `nil` when the file is missing, invalid, or lacks valid bounds.
    public static func boundsDeg(atPath path: String) -> [Double]? {
        if let cached = cache.get(path) {
            return cached
        }
        guard let parsed = readBoundsUncached(atPath: path) else {
            return nil
        }
        cache.set(path, bounds: parsed)
        return parsed
    }

    static func readBoundsUncached(atPath path: String) -> [Double]? {
        guard let handle = FileHandle(forReadingAtPath: path) else {
            return nil
        }
        defer { try? handle.close() }
        guard let header = try? handle.read(upToCount: headerBytes),
              header.count == headerBytes,
              header.prefix(magic.count) == magic,
              let version = readUInt32LE(header, at: 8),
              version == supportedFormatVersion,
              let metadataOffset = readUInt64LE(header, at: 16),
              let metadataLength = readUInt64LE(header, at: 24),
              metadataLength > 0,
              metadataLength <= UInt64(maxMetadataBytes) else {
            return nil
        }
        do {
            try handle.seek(toOffset: metadataOffset)
            guard let jsonBytes = try handle.read(upToCount: Int(metadataLength)),
                  jsonBytes.count == Int(metadataLength) else {
                return nil
            }
            let envelope = try JSONDecoder().decode(MetadataEnvelope.self, from: jsonBytes)
            guard let bounds = envelope.boundsDeg,
                  bounds.count == 4,
                  bounds.allSatisfy(\.isFinite) else {
                return nil
            }
            return bounds
        } catch {
            return nil
        }
    }

    private static func readUInt32LE(_ data: Data, at offset: Int) -> UInt32? {
        guard offset >= 0, offset + 4 <= data.count else { return nil }
        return UInt32(data[offset])
            | (UInt32(data[offset + 1]) << 8)
            | (UInt32(data[offset + 2]) << 16)
            | (UInt32(data[offset + 3]) << 24)
    }

    private static func readUInt64LE(_ data: Data, at offset: Int) -> UInt64? {
        guard offset >= 0, offset + 8 <= data.count else { return nil }
        var value: UInt64 = 0
        for i in 0..<8 {
            value |= UInt64(data[offset + i]) << (8 * i)
        }
        return value
    }
}

/// Deterministic, hysteresis-preserving selector of installed Sectional `.chartpack` sheets to
/// drape over 3D terrain when tilted.
public enum SectionalDrapeSelector {
    /// Selects up to `maxSheets` installed `.chartpack` paths covering or nearest `(focusLat, focusLon)`.
    /// Keeps `previouslySelected` unchanged whenever every previously mounted sheet still exists
    /// and every installed sheet whose bounds (plus `1.0°` margin) contain the camera center is
    /// already mounted, avoiding mid-flight 3D map teardowns.
    public static func selectPaths(
        focusLat: Double,
        focusLon: Double,
        entries: [(id: String, path: String)],
        catalogBoundsById: [String: [Double]],
        previouslySelected: [String] = [],
        maxSheets: Int = 6,
        boundsLookup: (String, String) -> [Double]? = defaultBoundsLookup
    ) -> [String] {
        guard !entries.isEmpty, maxSheets > 0 else { return [] }

        let resolved: [(entry: (id: String, path: String), bounds: [Double]?)] = entries.map { entry in
            (entry, validatedBounds(catalogBoundsById[entry.id] ?? boundsLookup(entry.id, entry.path)))
        }
        let availablePaths = Set(entries.map(\.path))

        if !previouslySelected.isEmpty,
           previouslySelected.count <= maxSheets,
           previouslySelected.allSatisfy({ availablePaths.contains($0) }) {
            let prevSet = Set(previouslySelected)
            let coveringNeeded = resolved.compactMap { item -> String? in
                guard let b = item.bounds else { return nil }
                return distanceSquaredDeg(lat: focusLat, lon: focusLon, bounds: b, marginDeg: 1.0) == 0.0
                    ? item.entry.path
                    : nil
            }
            if !coveringNeeded.isEmpty, coveringNeeded.allSatisfy({ prevSet.contains($0) }) {
                return previouslySelected
            }
        }

        var nearMatches: [(distSq: Double, path: String)] = []
        var boundedFallback: [(distSq: Double, path: String)] = []
        var unboundedFallback: [String] = []

        for (entry, maybeBounds) in resolved {
            guard let b = maybeBounds else {
                unboundedFallback.append(entry.path)
                continue
            }
            let (dx, dy) = distanceComponentsDeg(lat: focusLat, lon: focusLon, bounds: b)
            let distSq = dx * dx + dy * dy
            boundedFallback.append((distSq, entry.path))
            if dx <= 8.0, dy <= 6.0 {
                nearMatches.append((distSq, entry.path))
            }
        }

        let sortedCandidates: [String]
        if !nearMatches.isEmpty {
            sortedCandidates = nearMatches
                .sorted { $0.distSq == $1.distSq ? $0.path < $1.path : $0.distSq < $1.distSq }
                .map(\.path)
        } else if !boundedFallback.isEmpty {
            sortedCandidates = boundedFallback
                .sorted { $0.distSq == $1.distSq ? $0.path < $1.path : $0.distSq < $1.distSq }
                .map(\.path)
        } else {
            sortedCandidates = unboundedFallback.sorted()
        }
        return Array(sortedCandidates.prefix(maxSheets))
    }

    public static func defaultBoundsLookup(id _: String, path: String) -> [Double]? {
        ChartpackBoundsReader.boundsDeg(atPath: path)
    }

    private static func validatedBounds(_ bounds: [Double]?) -> [Double]? {
        guard let b = bounds, b.count == 4, b.allSatisfy(\.isFinite) else { return nil }
        return b
    }

    private static func distanceComponentsDeg(lat: Double, lon: Double, bounds b: [Double]) -> (dx: Double, dy: Double) {
        let (west, south, east, north) = (b[0], b[1], b[2], b[3])
        let dx: Double
        if west <= east {
            dx = max(west - lon, 0.0, lon - east)
        } else {
            // Antimeridian wrap (e.g. Aleutians): covered when lon >= west OR lon <= east.
            dx = (lon >= west || lon <= east) ? 0.0 : min(west - lon, lon - east)
        }
        let dy = max(south - lat, 0.0, lat - north)
        return (dx, dy)
    }

    private static func distanceSquaredDeg(lat: Double, lon: Double, bounds b: [Double], marginDeg: Double) -> Double {
        let expanded = [b[0] - marginDeg, b[1] - marginDeg, b[2] + marginDeg, b[3] + marginDeg]
        let (dx, dy) = distanceComponentsDeg(lat: lat, lon: lon, bounds: expanded)
        return dx * dx + dy * dy
    }
}

/// Writes deterministic `.chartset` JSON manifests uniting all installed Sectional `.chartpack`
/// sheets into one single `chartpack://` raster source for 3D terrain draping.
public enum ChartsetManifestWriter {
    /// Writes (or reuses) a `.chartset` manifest for `paths` inside `cacheDirectory` and returns
    /// its `"chartpack://file:///..."` source URL, or `nil` if `paths` is empty.
    public static func manifestUrl(
        forPaths paths: [String],
        cacheDirectory: URL? = nil
    ) -> String? {
        let uniqueSorted = Array(Set(paths.filter { !$0.isEmpty })).sorted()
        guard !uniqueSorted.isEmpty else { return nil }

        let fileUrls = uniqueSorted.map { URL(fileURLWithPath: $0).absoluteString }
        let payload: [String: Any] = ["packs": fileUrls]
        guard let jsonData = try? JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys]) else {
            return nil
        }

        let dir = cacheDirectory
            ?? FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?
                .appendingPathComponent("chartset-manifests", isDirectory: true)
            ?? URL(fileURLWithPath: NSTemporaryDirectory(), isDirectory: true)
                .appendingPathComponent("chartset-manifests", isDirectory: true)

        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let digest = fnv1a64Hex(jsonData)
        let manifestFile = dir.appendingPathComponent("sectional-\(digest).chartset", isDirectory: false)

        if let existing = try? Data(contentsOf: manifestFile), existing == jsonData {
            return "chartpack://\(manifestFile.absoluteString)"
        }
        do {
            try jsonData.write(to: manifestFile, options: [.atomic])
            return "chartpack://\(manifestFile.absoluteString)"
        } catch {
            return nil
        }
    }

    private static func fnv1a64Hex(_ data: Data) -> String {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in data {
            hash ^= UInt64(byte)
            hash = hash &* 0x0100_0000_01b3
        }
        return String(format: "%016llx", hash)
    }
}
