import Compression
import Darwin
import Foundation
import Network

/// Pure-Swift PMTiles v3 random-access archive reader backed by POSIX `pread`
/// for instant lock-free `z/x/y` tile lookups on local iPad/visionOS NVMe storage.
public final class PmtilesArchiveReader: @unchecked Sendable {
    private struct DirEntry: Sendable {
        let tileId: UInt64
        let offset: UInt64
        let length: UInt32
        let runLength: UInt32
    }

    public let filePath: String
    public let minZoom: Int
    public let maxZoom: Int

    private let fd: Int32
    private let rootDirOffset: UInt64
    private let rootDirLength: UInt64
    private let leafDirsOffset: UInt64
    private let tileDataOffset: UInt64
    private let internalCompression: UInt8
    private let tileCompression: UInt8
    private let rootEntries: [DirEntry]
    private let cacheLock = NSLock()
    private var leafCache: [UInt64: [DirEntry]] = [:]

    public init?(filePath: String) {
        let opened = open(filePath, O_RDONLY)
        guard opened >= 0 else { return nil }

        guard let header = Self.preadData(fd: opened, offset: 0, length: 127),
              header.count == 127,
              String(data: header.subdata(in: 0..<7), encoding: .ascii) == "PMTiles",
              header[7] == 3 else {
            close(opened)
            return nil
        }

        let rOff = Self.readUInt64LE(header, at: 8)
        let rLen = Self.readUInt64LE(header, at: 16)
        let lOff = Self.readUInt64LE(header, at: 40)
        let tOff = Self.readUInt64LE(header, at: 56)
        let intComp = header[97]
        let tComp = header[98]
        let minZ = Int(header[100])
        let maxZ = Int(header[101])

        guard rLen > 0, rLen <= 16_777_216,
              let rootRaw = Self.preadData(fd: opened, offset: rOff, length: Int(rLen)),
              let decodedRoot = Self.decodeDirectory(raw: rootRaw, compression: intComp) else {
            close(opened)
            return nil
        }

        self.fd = opened
        self.filePath = filePath
        self.minZoom = minZ
        self.maxZoom = maxZ
        self.rootDirOffset = rOff
        self.rootDirLength = rLen
        self.leafDirsOffset = lOff
        self.tileDataOffset = tOff
        self.internalCompression = intComp
        self.tileCompression = tComp
        self.rootEntries = decodedRoot
    }

    deinit {
        close(fd)
    }

    /// Distinguish original vertical references from placement-only MSL/AGL tags.
    static func preservesAirspaceDatums(atPath path: String) -> Bool {
        let fd = open(path, O_RDONLY)
        guard fd >= 0 else { return false }
        defer { close(fd) }
        guard let header = preadData(fd: fd, offset: 0, length: 127),
              header.prefix(8) == Data("PMTiles\u{3}".utf8) else { return false }
        let offset = readUInt64LE(header, at: 24)
        let length = readUInt64LE(header, at: 32)
        guard length > 0, length <= 1_048_576, offset <= UInt64(Int64.max) - length,
              let raw = preadData(fd: fd, offset: offset, length: Int(length)),
              let json = decompressIfNeeded(raw, compression: header[97]),
              let metadata = try? JSONSerialization.jsonObject(with: json) as? [String: Any],
              let layers = metadata["vector_layers"] as? [[String: Any]],
              let fields = layers.first(where: { $0["id"] as? String == "airspace" })?["fields"] as? [String: Any]
        else { return false }
        return ["source_lower_datum", "source_upper_datum", "sector_upper_datum",
                "sector_upper_ft", "lower_exclusive", "upper_exclusive", "sector_upper_descriptor",
                "lower_min_agl_ft", "upper_min_agl_ft", "notes"].allSatisfy { fields[$0] != nil }
    }

    /// Reads and returns the decompressed image payload for `(z, x, y)`, or `nil` if absent.
    public func tileData(z: Int, x: Int, y: Int) -> Data? {
        guard z >= minZoom, z <= maxZoom, z >= 0, z <= 22 else { return nil }
        let maxCoord = 1 << z
        guard x >= 0, x < maxCoord, y >= 0, y < maxCoord else { return nil }
        let tileId = Self.zxyToTileId(z: z, x: x, y: y)
        guard let (offset, length) = lookupTile(tileId: tileId, entries: rootEntries, depth: 0) else {
            return nil
        }
        guard length > 0,
              let raw = Self.preadData(fd: fd, offset: tileDataOffset + offset, length: Int(length)) else {
            return nil
        }
        return Self.decompressIfNeeded(raw, compression: tileCompression)
    }

    /// Whether every tile is a WebP picture that is all there.
    func holdsOnlyWholePictures() -> Bool {
        func areWhole(_ entries: [DirEntry], depth: Int) -> Bool {
            entries.allSatisfy { entry in
                guard entry.runLength == 0 else { return isWholePicture(entry) }
                guard depth < 8, let leaf = loadLeafDirectory(offset: entry.offset, length: entry.length) else { return false }
                return areWhole(leaf, depth: depth + 1)
            }
        }
        return areWhole(rootEntries, depth: 0)
    }

    private func isWholePicture(_ entry: DirEntry) -> Bool {
        let at = tileDataOffset + entry.offset
        guard entry.length > 12, let start = Self.preadData(fd: fd, offset: at, length: 12),
              Self.preadData(fd: fd, offset: at + UInt64(entry.length) - 1, length: 1) != nil,
              start.prefix(4) == Data("RIFF".utf8), start.suffix(4) == Data("WEBP".utf8) else { return false }
        // The picture says how long it is, without these first eight bytes.
        let size = start[4..<8].reversed().reduce(UInt64(0)) { $0 << 8 | UInt64($1) }
        return size + 8 <= UInt64(entry.length)
    }

    private func lookupTile(tileId: UInt64, entries: [DirEntry], depth: Int) -> (UInt64, UInt32)? {
        guard depth < 8, !entries.isEmpty else { return nil }
        var lo = 0
        var hi = entries.count - 1
        while lo <= hi {
            let mid = (lo + hi) / 2
            let entry = entries[mid]
            if tileId < entry.tileId {
                hi = mid - 1
            } else if entry.runLength == 0 {
                if mid + 1 < entries.count, tileId >= entries[mid + 1].tileId {
                    lo = mid + 1
                } else {
                    guard let leaf = loadLeafDirectory(offset: entry.offset, length: entry.length) else {
                        return nil
                    }
                    return lookupTile(tileId: tileId, entries: leaf, depth: depth + 1)
                }
            } else if tileId < entry.tileId + UInt64(entry.runLength) {
                return (entry.offset, entry.length)
            } else {
                lo = mid + 1
            }
        }
        return nil
    }

    private func loadLeafDirectory(offset: UInt64, length: UInt32) -> [DirEntry]? {
        cacheLock.lock()
        if let cached = leafCache[offset] {
            cacheLock.unlock()
            return cached
        }
        cacheLock.unlock()

        guard length > 0, length <= 16_777_216,
              let raw = Self.preadData(fd: fd, offset: leafDirsOffset + offset, length: Int(length)),
              let decoded = Self.decodeDirectory(raw: raw, compression: internalCompression) else {
            return nil
        }

        cacheLock.lock()
        if leafCache.count > 1024 {
            leafCache.removeAll(keepingCapacity: true)
        }
        leafCache[offset] = decoded
        cacheLock.unlock()
        return decoded
    }

    // MARK: - Hilbert Curve & PMTiles v3 Binary Primitives

    public static func zxyToTileId(z: Int, x: Int, y: Int) -> UInt64 {
        if z == 0 { return 0 }
        var acc: UInt64 = 0
        for tz in 0..<z {
            acc += UInt64(1) << (2 * tz)
        }
        let n = 1 << z
        var px = x
        var py = y
        var d: UInt64 = 0
        var s = n >> 1
        while s > 0 {
            let rx = (px & s) > 0 ? 1 : 0
            let ry = (py & s) > 0 ? 1 : 0
            d += UInt64(s) * UInt64(s) * UInt64((3 * rx) ^ ry)
            if ry == 0 {
                if rx == 1 {
                    px = s - 1 - px
                    py = s - 1 - py
                }
                let tmp = px
                px = py
                py = tmp
            }
            s >>= 1
        }
        return acc + d
    }

    private static func preadData(fd: Int32, offset: UInt64, length: Int) -> Data? {
        guard length > 0 else { return Data() }
        var buf = Data(count: length)
        var totalRead = 0
        let ok = buf.withUnsafeMutableBytes { rawPtr -> Bool in
            guard let base = rawPtr.baseAddress else { return false }
            while totalRead < length {
                let n = Darwin.pread(fd, base.advanced(by: totalRead), length - totalRead, off_t(offset) + off_t(totalRead))
                if n > 0 {
                    totalRead += n
                } else if n < 0 && errno == EINTR {
                    continue
                } else {
                    return false
                }
            }
            return true
        }
        return ok ? buf : nil
    }

    private static func readUInt64LE(_ data: Data, at offset: Int) -> UInt64 {
        var value: UInt64 = 0
        for i in 0..<8 {
            value |= UInt64(data[offset + i]) << (8 * i)
        }
        return value
    }

