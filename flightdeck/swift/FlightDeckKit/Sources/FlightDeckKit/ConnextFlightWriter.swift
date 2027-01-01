import CryptoKit
import Darwin
import Foundation
import QuartzCore

/// Capture both clocks at ingress. Darwin CLOCK_MONOTONIC includes device sleep.
struct RecordingInstant: Sendable {
    let ms: UInt64
    let utc: Date

    static var sessionNowMs: UInt64 { UInt64(max(0, CACurrentMediaTime() * 1000)) }
    private let sessionMs: UInt64

    init(ms: UInt64 = clock_gettime_nsec_np(CLOCK_MONOTONIC) / 1_000_000,
         utc: Date = Date(), sessionMs: UInt64 = RecordingInstant.sessionNowMs) {
        self.sessionMs = sessionMs
        self.ms = ms
        self.utc = utc
    }

    func delay(since eventMs: UInt64) -> UInt64 {
        sessionMs - min(sessionMs, eventMs)
    }
}

struct ConnextRecordingState: Encodable, Equatable, Sendable {
    var altitude_class = "unknown"
    var altitude_source: String?
    var gps_supports_panel: Bool?
    var baro_setting_hpa: Double?
    var baro_standard: Bool?
    var cabin_behaviour: String?
    var cabin_finding: String?
    var guidance = "none"
    var route_revision: UInt64 = 0
    var route_cause = "initial"
    var flight_phase = "unknown"
    var attitude_source = "unknown"
    var position_source = "unknown"
    var app = "foreground"
    var screen_locked = false

    func json() -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        guard let data = try? encoder.encode(self) else { return "{}" }
        return String(decoding: data, as: UTF8.self)
    }
}

/// Only a verified build can open the recording pipeline. A caller's logging
/// preference can turn recording off, never grant access.
struct ConnextRecordingAccess: Sendable {
    private init() {}
    static var live: Self? {
        FlightDeckBuildGate.resolveEnvironment() == .staging ? Self() : nil
    }

    #if DEBUG && SWIFT_PACKAGE
    // Internal to the testable debug module. Never used by a public initializer.
    static let fixture = Self()
    #endif
}

/// All mutable state and file handles belong to the recorder's serial queue.
final class ConnextFlightWriter {
    struct Part: Codable {
        let name: String
        let rows: Int
        let sha256: String
    }

    struct Manifest: Codable {
        let version: Int
        let appBuild: String
        let start: String
        let end: String
        let panelSoftware: [String]
        let parts: [Part]
        var openGap: OpenGap?
    }

    struct OpenGap: Codable {
        let reason: String
        let from_ms: UInt64
        let dropped: Int
    }

    private let permitted: Bool
    private let root: URL
    private let partLimit: Int
    private let totalLimit: Int
    private let available: () -> Int64
    private let write: (FileHandle, Data) throws -> Void
    private enum Cause: String {
        case backlog
        case writeError = "write_error"
        case lowDisk = "low_disk"

        var label: String { rawValue.replacingOccurrences(of: "_", with: " ") }
    }

    private struct Gap {
        let reason: Cause
        let from: UInt64
        var dropped: Int
        var retry: UInt64
    }

    private var gap: Gap?
    private var savingRecovery = false

    private var openGap: OpenGap? {
        guard let gap, !savingRecovery else { return nil }
        return OpenGap(reason: gap.reason.rawValue, from_ms: gap.from, dropped: gap.dropped)
    }

    // A paused writer may only have enough space for the reserved manifest.
    // Keep the last synchronized part hashes, even if a retry also fails.
    private func checkpointLoss() {
        guard let folder, let openGap else { return }
        let url = folder.appendingPathComponent("manifest.json")
        guard let data = try? Data(contentsOf: url),
              var saved = try? JSONDecoder().decode(Manifest.self, from: data) else { return }
        saved.openGap = openGap
        try? JSONEncoder().encode(saved).write(to: url, options: .atomic)
    }