    private static func decodeDirectory(raw: Data, compression: UInt8) -> [DirEntry]? {
        guard let bytes = decompressIfNeeded(raw, compression: compression) else { return nil }
        return bytes.withUnsafeBytes { rawBuf -> [DirEntry]? in
            guard let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return nil }
            let count = rawBuf.count
            var idx = 0

            func readVarint() -> UInt64? {
                var val: UInt64 = 0
                var shift: UInt64 = 0
                while idx < count {
                    let b = ptr[idx]
                    idx += 1
                    val |= UInt64(b & 0x7f) << shift
                    if (b & 0x80) == 0 { return val }
                    shift += 7
                    if shift >= 64 { return nil }
                }
                return nil
            }

            guard let n64 = readVarint(), n64 <= 1_000_000 else { return nil }
            let n = Int(n64)
            if n == 0 { return [] }

            var tileIds = [UInt64]()
            tileIds.reserveCapacity(n)
            var lastId: UInt64 = 0
            for _ in 0..<n {
                guard let delta = readVarint() else { return nil }
                lastId &+= delta
                tileIds.append(lastId)
            }

            var runs = [UInt32]()
            runs.reserveCapacity(n)
            for _ in 0..<n {
                guard let v = readVarint() else { return nil }
                runs.append(UInt32(clamping: v))
            }

            var lengths = [UInt32]()
            lengths.reserveCapacity(n)
            for _ in 0..<n {
                guard let v = readVarint() else { return nil }
                lengths.append(UInt32(clamping: v))
            }

            var offsets = [UInt64]()
            offsets.reserveCapacity(n)
            for k in 0..<n {
                guard let v = readVarint() else { return nil }
                if k > 0 && v == 0 {
                    offsets.append(offsets[k - 1] + UInt64(lengths[k - 1]))
                } else {
                    offsets.append(v > 0 ? (v - 1) : 0)
                }
            }

            var entries = [DirEntry]()
            entries.reserveCapacity(n)
            for k in 0..<n {
                entries.append(
                    DirEntry(
                        tileId: tileIds[k],
                        offset: offsets[k],
                        length: lengths[k],
                        runLength: runs[k]
                    )
                )
            }
            return entries
        }
    }

    private static func decompressIfNeeded(_ data: Data, compression: UInt8) -> Data? {
        switch compression {
        case 0, 1:
            return data
        case 2:
            return gunzip(data)
        default:
            return nil
        }
    }

    /// RFC 1952 gzip decompressor using Apple `Compression` (`COMPRESSION_ZLIB` raw DEFLATE).
    static func gunzip(_ gzipData: Data) -> Data? {
        guard gzipData.count >= 18, gzipData[0] == 0x1f, gzipData[1] == 0x8b, gzipData[2] == 0x08 else {
            return nil
        }
        let flags = gzipData[3]
        var offset = 10
        if (flags & 0x04) != 0 {
            guard offset + 2 <= gzipData.count else { return nil }
            let xlen = Int(gzipData[offset]) | (Int(gzipData[offset + 1]) << 8)
            offset += 2 + xlen
        }
        if (flags & 0x08) != 0 {
            while offset < gzipData.count, gzipData[offset] != 0 { offset += 1 }
            offset += 1
        }
        if (flags & 0x10) != 0 {
            while offset < gzipData.count, gzipData[offset] != 0 { offset += 1 }
            offset += 1
        }
        if (flags & 0x02) != 0 {
            offset += 2
        }
        guard offset < gzipData.count - 8 else { return nil }
        let deflateCount = gzipData.count - 8 - offset

        return gzipData.withUnsafeBytes { rawBuf -> Data? in
            guard let basePtr = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return nil }
            let srcPtr = basePtr.advanced(by: offset)
            let scratchDummy = UnsafeMutablePointer<UInt8>.allocate(capacity: 1)
            defer { scratchDummy.deallocate() }
            var stream = compression_stream(
                dst_ptr: scratchDummy,
                dst_size: 0,
                src_ptr: srcPtr,
                src_size: deflateCount,
                state: nil
            )
            guard compression_stream_init(&stream, COMPRESSION_STREAM_DECODE, COMPRESSION_ZLIB) != COMPRESSION_STATUS_ERROR else {
                return nil
            }
            defer { compression_stream_destroy(&stream) }
            stream.src_ptr = srcPtr
            stream.src_size = deflateCount

            var output = Data()
            let chunkSize = 65_536
            let dstBuf = UnsafeMutablePointer<UInt8>.allocate(capacity: chunkSize)
            defer { dstBuf.deallocate() }

            while true {
                stream.dst_ptr = dstBuf
                stream.dst_size = chunkSize
                let status = compression_stream_process(&stream, Int32(COMPRESSION_STREAM_FINALIZE.rawValue))
                let produced = chunkSize - stream.dst_size
                if produced > 0 {
                    output.append(dstBuf, count: produced)
                }
                if status == COMPRESSION_STATUS_END {
                    return output
                }
                if status == COMPRESSION_STATUS_ERROR {
                    return nil
                }
                if produced == 0 && stream.src_size == 0 {
                    return output.isEmpty ? nil : output
                }
            }
        }
    }
}

/// Hybrid local-first FAA aeronautical chart tile proxy (`PMTiles` -> persistent disk cache ->
/// official FAA AeroNav ArcGIS `MapServer` on-demand fill).
///
/// Solves missing high-zoom (`z10..12`) coverage outside dense East Coast corridors (e.g. Western
/// mountains, Rockies, Sierra Nevada, Salt Lake, Cascades) while honoring AIRAC / 56-day cycle gating.
public final class AeroChartTileProxy: @unchecked Sendable {
    public static let shared = AeroChartTileProxy()

    private struct ActiveChartSource: Sendable {
        let authority: AeroDataAuthority
        let effectiveDate: String
        let effectiveFromUtc: Date
        let effectiveUntilUtc: Date
        let sha256Hex: String
        let isCompleteOfflineArchive: Bool
        let reader: PmtilesArchiveReader?
    }

    /// Returns `true` when the local PMTiles archive already covers the entire FAA product
    /// footprint for `[minZoom, maxZoom]`, so absent tiles can settle immediately with `404`.
    public static func isCompleteOfflineArchive(authority: AeroDataAuthority, sizeBytes: Int64) -> Bool {
        switch authority {
        case .faaVfrTerminal, .faaIfrHigh:
            return true
        case .faaVfrSectional:
            return sizeBytes >= 4_000_000_000
        case .faaIfrLow:
            return sizeBytes >= 400_000_000
        default:
            return false
        }
    }

    private final class TileMemoryCache: @unchecked Sendable {
        enum Lookup {
            case tile(Data, String)
            case blank
        }

        private struct Entry {
            let data: Data
            let contentType: String
            let isBlank: Bool
            var lastUsedSeq: UInt64
        }

        private let lock = NSLock()
        private let maxBytes: Int
        private let maxEntries: Int
        private var entries: [String: Entry] = [:]
        private var totalBytes: Int = 0
        private var seq: UInt64 = 0

        init(maxBytes: Int = 96 * 1024 * 1024, maxEntries: Int = 3072) {
            self.maxBytes = maxBytes
            self.maxEntries = maxEntries
        }

        func lookup(key: String) -> Lookup? {
            lock.lock()
            defer { lock.unlock() }
            guard var entry = entries[key] else { return nil }
            seq &+= 1
            entry.lastUsedSeq = seq
            entries[key] = entry
            return entry.isBlank ? .blank : .tile(entry.data, entry.contentType)
        }

        func get(key: String) -> (Data, String)? {
            guard case let .tile(data, contentType) = lookup(key: key) else { return nil }
            return (data, contentType)
        }

        func set(key: String, data: Data, contentType: String) {
            guard !data.isEmpty, data.count <= maxBytes / 4 else { return }
            lock.lock()
            defer { lock.unlock() }
            if let existing = entries.removeValue(forKey: key) {
                totalBytes -= existing.data.count
            }
            seq &+= 1
            entries[key] = Entry(data: data, contentType: contentType, isBlank: false, lastUsedSeq: seq)
            totalBytes += data.count
            evictIfNeededLocked()
        }

        func setBlank(key: String) {
            lock.lock()
            defer { lock.unlock() }
            if let existing = entries.removeValue(forKey: key) {
                totalBytes -= existing.data.count
            }
            seq &+= 1
            entries[key] = Entry(data: Data(), contentType: "", isBlank: true, lastUsedSeq: seq)
            evictIfNeededLocked()
        }

        private func evictIfNeededLocked() {
            while totalBytes > maxBytes || entries.count > maxEntries {
                guard let victim = entries.min(by: { $0.value.lastUsedSeq < $1.value.lastUsedSeq })?.key else {
                    break
                }
                if let removed = entries.removeValue(forKey: victim) {
                    totalBytes -= removed.data.count
                }
            }
        }

        func clear() {
            lock.lock()
            entries.removeAll()
            totalBytes = 0
            lock.unlock()
        }
    }

    private struct UpstreamWaiter: @unchecked Sendable {
        let connection: NWConnection
        let headOnly: Bool
        let keepAlive: Bool
        let remainingBuffer: Data
    }

    public let cacheRootDirectory: URL
    public let basemapCacheRootDirectory: URL
    public let fontCacheRootDirectory: URL
    private let legacyCachesDirectory: URL?
    private let enableUpstreamFetch: Bool
    private let listenerQueue = DispatchQueue(label: "com.sokolysystems.aerochartproxy.listener", qos: .userInitiated)
    private let handlerQueue = DispatchQueue(label: "com.sokolysystems.aerochartproxy.http", qos: .userInitiated, attributes: .concurrent)
    private let pathMonitorQueue = DispatchQueue(label: "com.sokolysystems.aerochartproxy.netpath", qos: .utility)
    private let pathMonitor = NWPathMonitor()
    private let stateLock = NSLock()
    private var listener: NWListener?
    private var boundPort: UInt16?
    private var activeSources: [AeroDataAuthority: ActiveChartSource] = [:]
    private var inFlightTileWaiters: [String: [UpstreamWaiter]] = [:]
    private var basemapReader: PmtilesArchiveReader?
    private var bundledFontsDirectory: URL?
    private var cachedOpenFreeMapTemplate: String?
    private var referenceUtcOverride: Date?
    private var sourceGeneration: UInt64 = 0
    private var networkReachable: Bool = true
    private var networkReachableOverride: Bool?
    private let memoryCache = TileMemoryCache()
    let urlSession: URLSession
    /// Installed offline terrain packs, served under `/terrain/`.
    public let terrainTiles = TerrainTiles()

    public init(cacheRootDirectory: URL? = nil, enableUpstreamFetch: Bool = true) {
        if let cacheRootDirectory {
            self.cacheRootDirectory = cacheRootDirectory
            self.basemapCacheRootDirectory = cacheRootDirectory.appendingPathComponent("BasemapTileCache", isDirectory: true)
            self.fontCacheRootDirectory = cacheRootDirectory.appendingPathComponent("FontCache", isDirectory: true)
            self.legacyCachesDirectory = nil
        } else {
            let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
                ?? FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
                ?? URL(fileURLWithPath: NSTemporaryDirectory())
            let storeRoot = appSupport.appendingPathComponent("AeroDataStore", isDirectory: true)
            self.cacheRootDirectory = storeRoot.appendingPathComponent("ChartTileCache", isDirectory: true)
            self.basemapCacheRootDirectory = storeRoot.appendingPathComponent("BasemapTileCache", isDirectory: true)
            self.fontCacheRootDirectory = storeRoot.appendingPathComponent("FontCache", isDirectory: true)
            let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
            self.legacyCachesDirectory = caches?.appendingPathComponent("AeroChartTiles", isDirectory: true)
        }
        try? FileManager.default.createDirectory(at: self.cacheRootDirectory, withIntermediateDirectories: true)
        try? FileManager.default.createDirectory(at: self.basemapCacheRootDirectory, withIntermediateDirectories: true)
        try? FileManager.default.createDirectory(at: self.fontCacheRootDirectory, withIntermediateDirectories: true)
        Self.markExcludedFromBackup(self.cacheRootDirectory)
        Self.markExcludedFromBackup(self.basemapCacheRootDirectory)
        Self.markExcludedFromBackup(self.fontCacheRootDirectory)
        if cacheRootDirectory == nil {
            if let basemapPath = Bundle.main.path(forResource: "world_basemap", ofType: "pmtiles") {
                self.basemapReader = PmtilesArchiveReader(filePath: basemapPath)
            }
            if let fontsUrl = Bundle.main.resourceURL?.appendingPathComponent("fonts", isDirectory: true),
               FileManager.default.fileExists(atPath: fontsUrl.path) {
                self.bundledFontsDirectory = fontsUrl
            }
        }
        self.enableUpstreamFetch = enableUpstreamFetch

        let config = URLSessionConfiguration.default
        config.httpMaximumConnectionsPerHost = 24
        config.timeoutIntervalForRequest = 8.0
        config.timeoutIntervalForResource = 30.0
        config.requestCachePolicy = .returnCacheDataElseLoad
        self.urlSession = URLSession(configuration: config)

        pathMonitor.pathUpdateHandler = { [weak self] path in
            guard let self else { return }
            self.stateLock.lock()
            self.networkReachable = (path.status == .satisfied)
            self.stateLock.unlock()
        }
        pathMonitor.start(queue: pathMonitorQueue)
    }

    deinit {
        pathMonitor.cancel()
        stateLock.lock()
        listener?.cancel()
        listener = nil
        let pending = inFlightTileWaiters
        inFlightTileWaiters.removeAll()
        stateLock.unlock()
        for waiters in pending.values {
            for w in waiters {
                w.connection.cancel()
            }
        }
        urlSession.invalidateAndCancel()
    }

    /// Marks a durable cache or pack directory/file as excluded from iCloud/iTunes backup.
    public static func markExcludedFromBackup(_ url: URL) {
        var mutable = url
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? mutable.setResourceValues(values)
    }