    private var firstCause: Cause?
    private var full = false
    private var checkpoint: Part?
    private var pendingStart: UInt64?
    private var pendingRows = 0
    private var pendingWire: UInt64 = 0
    private var repair: (url: URL, size: Int)?
    private let fm = FileManager.default
    private let utc = ISO8601DateFormatter()
    private let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "unknown"
    private var older: [(url: URL, size: Int)] = []
    private var olderBytes = 0
    private var started: RecordingInstant?
    private var disconnected: UInt64?
    private var lastClock: UInt64 = 0
    private var elapsed: UInt64 = 0
    private var metadataChanged = false
    private(set) var catalogueChanged = false
    private var end = Date()
    private var closed: [Part] = []
    private var versions = Set<String>()
    private var handle: FileHandle?
    private var digest = SHA256()
    private var pending = Data()
    private var rows = 0
    private var partBytes = 0
    private var lastState: String?
    private(set) var folder: URL?
    private(set) var file: URL?
    private(set) var warning: String?
    private(set) var bytes = 0
    private(set) var records: UInt64 = 0
    var bufferedBytes: Int { pending.count }
    var writing: Bool { handle != nil && started != nil && gap == nil && !full }
    var hasSpace: Bool { permitted && !full && available() >= 500_000_000 }

    init(
        access: ConnextRecordingAccess? = .live, root: URL, partLimit: Int = 16 * 1024 * 1024, totalLimit: Int = 256 * 1024 * 1024,
        available: (() -> Int64)? = nil,
        write: @escaping (FileHandle, Data) throws -> Void = { try $0.write(contentsOf: $1) }
    ) {
        permitted = access != nil
        self.root = root
        self.write = write
        self.partLimit = partLimit
        self.totalLimit = totalLimit
        self.available = available ?? {
            let path = FileManager.default.fileExists(atPath: root.path) ? root : root.deletingLastPathComponent()
            let attrs = try? FileManager.default.attributesOfFileSystem(forPath: path.path)
            return (attrs?[.systemFreeSize] as? NSNumber)?.int64Value ?? 0
        }
        utc.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    }