    /// Current network reachability observed by `NWPathMonitor` (or test override when set).
    public var isNetworkReachable: Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return networkReachableOverride ?? networkReachable
    }

    /// Overrides network reachability in automated unit tests to verify offline fast-fail behavior.
    public func setNetworkReachableOverrideForTesting(_ reachable: Bool?) {
        stateLock.lock()
        networkReachableOverride = reachable
        stateLock.unlock()
    }

    /// Monotonic generation bumped whenever active packs or precached tiles change.
    public var currentSourceGeneration: UInt64 {
        stateLock.lock()
        defer { stateLock.unlock() }
        return sourceGeneration
    }

    /// Starts the `127.0.0.1` loopback HTTP listener if not already running.
    @discardableResult
    public func startIfNeeded() -> UInt16? {
        stateLock.lock()
        if let port = boundPort {
            stateLock.unlock()
            return port
        }
        if listener != nil {
            stateLock.unlock()
            return waitForPort(timeoutSeconds: 2.0)
        }

        let params = NWParameters.tcp
        params.allowLocalEndpointReuse = true
        if let loopbackV4 = IPv4Address("127.0.0.1") {
            params.requiredLocalEndpoint = NWEndpoint.hostPort(host: .ipv4(loopbackV4), port: .any)
        }
        guard let nwListener = try? NWListener(using: params) else {
            stateLock.unlock()
            return nil
        }

        let readySem = DispatchSemaphore(value: 0)
        final class SignalBox: @unchecked Sendable {
            let lock = NSLock()
            var signaled = false
            let sem: DispatchSemaphore
            init(_ sem: DispatchSemaphore) { self.sem = sem }
            func fire() {
                lock.lock()
                let shouldSignal = !signaled
                signaled = true
                lock.unlock()
                if shouldSignal { sem.signal() }
            }
        }
        let signalBox = SignalBox(readySem)

        nwListener.stateUpdateHandler = { [weak self] newState in
            guard let self else {
                signalBox.fire()
                return
            }
            switch newState {
            case .ready:
                self.stateLock.lock()
                if self.listener === nwListener, let port = nwListener.port?.rawValue, port > 0 {
                    self.boundPort = port
                }
                self.stateLock.unlock()
                signalBox.fire()
            case .waiting:
                self.stateLock.lock()
                let isCurrent = (self.listener === nwListener)
                if isCurrent {
                    self.boundPort = nil
                    self.listener = nil
                }
                self.stateLock.unlock()
                if isCurrent {
                    nwListener.cancel()
                }
                signalBox.fire()
            case .failed, .cancelled:
                self.stateLock.lock()
                if self.listener === nwListener {
                    self.boundPort = nil
                    self.listener = nil
                }
                self.stateLock.unlock()
                signalBox.fire()
            default:
                break
            }
        }

        nwListener.newConnectionHandler = { [weak self] conn in
            self?.handleConnection(conn)
        }

        self.listener = nwListener
        stateLock.unlock()

        nwListener.start(queue: listenerQueue)
        _ = readySem.wait(timeout: .now() + .seconds(2))

        stateLock.lock()
        let port = boundPort
        stateLock.unlock()
        return port
    }

    /// Tears down and rebinds the loopback HTTP listener onto a fresh ephemeral port while keeping
    /// loaded PMTiles readers and disk caches warm, isolating new MapLibre runtimes from pooled connections.
    @discardableResult
    public func recycleListener() -> UInt16? {
        stateLock.lock()
        let oldListener = listener
        listener = nil
        boundPort = nil
        stateLock.unlock()
        oldListener?.cancel()
        return startIfNeeded()
    }

    private func waitForPort(timeoutSeconds: TimeInterval) -> UInt16? {
        let deadline = Date().addingTimeInterval(timeoutSeconds)
        while Date() < deadline {
            stateLock.lock()
            let p = boundPort
            stateLock.unlock()
            if let p { return p }
            Thread.sleep(forTimeInterval: 0.02)
        }
        return nil
    }

    /// Overrides or clears the UTC reference clock used for real-time `[effectiveFromUtc, effectiveUntilUtc)` gating.
    public func setReferenceUtcOverride(_ overrideUtc: Date?) {
        stateLock.lock()
        referenceUtcOverride = overrideUtc
        stateLock.unlock()
    }

    /// Synchronizes active local `.pmtiles` archives & cycle validity intervals from `AeroDataPackStore`.
    public func configureActivePacks(_ packs: ResolvedAeroPackSet, referenceUtcOverride: Date? = nil) {
        let chartEntries: [(AeroDataAuthority, InstalledAeroPack?)] = [
            (.faaVfrSectional, packs.vfrSectional),
            (.faaVfrTerminal, packs.vfrTerminal),
            (.faaIfrLow, packs.ifrLow),
            (.faaIfrHigh, packs.ifrHigh),
        ]

        var changed = false
        stateLock.lock()
        if let referenceUtcOverride {
            self.referenceUtcOverride = referenceUtcOverride
        }
        for (auth, pack) in chartEntries {
            guard let pack else {
                if activeSources.removeValue(forKey: auth) != nil {
                    changed = true
                }
                continue
            }
            let isComplete = Self.isCompleteOfflineArchive(authority: auth, sizeBytes: pack.sizeBytes)
            if let existing = activeSources[auth],
               existing.effectiveDate == pack.effectiveDate,
               existing.effectiveFromUtc == pack.effectiveFromUtc,
               existing.effectiveUntilUtc == pack.effectiveUntilUtc,
               existing.sha256Hex.caseInsensitiveCompare(pack.sha256Hex) == .orderedSame,
               existing.isCompleteOfflineArchive == isComplete,
               existing.reader?.filePath == pack.filePath {
                continue
            }
            let reader: PmtilesArchiveReader? = pack.filePath.hasSuffix(".pmtiles")
                ? PmtilesArchiveReader(filePath: pack.filePath)
                : nil
            if reader != nil || FileManager.default.fileExists(atPath: pack.filePath) {
                activeSources[auth] = ActiveChartSource(
                    authority: auth,
                    effectiveDate: pack.effectiveDate,
                    effectiveFromUtc: pack.effectiveFromUtc,
                    effectiveUntilUtc: pack.effectiveUntilUtc,
                    sha256Hex: pack.sha256Hex,
                    isCompleteOfflineArchive: isComplete,
                    reader: reader
                )
                changed = true
            } else if activeSources.removeValue(forKey: auth) != nil {
                changed = true
            }
        }
        if changed {
            sourceGeneration &+= 1
        }
        stateLock.unlock()

        if changed {
            memoryCache.clear()
        }
    }

    /// Returns the MapLibre XYZ template URL served on loopback, if the listener is ready.
    ///
    /// Pass `cacheBustGeneration: true` in MapLibre style builders so pack/cycle upgrades bypass
    /// internal MapLibre HTTP cache entries while preserving clean unit-test URL matching when `false`.
    public func tileTemplateUrl(
        for authority: AeroDataAuthority,
        effectiveDate: String,
        cacheBustGeneration: Bool = false
    ) -> String? {
        guard let port = startIfNeeded() else { return nil }
        let base = "http://127.0.0.1:\(port)/tiles/\(authority.rawValue)/\(effectiveDate)/{z}/{x}/{y}"
        guard cacheBustGeneration else { return base }
        let gen = currentSourceGeneration
        return "\(base)?v=\(gen)"
    }

    /// Configures an offline PMTiles v3 vector archive for the global dark basemap (`world_basemap.pmtiles`).
    public func configureBasemapArchive(filePath: String?) {
        let reader = filePath.flatMap { PmtilesArchiveReader(filePath: $0) }
        stateLock.withLock {
            basemapReader = reader
        }
    }

    /// Configures the bundled read-only Noto Sans glyph PBF directory (`fonts/{fontstack}/{range}.pbf`).
    public func configureBundledFontsDirectory(_ directoryUrl: URL?) {
        stateLock.withLock {
            bundledFontsDirectory = directoryUrl
        }
    }

    /// Returns the offline-first OpenMapTiles MVT template served on loopback (`http://127.0.0.1:<port>/basemap/{z}/{x}/{y}.pbf`).
    public func basemapTileTemplateUrl() -> String? {
        guard let port = startIfNeeded() else { return nil }
        return "http://127.0.0.1:\(port)/basemap/{z}/{x}/{y}.pbf"
    }

    /// Returns the offline-first glyphs PBF template served on loopback (`http://127.0.0.1:<port>/fonts/{fontstack}/{range}.pbf`).
    public func glyphsTemplateUrl() -> String? {
        guard let port = startIfNeeded() else { return nil }
        return "http://127.0.0.1:\(port)/fonts/{fontstack}/{range}.pbf"
    }

    /// Returns the highest OpenMapTiles zoom guaranteed available offline (bundled `world_basemap.pmtiles`
    /// plus any `z6..z14` tiles persisted into `basemapCacheRootDirectory`).
    public func maxAvailableOfflineBasemapZoom() -> Int {
        var best = stateLock.withLock { basemapReader?.maxZoom } ?? 5
        let fm = FileManager.default
        for z in 6...14 {
            let zDir = basemapCacheRootDirectory.appendingPathComponent("\(z)", isDirectory: true)
            guard let enumerator = fm.enumerator(
                at: zDir,
                includingPropertiesForKeys: [.isRegularFileKey],
                options: [.skipsHiddenFiles]
            ) else {
                continue
            }
            for case let fileUrl as URL in enumerator where fileUrl.pathExtension == "pbf" {
                best = max(best, z)
                break
            }
        }
        return best
    }

    /// Computes live tile count and byte footprint of the durable persistent disk cache
    /// (optionally filtered to a single chart `authority`).
    public func cacheStats(for authority: AeroDataAuthority? = nil) -> (tileCount: Int, totalBytes: Int64) {
        let fm = FileManager.default
        let scanRoot = authority.map { cacheRootDirectory.appendingPathComponent($0.rawValue, isDirectory: true) }
            ?? cacheRootDirectory
        guard let enumerator = fm.enumerator(
            at: scanRoot,
            includingPropertiesForKeys: [.isRegularFileKey, .fileSizeKey],
            options: [.skipsHiddenFiles]
        ) else {
            return (0, 0)
        }
        var count = 0
        var total: Int64 = 0
        for case let url as URL in enumerator {
            guard url.pathExtension == "tile" else { continue }
            if let vals = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
               vals.isRegularFile == true {
                count += 1
                total += Int64(vals.fileSize ?? 0)
            }
        }
        return (count, total)
    }

    /// Clears all persisted on-demand chart tiles, legacy cache tiles, negative `.miss` markers,
    /// and the in-memory LRU tile cache.
    public func clearTileCache() {
        memoryCache.clear()
        try? FileManager.default.removeItem(at: cacheRootDirectory)
        if let legacyCachesDirectory {
            try? FileManager.default.removeItem(at: legacyCachesDirectory)
        }
        try? FileManager.default.createDirectory(at: cacheRootDirectory, withIntermediateDirectories: true)
        Self.markExcludedFromBackup(cacheRootDirectory)
        stateLock.lock()
        sourceGeneration &+= 1
        stateLock.unlock()
    }

    /// Removes cached chart tiles belonging to expired or evicted effective dates.
    public func pruneExpiredCaches(activeDatesByAuthority: [AeroDataAuthority: Set<String>]) {
        var roots = [cacheRootDirectory]
        if let legacyCachesDirectory {
            roots.append(legacyCachesDirectory)
        }
        let fm = FileManager.default
        for root in roots {
            guard let authDirs = try? fm.contentsOfDirectory(
                at: root,
                includingPropertiesForKeys: nil,
                options: [.skipsHiddenFiles]
            ) else {
                continue
            }
            for authDir in authDirs {
                guard let auth = AeroDataAuthority(rawValue: authDir.lastPathComponent) else {
                    try? fm.removeItem(at: authDir)
                    continue
                }
                let allowed = activeDatesByAuthority[auth] ?? []
                guard let dateDirs = try? fm.contentsOfDirectory(
                    at: authDir,
                    includingPropertiesForKeys: nil,
                    options: [.skipsHiddenFiles]
                ) else {
                    continue
                }
                for dateDir in dateDirs where !allowed.contains(dateDir.lastPathComponent) {
                    try? fm.removeItem(at: dateDir)
                }
            }
        }
        memoryCache.clear()
    }

    /// Pre-caches missing `z/x/y` tiles inside the given geographic bounding box directly into the
    /// durable cycle-scoped disk cache so terrain/mountain areas render offline at native `z12` sharpness.
    public func precacheRegion(
        authority: AeroDataAuthority,
        effectiveDate: String,
        minLat: Double,
        maxLat: Double,
        minLon: Double,
        maxLon: Double,
        zooms: [Int],
        onProgress: (@Sendable (Int, Int) -> Void)? = nil
    ) async -> (downloaded: Int, skippedExisting: Int, failed: Int) {
        let loLat = max(-85.0, min(minLat, maxLat))
        let hiLat = min(85.0, max(minLat, maxLat))
        let loLon = max(-180.0, min(minLon, maxLon))
        let hiLon = min(180.0, max(minLon, maxLon))

        var targets: [(Int, Int, Int)] = []
        for z in zooms where z >= 0 && z <= 14 {
            let (x0, y0) = Self.latLonToTileXY(z: z, latDeg: hiLat, lonDeg: loLon)
            let (x1, y1) = Self.latLonToTileXY(z: z, latDeg: loLat, lonDeg: hiLon)
            let minX = min(x0, x1)
            let maxX = max(x0, x1)
            let minY = min(y0, y1)
            let maxY = max(y0, y1)
            for x in minX...maxX {
                for y in minY...maxY {
                    targets.append((z, x, y))
                }
            }
        }

        let total = targets.count
        guard total > 0 else { return (0, 0, 0) }
        let reader = activeReader(for: authority, effectiveDate: effectiveDate)

        var skipped = 0
        var toFetch: [(Int, Int, Int)] = []
        for (z, x, y) in targets {
            let diskTile = tileFileUrl(authority: authority, effectiveDate: effectiveDate, z: z, x: x, y: y, ext: "tile")
            if FileManager.default.fileExists(atPath: diskTile.path) {
                skipped += 1
                continue
            }
            if let legacyTile = legacyTileFileUrl(authority: authority, effectiveDate: effectiveDate, z: z, x: x, y: y, ext: "tile"),
               let legacyBytes = try? Data(contentsOf: legacyTile),
               Self.detectImageContentType(legacyBytes) != nil {
                Self.writeAtomic(data: legacyBytes, to: diskTile)
                skipped += 1
                continue
            }
            if let reader, reader.tileData(z: z, x: x, y: y) != nil {
                skipped += 1
                continue
            }
            toFetch.append((z, x, y))
        }

        onProgress?(skipped, total)
        guard !toFetch.isEmpty, enableUpstreamFetch, isNetworkReachable else {
            return (0, skipped, (enableUpstreamFetch && isNetworkReachable) ? 0 : toFetch.count)
        }

        let session = urlSession
        let maxConcurrent = 8
        var downloaded = 0
        var failed = 0
        var completed = skipped

        var cursor = 0
        while cursor < toFetch.count {
            let end = min(cursor + maxConcurrent, toFetch.count)
            let batch = Array(toFetch[cursor..<end])
            cursor = end

            await withTaskGroup(of: Bool.self) { group in
                for (z, x, y) in batch {
                    let destTile = tileFileUrl(authority: authority, effectiveDate: effectiveDate, z: z, x: x, y: y, ext: "tile")
                    let destMiss = tileFileUrl(authority: authority, effectiveDate: effectiveDate, z: z, x: x, y: y, ext: "miss")
                    group.addTask {
                        guard let url = Self.upstreamUrl(for: authority, z: z, x: x, y: y) else {
                            return false
                        }
                        var req = URLRequest(url: url)
                        req.setValue("SokolyEFB/0.4 (AeroChartTileProxy)", forHTTPHeaderField: "User-Agent")
                        do {
                            let (data, resp) = try await session.data(for: req)
                            guard let http = resp as? HTTPURLResponse else { return false }
                            if http.statusCode == 200, let contentType = Self.detectImageContentType(data) {
                                switch Self.sanitizeChartTile(data, contentType: contentType, authority: authority) {
                                case let .tile(cleanData, _):
                                    Self.writeAtomic(data: cleanData, to: destTile, removingSiblingMiss: destMiss)
                                    return true
                                case .blank:
                                    Self.writeAtomic(data: Data(), to: destMiss)
                                    return false
                                }
                            }
                            if http.statusCode == 404 {
                                Self.writeAtomic(data: Data(), to: destMiss)
                            }
                            return false
                        } catch {
                            return false
                        }
                    }
                }
                for await ok in group {
                    completed += 1
                    if ok {
                        downloaded += 1
                    } else {
                        failed += 1
                    }
                }
            }
            onProgress?(completed, total)
        }
        if downloaded > 0 {
            bumpSourceGeneration()
        }
        return (downloaded, skipped, failed)
    }

    /// Pre-caches OpenMapTiles vector basemap tiles (including OSM airport & taxiway layouts at z11..z14)
    /// into durable `Application Support/AeroDataStore/BasemapTileCache` for permanent offline availability.
    public func precacheBasemapRegion(
        minLat: Double,
        maxLat: Double,
        minLon: Double,
        maxLon: Double,
        zooms: [Int],
        onProgress: (@Sendable (Int, Int) -> Void)? = nil
    ) async -> (downloaded: Int, skippedExisting: Int, failed: Int) {
        let loLat = max(-85.0, min(minLat, maxLat))
        let hiLat = min(85.0, max(minLat, maxLat))
        let loLon = max(-180.0, min(minLon, maxLon))
        let hiLon = min(180.0, max(minLon, maxLon))

        var targets: [(Int, Int, Int)] = []
        for z in zooms where z >= 0 && z <= 14 {
            let (x0, y0) = Self.latLonToTileXY(z: z, latDeg: hiLat, lonDeg: loLon)
            let (x1, y1) = Self.latLonToTileXY(z: z, latDeg: loLat, lonDeg: hiLon)
            for x in min(x0, x1)...max(x0, x1) {
                for y in min(y0, y1)...max(y0, y1) {
                    targets.append((z, x, y))
                }
            }
        }
        guard !targets.isEmpty else { return (0, 0, 0) }

        let reader = stateLock.withLock { basemapReader }
        var skipped = 0
        var toFetch: [(Int, Int, Int)] = []
        for (z, x, y) in targets {
            let diskUrl = basemapTileFileUrl(z: z, x: x, y: y, ext: "pbf")
            if FileManager.default.fileExists(atPath: diskUrl.path) || (reader?.tileData(z: z, x: x, y: y) != nil) {
                skipped += 1
            } else {
                toFetch.append((z, x, y))
            }
        }
        onProgress?(skipped, targets.count)
        guard !toFetch.isEmpty,
              enableUpstreamFetch,
              isNetworkReachable,
              let template = await resolveOpenFreeMapTemplateAsync() else {
            return (0, skipped, (enableUpstreamFetch && isNetworkReachable) ? toFetch.count : 0)
        }

        var downloaded = 0
        var failed = 0
        var completed = skipped
        var cursor = 0
        while cursor < toFetch.count {
            let end = min(cursor + 8, toFetch.count)
            let batch = Array(toFetch[cursor..<end])
            cursor = end
            await withTaskGroup(of: Bool.self) { group in
                for (z, x, y) in batch {
                    let destUrl = basemapTileFileUrl(z: z, x: x, y: y, ext: "pbf")
                    let tileUrlStr = template
                        .replacingOccurrences(of: "{z}", with: "\(z)")
                        .replacingOccurrences(of: "{x}", with: "\(x)")
                        .replacingOccurrences(of: "{y}", with: "\(y)")
                    group.addTask {
                        guard let url = URL(string: tileUrlStr) else { return false }
                        var req = URLRequest(url: url)
                        req.setValue("Mozilla/5.0 (SokolyEFB/0.4)", forHTTPHeaderField: "User-Agent")
                        do {
                            let (data, resp) = try await self.urlSession.data(for: req)
                            guard let http = resp as? HTTPURLResponse,
                                  http.statusCode == 200,
                                  let mvt = Self.normalizeMvtPayload(data) else {
                                return false
                            }
                            Self.writeAtomic(data: mvt, to: destUrl)
                            return true
                        } catch {
                            return false
                        }
                    }
                }
                for await ok in group {
                    completed += 1
                    if ok { downloaded += 1 } else { failed += 1 }
                }
            }
            onProgress?(completed, targets.count)
        }
        return (downloaded, skipped, failed)
    }

    private func bumpSourceGeneration() {
        stateLock.withLock {
            sourceGeneration &+= 1
        }
    }

    private func activeReader(for authority: AeroDataAuthority, effectiveDate: String) -> PmtilesArchiveReader? {
        stateLock.lock()
        defer { stateLock.unlock() }
        guard let src = activeSources[authority], src.effectiveDate == effectiveDate else {
            return nil
        }
        return src.reader
    }

    // MARK: - Loopback HTTP/1.1 Server

    private func handleConnection(_ connection: NWConnection) {
        connection.stateUpdateHandler = { state in
            if case .failed = state {
                connection.cancel()
            }
        }
        connection.start(queue: handlerQueue)
        processBufferedOrReceive(on: connection, accumulated: Data())
    }

    private func processBufferedOrReceive(on connection: NWConnection, accumulated: Data) {
        if let headerEnd = accumulated.range(of: Data("\r\n\r\n".utf8)) {
            let headerData = accumulated.subdata(in: 0..<headerEnd.lowerBound)
            let remaining = accumulated.subdata(in: headerEnd.upperBound..<accumulated.count)
            dispatchHttpRequest(headerData: headerData, remainingBuffer: remaining, on: connection)
            return
        }
        connection.receive(minimumIncompleteLength: 1, maximumLength: 16_384) { [weak self] data, _, isComplete, error in
            guard let self else {
                connection.cancel()
                return
            }
            var buffer = accumulated
            if let data {
                buffer.append(data)
            }
            if let headerEnd = buffer.range(of: Data("\r\n\r\n".utf8)) {
                let headerData = buffer.subdata(in: 0..<headerEnd.lowerBound)
                let remaining = buffer.subdata(in: headerEnd.upperBound..<buffer.count)
                self.dispatchHttpRequest(headerData: headerData, remainingBuffer: remaining, on: connection)
                return
            }
            if isComplete || error != nil || buffer.count > 32_768 {
                if buffer.isEmpty {
                    connection.cancel()
                    return
                }
                self.sendHttpResponse(
                    on: connection,
                    status: "400 Bad Request",
                    contentType: "text/plain",
                    cacheControl: "no-store",
                    extraHeaders: [:],
                    body: Data(),
                    headOnly: false,
                    keepAlive: false,
                    remainingBuffer: Data()
                )
                return
            }
            self.processBufferedOrReceive(on: connection, accumulated: buffer)
        }
    }

    private static func shouldKeepConnectionAlive(headerLines: [String], httpVersion: String) -> Bool {
        var connectionValue: String?
        for line in headerLines.dropFirst() {
            if let colon = line.firstIndex(of: ":") {
                let name = line[..<colon].trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
                if name == "connection" {
                    connectionValue = line[line.index(after: colon)...]
                        .trimmingCharacters(in: .whitespacesAndNewlines)
                        .lowercased()
                    break
                }
            }
        }
        if let connectionValue {
            if connectionValue.contains("close") { return false }
            if connectionValue.contains("keep-alive") { return true }
        }
        return httpVersion.uppercased().hasPrefix("HTTP/1.1")
    }

    private func dispatchHttpRequest(
        headerData: Data,
        remainingBuffer: Data,
        on connection: NWConnection
    ) {
        guard let text = String(data: headerData, encoding: .utf8) else {
            sendHttpResponse(
                on: connection,
                status: "400 Bad Request",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: [:],
                body: Data(),
                headOnly: false,
                keepAlive: false,
                remainingBuffer: Data()
            )
            return
        }
        let headerLines = text.components(separatedBy: "\r\n")
        guard let firstLine = headerLines.first else {
            sendHttpResponse(
                on: connection,
                status: "400 Bad Request",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: [:],
                body: Data(),
                headOnly: false,
                keepAlive: false,
                remainingBuffer: Data()
            )
            return
        }

        let parts = firstLine.split(separator: " ")
        guard parts.count >= 2 else {
            sendHttpResponse(
                on: connection,
                status: "400 Bad Request",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: [:],
                body: Data(),
                headOnly: false,
                keepAlive: false,
                remainingBuffer: Data()
            )
            return
        }
        let method = String(parts[0]).uppercased()
        let httpVersion = parts.count >= 3 ? String(parts[2]) : "HTTP/1.1"
        let keepAlive = Self.shouldKeepConnectionAlive(headerLines: headerLines, httpVersion: httpVersion)
        let headOnly = (method == "HEAD")
        guard method == "GET" || headOnly else {
            sendHttpResponse(
                on: connection,
                status: "405 Method Not Allowed",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: [:],
                body: Data(),
                headOnly: false,
                keepAlive: false,
                remainingBuffer: Data()
            )
            return
        }

        let rawPath = String(parts[1]).split(separator: "?").first.map(String.init) ?? ""
        let segs = rawPath.split(separator: "/").map(String.init)
        if segs.count == 3, segs[0] == "fonts" {
            handleFontRequest(
                rawFontStack: segs[1],
                rangeFile: segs[2],
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer,
                on: connection
            )
            return
        }
        if segs.count == 4, segs[0] == "terrain" {
            handleTerrainTileRequest(
                segments: Array(segs[1...]),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer,
                on: connection
            )
            return
        }
        if segs.count == 4, segs[0] == "basemap" {
            handleBasemapTileRequest(
                zStr: segs[1],
                xStr: segs[2],
                ySeg: segs[3],
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer,
                on: connection
            )
            return
        }
        // Expected chart path: /tiles/{authority}/{effectiveDate}/{z}/{x}/{y}
        guard segs.count == 6,
              segs[0] == "tiles",
              let authority = AeroDataAuthority(rawValue: segs[1]),
              let z = Int(segs[3]),
              let x = Int(segs[4]),
              let y = Int(segs[5]) else {
            sendHttpResponse(
                on: connection,
                status: "404 Not Found",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: [:],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }
        let effectiveDate = segs[2]

        stateLock.lock()
        let source = activeSources[authority]
        let nowUtc = referenceUtcOverride ?? Date()
        stateLock.unlock()

        guard let source,
              source.effectiveDate == effectiveDate,
              source.effectiveFromUtc <= nowUtc,
              nowUtc < source.effectiveUntilUtc else {
            sendHttpResponse(
                on: connection,
                status: "410 Gone",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Expired": "1"],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let memKey = "\(authority.rawValue)/\(effectiveDate)/\(z)/\(x)/\(y)"

        // Tier 0: Bounded in-memory LRU tile cache (sub-millisecond).
        if let cached = memoryCache.lookup(key: memKey) {
            switch cached {
            case let .tile(memTile, memType):
                sendHttpResponse(
                    on: connection,
                    status: "200 OK",
                    contentType: memType,
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "mem-cache"],
                    body: memTile,
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            case .blank:
                sendHttpResponse(
                    on: connection,
                    status: "404 Not Found",
                    contentType: "text/plain",
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "mem-blank"],
                    body: Data(),
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            }
            return
        }

        // Tier 1: Bundled or synced local PMTiles archive (microsecond lookup).
        if let localTile = source.reader?.tileData(z: z, x: x, y: y),
           let contentType = Self.detectImageContentType(localTile) {
            switch Self.sanitizeChartTile(localTile, contentType: contentType, authority: authority) {
            case let .tile(cleanTile, cleanType):
                memoryCache.set(key: memKey, data: cleanTile, contentType: cleanType)
                sendHttpResponse(
                    on: connection,
                    status: "200 OK",
                    contentType: cleanType,
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "pmtiles"],
                    body: cleanTile,
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            case .blank:
                memoryCache.setBlank(key: memKey)
                sendHttpResponse(
                    on: connection,
                    status: "404 Not Found",
                    contentType: "text/plain",
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "pmtiles-blank"],
                    body: Data(),
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            }
            return
        }

        // Fast-404 for complete offline archives (e.g. VFR Terminal outside TAC bounds, IFR High,
        // or full-US VFR Sectional / IFR Low) inside their covered `[minZoom, maxZoom]` range.
        if source.isCompleteOfflineArchive,
           let reader = source.reader,
           z >= reader.minZoom,
           z <= reader.maxZoom {
            sendHttpResponse(
                on: connection,
                status: "404 Not Found",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "pmtiles-miss"],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        // Tier 2: Durable cycle-scoped disk cache (+ lazy promotion from legacy Caches).
        let diskTileUrl = tileFileUrl(authority: authority, effectiveDate: effectiveDate, z: z, x: x, y: y, ext: "tile")
        let missUrl = tileFileUrl(authority: authority, effectiveDate: effectiveDate, z: z, x: x, y: y, ext: "miss")
        if let cachedBytes = try? Data(contentsOf: diskTileUrl),
           let contentType = Self.detectImageContentType(cachedBytes) {
            switch Self.sanitizeChartTile(cachedBytes, contentType: contentType, authority: authority) {
            case let .tile(cleanTile, cleanType):
                if cleanType != contentType {
                    Self.writeAtomic(data: cleanTile, to: diskTileUrl, removingSiblingMiss: missUrl)
                }
                memoryCache.set(key: memKey, data: cleanTile, contentType: cleanType)
                sendHttpResponse(
                    on: connection,
                    status: "200 OK",
                    contentType: cleanType,
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "disk-cache"],
                    body: cleanTile,
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            case .blank:
                try? FileManager.default.removeItem(at: diskTileUrl)
                Self.writeAtomic(data: Data(), to: missUrl)
                memoryCache.setBlank(key: memKey)
                sendHttpResponse(
                    on: connection,
                    status: "404 Not Found",
                    contentType: "text/plain",
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "disk-blank"],
                    body: Data(),
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            }
            return
        }
        if let legacyTileUrl = legacyTileFileUrl(authority: authority, effectiveDate: effectiveDate, z: z, x: x, y: y, ext: "tile"),
           let legacyBytes = try? Data(contentsOf: legacyTileUrl),
           let contentType = Self.detectImageContentType(legacyBytes) {
            switch Self.sanitizeChartTile(legacyBytes, contentType: contentType, authority: authority) {
            case let .tile(cleanTile, cleanType):
                Self.writeAtomic(data: cleanTile, to: diskTileUrl, removingSiblingMiss: missUrl)
                memoryCache.set(key: memKey, data: cleanTile, contentType: cleanType)
                sendHttpResponse(
                    on: connection,
                    status: "200 OK",
                    contentType: cleanType,
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "disk-cache"],
                    body: cleanTile,
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            case .blank:
                Self.writeAtomic(data: Data(), to: missUrl)
                memoryCache.setBlank(key: memKey)
                sendHttpResponse(
                    on: connection,
                    status: "404 Not Found",
                    contentType: "text/plain",
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "disk-blank"],
                    body: Data(),
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            }
            return
        }

        if FileManager.default.fileExists(atPath: missUrl.path) {
            sendHttpResponse(
                on: connection,
                status: "404 Not Found",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "disk-miss"],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        // Tier 3: On-demand FAA AeroNav MapServer fetch (fast-fails immediately when offline).
        guard enableUpstreamFetch,
              isNetworkReachable,
              let upstream = Self.upstreamUrl(for: authority, z: z, x: x, y: y) else {
            let reason = (!enableUpstreamFetch || !isNetworkReachable) ? "offline" : "no-upstream"
            sendHttpResponse(
                on: connection,
                status: "503 Service Unavailable",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: ["Retry-After": "5", "X-Sokoly-Tile-Tier": reason],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let waiter = UpstreamWaiter(
            connection: connection,
            headOnly: headOnly,
            keepAlive: keepAlive,
            remainingBuffer: remainingBuffer
        )
        let shouldStartFetch: Bool = stateLock.withLock {
            if var existing = inFlightTileWaiters[memKey] {
                existing.append(waiter)
                inFlightTileWaiters[memKey] = existing
                return false
            }
            inFlightTileWaiters[memKey] = [waiter]
            return true
        }
        guard shouldStartFetch else { return }

        var req = URLRequest(url: upstream)
        req.setValue("SokolyEFB/0.4 (AeroChartTileProxy)", forHTTPHeaderField: "User-Agent")
        let task = urlSession.dataTask(with: req) { [weak self] data, resp, error in
            guard let self else {
                connection.cancel()
                return
            }
            let waiters = self.stateLock.withLock {
                self.inFlightTileWaiters.removeValue(forKey: memKey) ?? []
            }
            let deliverAll: (String, String, [String: String], Data) -> Void = { status, contentType, headers, body in
                for w in waiters {
                    self.sendHttpResponse(
                        on: w.connection,
                        status: status,
                        contentType: contentType,
                        cacheControl: "no-store",
                        extraHeaders: headers,
                        body: body,
                        headOnly: w.headOnly,
                        keepAlive: w.keepAlive,
                        remainingBuffer: w.remainingBuffer
                    )
                }
            }
            guard error == nil, let http = resp as? HTTPURLResponse else {
                deliverAll("503 Service Unavailable", "text/plain", ["Retry-After": "5"], Data())
                return
            }
            if http.statusCode == 200,
               let bytes = data,
               let contentType = Self.detectImageContentType(bytes) {
                switch Self.sanitizeChartTile(bytes, contentType: contentType, authority: authority) {
                case let .tile(cleanBytes, cleanType):
                    Self.writeAtomic(data: cleanBytes, to: diskTileUrl, removingSiblingMiss: missUrl)
                    self.memoryCache.set(key: memKey, data: cleanBytes, contentType: cleanType)
                    deliverAll("200 OK", cleanType, ["X-Sokoly-Tile-Tier": "upstream-faa"], cleanBytes)
                case .blank:
                    Self.writeAtomic(data: Data(), to: missUrl)
                    self.memoryCache.setBlank(key: memKey)
                    deliverAll("404 Not Found", "text/plain", ["X-Sokoly-Tile-Tier": "upstream-blank"], Data())
                }
            } else if http.statusCode == 404 {
                Self.writeAtomic(data: Data(), to: missUrl)
                deliverAll("404 Not Found", "text/plain", [:], Data())
            } else {
                deliverAll("503 Service Unavailable", "text/plain", ["Retry-After": "5"], Data())
            }
        }
        task.resume()
    }

    // MARK: - Offline Fonts & OpenMapTiles Basemap Handlers

    private func handleFontRequest(
        rawFontStack: String,
        rangeFile: String,
        headOnly: Bool,
        keepAlive: Bool,
        remainingBuffer: Data,
        on connection: NWConnection
    ) {
        let decodedStack = rawFontStack.removingPercentEncoding ?? rawFontStack
        guard !decodedStack.isEmpty,
              !decodedStack.contains(".."),
              !decodedStack.contains("/"),
              rangeFile.hasSuffix(".pbf"),
              !rangeFile.contains(".."),
              !rangeFile.contains("/") else {
            sendHttpResponse(
                on: connection,
                status: "400 Bad Request",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: [:],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let primaryStack = decodedStack.split(separator: ",").first.map {
            String($0).trimmingCharacters(in: .whitespacesAndNewlines)
        } ?? decodedStack
        let memKey = "font/\(primaryStack)/\(rangeFile)"

        if let (memData, memType) = memoryCache.get(key: memKey) {
            sendHttpResponse(
                on: connection,
                status: "200 OK",
                contentType: memType,
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "mem-font"],
                body: memData,
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let bundleUrl = stateLock.withLock { bundledFontsDirectory }?
            .appendingPathComponent(primaryStack, isDirectory: true)
            .appendingPathComponent(rangeFile)
        if let bundleUrl,
           let bundleBytes = try? Data(contentsOf: bundleUrl),
           !bundleBytes.isEmpty {
            memoryCache.set(key: memKey, data: bundleBytes, contentType: "application/x-protobuf")
            sendHttpResponse(
                on: connection,
                status: "200 OK",
                contentType: "application/x-protobuf",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "bundle-font"],
                body: bundleBytes,
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let cachedUrl = fontFileUrl(fontStack: primaryStack, rangeFile: rangeFile)
        if let cachedBytes = try? Data(contentsOf: cachedUrl), !cachedBytes.isEmpty {
            memoryCache.set(key: memKey, data: cachedBytes, contentType: "application/x-protobuf")
            sendHttpResponse(
                on: connection,
                status: "200 OK",
                contentType: "application/x-protobuf",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "disk-font"],
                body: cachedBytes,
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let encodedStack = primaryStack.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? primaryStack
        guard enableUpstreamFetch,
              isNetworkReachable,
              let upstream = URL(string: "https://tiles.openfreemap.org/fonts/\(encodedStack)/\(rangeFile)") else {
            sendHttpResponse(
                on: connection,
                status: "404 Not Found",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "offline"],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        var req = URLRequest(url: upstream)
        req.setValue("Mozilla/5.0 (SokolyEFB/0.4)", forHTTPHeaderField: "User-Agent")
        urlSession.dataTask(with: req) { [weak self] data, resp, error in
            guard let self else {
                connection.cancel()
                return
            }
            if error == nil,
               let http = resp as? HTTPURLResponse,
               http.statusCode == 200,
               let bytes = data,
               !bytes.isEmpty {
                Self.writeAtomic(data: bytes, to: cachedUrl)
                self.memoryCache.set(key: memKey, data: bytes, contentType: "application/x-protobuf")
                self.sendHttpResponse(
                    on: connection,
                    status: "200 OK",
                    contentType: "application/x-protobuf",
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "upstream-font"],
                    body: bytes,
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            } else {
                self.sendHttpResponse(
                    on: connection,
                    status: "404 Not Found",
                    contentType: "text/plain",
                    cacheControl: "no-store",
                    extraHeaders: [:],
                    body: Data(),
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
            }
        }.resume()
    }

    private func handleBasemapTileRequest(
        zStr: String,
        xStr: String,
        ySeg: String,
        headOnly: Bool,
        keepAlive: Bool,
        remainingBuffer: Data,
        on connection: NWConnection
    ) {
        let yClean = ySeg.hasSuffix(".pbf") ? String(ySeg.dropLast(4)) : ySeg
        guard let z = Int(zStr), let x = Int(xStr), let y = Int(yClean),
              z >= 0, z <= 16, x >= 0, y >= 0, x < (1 << z), y < (1 << z) else {
            sendHttpResponse(
                on: connection,
                status: "404 Not Found",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: [:],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let memKey = "basemap/\(z)/\(x)/\(y)"
        if let (memData, memType) = memoryCache.get(key: memKey) {
            sendHttpResponse(
                on: connection,
                status: "200 OK",
                contentType: memType,
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "mem-basemap"],
                body: memData,
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let diskUrl = basemapTileFileUrl(z: z, x: x, y: y, ext: "pbf")
        if let diskBytes = try? Data(contentsOf: diskUrl),
           let normalized = Self.normalizeMvtPayload(diskBytes) {
            memoryCache.set(key: memKey, data: normalized, contentType: "application/x-protobuf")
            sendHttpResponse(
                on: connection,
                status: "200 OK",
                contentType: "application/x-protobuf",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "disk-basemap"],
                body: normalized,
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let reader = stateLock.withLock { basemapReader }
        if let bundledBytes = reader?.tileData(z: z, x: x, y: y) {
            memoryCache.set(key: memKey, data: bundledBytes, contentType: "application/x-protobuf")
            sendHttpResponse(
                on: connection,
                status: "200 OK",
                contentType: "application/x-protobuf",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "bundle-basemap"],
                body: bundledBytes,
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        let missUrl = basemapTileFileUrl(z: z, x: x, y: y, ext: "miss")
        if FileManager.default.fileExists(atPath: missUrl.path) {
            sendHttpResponse(
                on: connection,
                status: "404 Not Found",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "disk-miss"],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        // Offline fast-fail for zooms beyond bundled world_basemap.pmtiles (z > 5):
        // returning 404 immediately allows MapLibre to overzoom cleanly from z5 or cached z6..14.
        guard enableUpstreamFetch, isNetworkReachable else {
            sendHttpResponse(
                on: connection,
                status: "404 Not Found",
                contentType: "text/plain",
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": "offline"],
                body: Data(),
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
            return
        }

        resolveOpenFreeMapTemplateWithCompletion { [weak self] template in
            guard let self else {
                connection.cancel()
                return
            }
            guard let template,
                  let upstreamUrl = URL(
                      string: template
                          .replacingOccurrences(of: "{z}", with: "\(z)")
                          .replacingOccurrences(of: "{x}", with: "\(x)")
                          .replacingOccurrences(of: "{y}", with: "\(y)")
                  ) else {
                self.sendHttpResponse(
                    on: connection,
                    status: "404 Not Found",
                    contentType: "text/plain",
                    cacheControl: "no-store",
                    extraHeaders: ["X-Sokoly-Tile-Tier": "no-template"],
                    body: Data(),
                    headOnly: headOnly,
                    keepAlive: keepAlive,
                    remainingBuffer: remainingBuffer
                )
                return
            }
            var req = URLRequest(url: upstreamUrl)
            req.setValue("Mozilla/5.0 (SokolyEFB/0.4)", forHTTPHeaderField: "User-Agent")
            self.urlSession.dataTask(with: req) { [weak self] data, resp, error in
                guard let self else {
                    connection.cancel()
                    return
                }
                if error == nil,
                   let http = resp as? HTTPURLResponse,
                   http.statusCode == 200,
                   let bytes = data,
                   let mvt = Self.normalizeMvtPayload(bytes) {
                    Self.writeAtomic(data: mvt, to: diskUrl, removingSiblingMiss: missUrl)
                    self.memoryCache.set(key: memKey, data: mvt, contentType: "application/x-protobuf")
                    self.sendHttpResponse(
                        on: connection,
                        status: "200 OK",
                        contentType: "application/x-protobuf",
                        cacheControl: "no-store",
                        extraHeaders: ["X-Sokoly-Tile-Tier": "upstream-basemap"],
                        body: mvt,
                        headOnly: headOnly,
                        keepAlive: keepAlive,
                        remainingBuffer: remainingBuffer
                    )
                } else if let http = resp as? HTTPURLResponse, http.statusCode == 404 {
                    Self.writeAtomic(data: Data(), to: missUrl)
                    self.sendHttpResponse(
                        on: connection,
                        status: "404 Not Found",
                        contentType: "text/plain",
                        cacheControl: "no-store",
                        extraHeaders: [:],
                        body: Data(),
                        headOnly: headOnly,
                        keepAlive: keepAlive,
                        remainingBuffer: remainingBuffer
                    )
                } else {
                    self.sendHttpResponse(
                        on: connection,
                        status: "503 Service Unavailable",
                        contentType: "text/plain",
                        cacheControl: "no-store",
                        extraHeaders: ["Retry-After": "5"],
                        body: Data(),
                        headOnly: headOnly,
                        keepAlive: keepAlive,
                        remainingBuffer: remainingBuffer
                    )
                }
            }.resume()
        }
    }

    private func resolveOpenFreeMapTemplateWithCompletion(
        completion: @escaping @Sendable (String?) -> Void
    ) {
        if let existing = stateLock.withLock({ cachedOpenFreeMapTemplate }) {
            completion(existing)
            return
        }
        guard enableUpstreamFetch,
              isNetworkReachable,
              let tjUrl = URL(string: "https://tiles.openfreemap.org/planet") else {
            completion(nil)
            return
        }
        var req = URLRequest(url: tjUrl)
        req.setValue("Mozilla/5.0 (SokolyEFB/0.4)", forHTTPHeaderField: "User-Agent")
        urlSession.dataTask(with: req) { [weak self] data, _, error in
            guard let self else {
                completion(nil)
                return
            }
            guard error == nil,
                  let data,
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let tiles = obj["tiles"] as? [String],
                  let first = tiles.first,
                  !first.isEmpty else {
                completion(nil)
                return
            }
            self.stateLock.withLock {
                self.cachedOpenFreeMapTemplate = first
            }
            completion(first)
        }.resume()
    }

    private func resolveOpenFreeMapTemplateAsync() async -> String? {
        if let existing = stateLock.withLock({ cachedOpenFreeMapTemplate }) {
            return existing
        }
        guard enableUpstreamFetch,
              isNetworkReachable,
              let tjUrl = URL(string: "https://tiles.openfreemap.org/planet") else {
            return nil
        }
        var req = URLRequest(url: tjUrl)
        req.setValue("Mozilla/5.0 (SokolyEFB/0.4)", forHTTPHeaderField: "User-Agent")
        guard let (data, _) = try? await urlSession.data(for: req),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let tiles = obj["tiles"] as? [String],
              let first = tiles.first,
              !first.isEmpty else {
            return nil
        }
        stateLock.withLock {
            cachedOpenFreeMapTemplate = first
        }
        return first
    }

    func sendHttpResponse(
        on connection: NWConnection,
        status: String,
        contentType: String,
        cacheControl: String,
        extraHeaders: [String: String],
        body: Data,
        headOnly: Bool,
        keepAlive: Bool,
        remainingBuffer: Data
    ) {
        var headerText = "HTTP/1.1 \(status)\r\n"
        headerText += "Content-Type: \(contentType)\r\n"
        headerText += "Content-Length: \(body.count)\r\n"
        headerText += "Cache-Control: \(cacheControl)\r\n"
        if keepAlive {
            headerText += "Connection: keep-alive\r\n"
            headerText += "Keep-Alive: timeout=30, max=256\r\n"
        } else {
            headerText += "Connection: close\r\n"
        }
        for (k, v) in extraHeaders {
            headerText += "\(k): \(v)\r\n"
        }
        headerText += "\r\n"

        var payload = Data(headerText.utf8)
        if !headOnly && !body.isEmpty {
            payload.append(body)
        }
        if keepAlive {
            connection.send(
                content: payload,
                contentContext: .defaultMessage,
                isComplete: false,
                completion: .contentProcessed { [weak self] sendError in
                    guard let self, sendError == nil else {
                        connection.cancel()
                        return
                    }
                    self.handlerQueue.async {
                        self.processBufferedOrReceive(on: connection, accumulated: remainingBuffer)
                    }
                }
            )
        } else {
            connection.send(
                content: payload,
                contentContext: .finalMessage,
                isComplete: true,
                completion: .contentProcessed { [weak self] _ in
                    self?.handlerQueue.asyncAfter(deadline: .now() + 0.05) {
                        connection.cancel()
                    }
                }
            )
        }
    }

    // MARK: - Paths, FAA Esri MapServer Mapping & Binary Utilities

    private func tileFileUrl(
        authority: AeroDataAuthority,
        effectiveDate: String,
        z: Int,
        x: Int,
        y: Int,
        ext: String
    ) -> URL {
        cacheRootDirectory
            .appendingPathComponent(authority.rawValue, isDirectory: true)
            .appendingPathComponent(effectiveDate, isDirectory: true)
            .appendingPathComponent("\(z)", isDirectory: true)
            .appendingPathComponent("\(x)", isDirectory: true)
            .appendingPathComponent("\(y).\(ext)")
    }

    private func basemapTileFileUrl(z: Int, x: Int, y: Int, ext: String) -> URL {
        basemapCacheRootDirectory
            .appendingPathComponent("\(z)", isDirectory: true)
            .appendingPathComponent("\(x)", isDirectory: true)
            .appendingPathComponent("\(y).\(ext)")
    }

    private func fontFileUrl(fontStack: String, rangeFile: String) -> URL {
        fontCacheRootDirectory
            .appendingPathComponent(fontStack, isDirectory: true)
            .appendingPathComponent(rangeFile)
    }

    private static func normalizeMvtPayload(_ data: Data) -> Data? {
        if data.isEmpty { return data }
        if data.count >= 2, data[0] == 0x1f, data[1] == 0x8b {
            return PmtilesArchiveReader.gunzip(data)
        }
        if data[0] == 0x3c {
            return nil
        }
        return data
    }

    private func legacyTileFileUrl(
        authority: AeroDataAuthority,
        effectiveDate: String,
        z: Int,
        x: Int,
        y: Int,
        ext: String
    ) -> URL? {
        legacyCachesDirectory?
            .appendingPathComponent(authority.rawValue, isDirectory: true)
            .appendingPathComponent(effectiveDate, isDirectory: true)
            .appendingPathComponent("\(z)", isDirectory: true)
            .appendingPathComponent("\(x)", isDirectory: true)
            .appendingPathComponent("\(y).\(ext)")
    }

    private static func upstreamUrl(for authority: AeroDataAuthority, z: Int, x: Int, y: Int) -> URL? {
        let serviceName: String
        switch authority {
        case .faaVfrSectional:
            serviceName = "VFR_Sectional"
        case .faaVfrTerminal:
            serviceName = "VFR_Terminal"
        case .faaIfrLow:
            serviceName = "IFR_AreaLow"
        case .faaIfrHigh:
            serviceName = "IFR_High"
        default:
            return nil
        }
        // Esri MapServer REST tile scheme uses /{z}/{y}/{x}.
        return URL(string: "https://tiles.arcgis.com/tiles/ssFJjBXIUyZDrSYZ/arcgis/rest/services/\(serviceName)/MapServer/tile/\(z)/\(y)/\(x)")
    }

    private static func detectImageContentType(_ data: Data) -> String? {
        guard data.count >= 12 else { return nil }
        if data[0] == 0x89, data[1] == 0x50, data[2] == 0x4e, data[3] == 0x47 {
            return "image/png"
        }
        if data[0] == 0xff, data[1] == 0xd8, data[2] == 0xff {
            return "image/jpeg"
        }
        if data[0] == 0x52, data[1] == 0x49, data[2] == 0x46, data[3] == 0x46,
           data[8] == 0x57, data[9] == 0x45, data[10] == 0x42, data[11] == 0x50 {
            return "image/webp"
        }
        return nil
    }

    private static func writeAtomic(
        data: Data,
        to destination: URL,
        removingSiblingMiss siblingMiss: URL? = nil
    ) {
        let fm = FileManager.default
        let parent = destination.deletingLastPathComponent()
        try? fm.createDirectory(at: parent, withIntermediateDirectories: true)
        markExcludedFromBackup(parent)
        let tmp = parent.appendingPathComponent(".tmp.\(UUID().uuidString)")
        do {
            try data.write(to: tmp, options: .atomic)
            if fm.fileExists(atPath: destination.path) {
                try? fm.removeItem(at: destination)
            }
            try fm.moveItem(at: tmp, to: destination)
            markExcludedFromBackup(destination)
            if let siblingMiss, fm.fileExists(atPath: siblingMiss.path) {
                try? fm.removeItem(at: siblingMiss)
            }
        } catch {
            try? fm.removeItem(at: tmp)
        }
    }

    private static func latLonToTileXY(z: Int, latDeg: Double, lonDeg: Double) -> (Int, Int) {
        let n = Double(1 << z)
        let clampedLon = min(max(lonDeg, -180.0), 179.999999)
        let clampedLat = min(max(latDeg, -85.051128), 85.051128)
        let x = min(max(Int(((clampedLon + 180.0) / 360.0) * n), 0), (1 << z) - 1)
        let rad = clampedLat * .pi / 180.0
        let yNorm = (1.0 - asinh(tan(rad)) / .pi) / 2.0
        let y = min(max(Int(yNorm * n), 0), (1 << z) - 1)
        return (x, y)
    }
}