    private func saved() -> [URL] {
        let items = (try? fm.contentsOfDirectory(at: root, includingPropertiesForKeys: [.isDirectoryKey])) ?? []
        return items.filter { url in
            guard url.lastPathComponent.range(of: #"^\d{8}T\d{9}Z(-\d+)?$"#, options: .regularExpression) != nil,
                  let info = try? url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]) else { return false }
            return info.isDirectory == true && info.isSymbolicLink != true
        }.sorted { $0.lastPathComponent > $1.lastPathComponent }
    }

    func connect(at now: RecordingInstant) {
        guard permitted else { return }
        expire(now)
        disconnected = nil
        guard started == nil else { return }
        started = now
        warning = nil
        elapsed = 0
        bytes = 0
        records = 0
        closed = []
        versions = []
        lastState = nil
        folder = nil
        file = nil
        gap = nil
        firstCause = nil
        full = false
        checkpoint = nil
        repair = nil
        metadataChanged = false
        do {
            try prepareFolder(now)
            guard available() >= 500_000_000 else {
                interrupt(.lowDisk, now)
                return
            }
            try openPart(now)
            flush(at: now)
        } catch { interrupt(.writeError, now) }
    }

    private func prepareFolder(_ start: RecordingInstant) throws {
        guard folder == nil else { return }
        var directory = root
        try fm.createDirectory(at: directory, withIntermediateDirectories: true)
        var flags = URLResourceValues()
        flags.isExcludedFromBackup = true
        try directory.setResourceValues(flags)

        older = try saved().map { url in
            let files = try fm.contentsOfDirectory(at: url, includingPropertiesForKeys: [.fileSizeKey])
            let size = try files.reduce(0) { sum, item in
                sum + (try item.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0)
            }
            return (url, size)
        }
        olderBytes = older.reduce(0) { $0 + $1.size }
        let stamp = utc.string(from: start.utc).filter { $0.isNumber || $0 == "T" || $0 == "Z" }
        var url = root.appendingPathComponent(stamp, isDirectory: true)
        var suffix = 0
        while fm.fileExists(atPath: url.path) {
            suffix += 1
            url = root.appendingPathComponent("\(stamp)-\(suffix)", isDirectory: true)
        }
        try fm.createDirectory(at: url, withIntermediateDirectories: false)
        catalogueChanged = true
        folder = url
    }

    func disconnect(at now: RecordingInstant) {
        guard started != nil else { return }
        if disconnected == nil { disconnected = now.ms }
        flush(at: now)
    }

    private func expire(_ now: RecordingInstant) {
        if let disconnected, now.ms >= disconnected + 1_800_000 {
            flush(at: now)
            try? handle?.close()
            handle = nil
            started = nil
            self.disconnected = nil
        }
    }

    func tick(at now: RecordingInstant) {
        expire(now)
        guard advance(now) else { return }
        if gap != nil { resume(now) }
        if handle != nil, now.ms >= lastClock + 60_000 {
            record("clock", utc.string(from: now.utc), at: now)
        }
        flush(at: now)
    }

    private func advance(_ now: RecordingInstant) -> Bool {
        guard let started, !full else { return false }
        elapsed = max(elapsed, now.ms - min(now.ms, started.ms))
        return true
    }

    func software(_ values: [String]) {
        guard started != nil else { return }
        for value in values where versions.count < 32 {
            guard value.range(of: #"^\d{1,4}(\.\d{1,4}){1,3}[a-zA-Z]?$"#, options: .regularExpression) != nil else { continue }
            if versions.insert(value).inserted { metadataChanged = true }
        }
    }

    func record(_ stream: String, _ payload: String, at now: RecordingInstant) {
        expire(now)
        guard advance(now) else { return }
        let state = stream == "app_state"
        if state {
            guard lastState != payload else { return }
            lastState = payload
        }
        if gap != nil {
            resume(now)
            if gap != nil { gap?.dropped += 1 }
            // A successful recovery already included the newest state.
            if gap != nil || state { return }
        }
        if now.ms >= lastClock + 60_000 && stream != "clock" {
            record("clock", utc.string(from: now.utc), at: now)
        }
        let row = stream == "# MARKER"
            ? "# MARKER\t\(elapsed)\t\(utc.string(from: now.utc))\t\(payload)\n"
            : "\(elapsed)\t\(stream)\t\(payload)\n"
        do {
            let clock = stream == "clock"
            if partBytes + row.utf8.count > partLimit && handle != nil {
                try rotate(now)
                if clock { return }
            }
            guard handle != nil else {
                if !clock { gap?.dropped += 1 }
                return
            }
            if clock { lastClock = now.ms }
            try append(row, now)
            guard !full else { return }
            if !clock {
                pendingStart = pendingStart ?? elapsed
                pendingRows += 1
            }
            if stream == "controller_to_device" || stream == "device_to_controller" {
                records &+= 1
                pendingWire &+= 1
            }
            if pending.count >= 65536 { flush(at: now) }
        } catch {
            interrupt(.writeError, now)
            if stream != "clock" { gap?.dropped += 1 }
        }
    }

    private func rotate(_ now: RecordingInstant) throws {
        flush(at: now)
        guard let handle else { return }
        try handle.close()
        self.handle = nil
        if let checkpoint { closed.append(checkpoint) }
        checkpoint = nil
        try openPart(now)
    }

    private func openPart(_ now: RecordingInstant) throws {
        guard let folder else { throw CocoaError(.fileNoSuchFile) }
        let url = folder.appendingPathComponent(String(format: "part-%03d.tsv", closed.count + 1))
        try Data().write(to: url, options: .withoutOverwriting)
        file = url
        digest = SHA256()
        rows = 0
        partBytes = 0
        repair = (url, 0)
        handle = try FileHandle(forWritingTo: url)
        repair = nil
        lastClock = now.ms
        try append("\(elapsed)\tclock\t\(utc.string(from: now.utc))\n", now)
    }

    private func append(_ line: String, _ now: RecordingInstant) throws {
        let data = Data(line.utf8)
        let projected = bytes + data.count + max(8192, 2048 + (closed.count + 1) * 320)
        while projected + olderBytes > totalLimit, let oldest = older.last {
            try fm.removeItem(at: oldest.url)
            olderBytes -= oldest.size
            older.removeLast()
            catalogueChanged = true
        }
        guard projected <= totalLimit else {
            flush(at: now)
            full = true
            warning = firstPrefix + "Recording stopped at the flight size limit."
            try? handle?.close()
            handle = nil
            return
        }
        guard partBytes + data.count <= partLimit else { throw CocoaError(.fileWriteOutOfSpace) }
        digest.update(data: data)
        pending.append(data)
        rows += 1
        bytes += data.count
        partBytes += data.count
        end = now.utc
    }

    func flush(at now: RecordingInstant = RecordingInstant()) {
        guard let handle, let file, let folder, let started, !full else { return }
        guard available() >= 500_000_000 else {
            interrupt(.lowDisk, now)
            return
        }
        guard !pending.isEmpty || metadataChanged else { return }
        do {
            if !pending.isEmpty {
                try write(handle, pending)
                try handle.synchronize()
            }
            let hash = digest.finalize().map { String(format: "%02x", $0) }.joined()
            let part = Part(name: file.lastPathComponent, rows: rows, sha256: hash)
            let manifest = Manifest(
                version: 2, appBuild: build, start: utc.string(from: started.utc),
                end: utc.string(from: end), panelSoftware: versions.sorted(), parts: closed + [part], openGap: openGap
            )
            let data = try JSONEncoder().encode(manifest)
            try data.write(to: folder.appendingPathComponent("manifest.json"), options: .atomic)
            checkpoint = part
            clearPending()
            metadataChanged = false
        } catch { interrupt(.writeError, now) }
    }

    private func clearPending() {
        pending.removeAll(keepingCapacity: true)
        pendingRows = 0
        pendingStart = nil
        pendingWire = 0
    }

    func refreshCatalogue() -> [URL] {
        guard permitted else { return [] }
        catalogueChanged = false
        return saved()
    }

    private var firstPrefix: String {
        firstCause.map { "First gap: \($0.label). " } ?? ""
    }

    func backlog(at now: RecordingInstant, count: Int, state: String?) {
        expire(now)
        guard advance(now) else { return }
        if let state { lastState = state }
        if gap == nil {
            firstCause = firstCause ?? .backlog
            gap = Gap(reason: .backlog, from: elapsed, dropped: 0, retry: now.ms)
            warning = firstPrefix + "Recording paused (backlog)."
        }
        gap?.dropped += count
        checkpointLoss()
    }

    // A checkpoint covers the synchronized file prefix AND its atomic manifest.
    // Discard any uncommitted suffix, including a partial system write.
    private func interrupt(_ cause: Cause, _ now: RecordingInstant) {
        guard advance(now) else { return }
        firstCause = firstCause ?? cause
        if gap == nil {
            gap = Gap(reason: cause, from: pendingStart ?? elapsed, dropped: 0, retry: now.ms)
        }
        gap?.dropped += pendingRows
        gap?.retry = now.ms + 60_000
        warning = firstPrefix + "Recording paused (\(cause.label)). Retrying in 60 s."
        if let handle, let file {
            try? handle.close()
            repair = (file, partBytes - pending.count)
            self.handle = nil
        }
        if let checkpoint { closed.append(checkpoint) }
        checkpoint = nil
        bytes -= pending.count
        records -= pendingWire
        clearPending()
        try? restorePrefix()
        savingRecovery = false
        checkpointLoss()
    }

    private func restorePrefix() throws {
        guard let repair else { return }
        if repair.size == 0 {
            try fm.removeItem(at: repair.url)
        } else {
            let file = try FileHandle(forWritingTo: repair.url)
            defer { try? file.close() }
            try file.truncate(atOffset: UInt64(repair.size))
            try file.synchronize()
        }
        self.repair = nil
    }

    private func resume(_ now: RecordingInstant) {
        guard let loss = gap, let started, now.ms >= loss.retry, !full else { return }
        do {
            if handle == nil {
                try prepareFolder(started)
                guard available() >= 500_000_000 else {
                    interrupt(.lowDisk, now)
                    return
                }
                try restorePrefix()
                try openPart(now)
            }
            let info = "{\"reason\":\"\(loss.reason.rawValue)\",\"from_ms\":\(loss.from),\"dropped\":\(loss.dropped)}"
            let state = lastState ?? ConnextRecordingState().json()
            let lines = "\(elapsed)\tgap\t\(info)\n\(elapsed)\tapp_state\t\(state)\n"
            if partBytes + lines.utf8.count > partLimit { try rotate(now) }
            guard handle != nil else { return }
            try append(lines, now)
            rows += 1
            savingRecovery = true
            flush(at: now)
            savingRecovery = false
            guard handle != nil else { return }
            gap = nil
            let duration = elapsed - loss.from
            let seconds = duration.isMultiple(of: 1000) ? "\(duration / 1000)" : String(format: "%.3f", Double(duration) / 1000)
            warning = firstPrefix + "Recording resumed after \(seconds) s (\(loss.dropped) rows lost)."
        } catch { interrupt(.writeError, now) }
    }
}
