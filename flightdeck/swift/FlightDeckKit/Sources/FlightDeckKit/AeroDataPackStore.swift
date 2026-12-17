import CryptoKit
import Darwin
import Foundation
import Observation
import flightdeck_ffiFFI

/// Pure ICAO AIRAC (28-day, Annex 15 §6.2 / FAA AIM 1-1-17) and FAA Aeronautical Chart (56-day)
/// UTC cycle grid anchored at `AIRAC 2601` (`2026-01-22T09:01:00Z`), matching `v99n62`'s `aerocontext-navdata`.
public enum AiracCycleGrid {
    /// `2026-01-22T09:01:00Z` — exact UTC activation instant of `AIRAC 2601`.
    public static let anchor2601UnixSeconds: TimeInterval = 1_769_072_460.0
    /// Seconds in one 28-day ICAO AIRAC cycle (`2,419,200 s`).
    public static let airac28DaySeconds: TimeInterval = 28.0 * 86_400.0
    /// Seconds in one 56-day FAA Visual / Enroute chart edition (`4,838,400 s`).
    public static let chart56DaySeconds: TimeInterval = 56.0 * 86_400.0

    /// Parses an RFC-3339 / ISO-8601 UTC timestamp (`"2026-10-29T09:01:00Z"` or `"2026-12-03T12:00:00Z"`).
    public static func parseIso8601Utc(_ text: String) -> Date? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        if let fast = parseIso8601FastAscii(trimmed) {
            return fast
        }
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let exact = formatter.date(from: trimmed) {
            return exact
        }
        formatter.formatOptions = [.withInternetDateTime]
        if let standard = formatter.date(from: trimmed) {
            return standard
        }
        // Accept bare `YYYY-MM-DD` as `09:01:00Z` on that date.
        if trimmed.count == 10 {
            return formatter.date(from: "\(trimmed)T09:01:00Z")
        }
        return nil
    }

    private static func parseIso8601FastAscii(_ text: String) -> Date? {
        let b = Array(text.utf8)
        let n = b.count
        guard n >= 10, b[4] == 0x2D, b[7] == 0x2D else { return nil }

        func digits(_ start: Int, _ len: Int) -> Int? {
            guard start + len <= n else { return nil }
            var acc = 0
            for idx in start..<(start + len) {
                let d = Int(b[idx]) - 0x30
                guard d >= 0, d <= 9 else { return nil }
                acc = acc * 10 + d
            }
            return acc
        }

        guard let year = digits(0, 4),
              let month = digits(5, 2), (1...12).contains(month),
              let day = digits(8, 2), (1...31).contains(day) else {
            return nil
        }

        var hour = 9
        var minute = 1
        var second = 0
        var fracSeconds = 0.0
        var tzOffsetSeconds = 0

        if n > 10 {
            guard n >= 20, (b[10] == 0x54 || b[10] == 0x74), b[13] == 0x3A, b[16] == 0x3A,
                  let hh = digits(11, 2), (0...23).contains(hh),
                  let mm = digits(14, 2), (0...59).contains(mm),
                  let ss = digits(17, 2), (0...60).contains(ss) else {
                return nil
            }
            hour = hh
            minute = mm
            second = ss
            var pos = 19
            if pos < n, b[pos] == 0x2E {
                pos += 1
                var scale = 0.1
                var fracCount = 0
                while pos < n {
                    let d = Int(b[pos]) - 0x30
                    guard d >= 0, d <= 9 else { break }
                    fracSeconds += Double(d) * scale
                    scale *= 0.1
                    fracCount += 1
                    pos += 1
                }
                guard fracCount > 0 else { return nil }
            }
            guard pos < n else { return nil }
            if b[pos] == 0x5A || b[pos] == 0x7A {
                guard pos + 1 == n else { return nil }
            } else if b[pos] == 0x2B || b[pos] == 0x2D {
                let sign = (b[pos] == 0x2B) ? 1 : -1
                pos += 1
                guard let tzH = digits(pos, 2), (0...23).contains(tzH) else { return nil }
                pos += 2
                if pos < n, b[pos] == 0x3A { pos += 1 }
                guard let tzM = digits(pos, 2), (0...59).contains(tzM), pos + 2 == n else {
                    return nil
                }
                tzOffsetSeconds = sign * (tzH * 3600 + tzM * 60)
            } else {
                return nil
            }
        }

        var tmStruct = Darwin.tm()
        tmStruct.tm_year = Int32(year - 1900)
        tmStruct.tm_mon = Int32(month - 1)
        tmStruct.tm_mday = Int32(day)
        tmStruct.tm_hour = Int32(hour)
        tmStruct.tm_min = Int32(minute)
        tmStruct.tm_sec = Int32(second)
        let unixSec = Darwin.timegm(&tmStruct)
        guard unixSec != -1 || (year == 1969 && month == 12 && day == 31 && hour == 23 && minute == 59 && second == 59) else {
            return nil
        }
        return Date(timeIntervalSince1970: Double(unixSec) + fracSeconds - Double(tzOffsetSeconds))
    }

    /// Formats `date` as compact UTC (`"2026-11-26 09:01Z"`).
    public static func formatUtcShort(_ date: Date) -> String {
        let formatter = DateFormatter()
        formatter.calendar = Calendar(identifier: .gregorian)
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = TimeZone(secondsFromGMT: 0)
        formatter.dateFormat = "yyyy-MM-dd HH:mm'Z'"
        return formatter.string(from: date)
    }

    /// Derives the 4-digit AIRAC cycle code (`"2611"`) containing `utcDate` via Rust `flightdeck-map`.
    public static func airacCode(at utcDate: Date) -> String {
        let secs = Int64(floor(utcDate.timeIntervalSince1970))
        let buf = flightdeck_airac_code_at_unix(secs)
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return "" }
        return String(data: Data(bytes: ptr, count: buf.len), encoding: .utf8) ?? ""
    }

    /// 56-day FAA Visual / Enroute chart edition anchor (`2026-10-29T09:01:00Z`).
    public static let chart56DayAnchorUnixSeconds: TimeInterval = 1_793_264_460.0

    /// Returns the active 56-day FAA chart cycle window containing `utcDate` via Rust `flightdeck-map`.
    public static func current56DayChartCycle(
        at utcDate: Date
    ) -> (airacCode: String, effectiveDate: String, expiresDate: String, effectiveFromUtc: Date, effectiveUntilUtc: Date) {
        struct WireChartCycle: Decodable {
            let airacCode: String
            let effectiveDate: String
            let expiresDate: String
            let effectiveFromUnix: Int64
            let effectiveUntilUnix: Int64
        }
        let secs = Int64(floor(utcDate.timeIntervalSince1970))
        let buf = flightdeck_chart_56day_cycle_json(secs)
        defer { flightdeck_byte_buffer_free(buf) }
        if let ptr = buf.ptr, buf.len > 0,
           let wire = try? JSONDecoder().decode(WireChartCycle.self, from: Data(bytes: ptr, count: buf.len)) {
            return (
                airacCode: wire.airacCode,
                effectiveDate: wire.effectiveDate,
                expiresDate: wire.expiresDate,
                effectiveFromUtc: Date(timeIntervalSince1970: TimeInterval(wire.effectiveFromUnix)),
                effectiveUntilUtc: Date(timeIntervalSince1970: TimeInterval(wire.effectiveUntilUnix))
            )
        }
        let delta = utcDate.timeIntervalSince1970 - chart56DayAnchorUnixSeconds
        let step = Int(floor(delta / chart56DaySeconds))
        let start = Date(timeIntervalSince1970: chart56DayAnchorUnixSeconds + Double(step) * chart56DaySeconds)
        return ("", "", "", start, start.addingTimeInterval(chart56DaySeconds))
    }
}

/// Authority and product family managed in the offline aeronautical data store (`v99n62` + `Flightbag`).
public enum AeroDataAuthority: String, CaseIterable, Codable, Identifiable, Sendable {
    /// FAA 28-Day NASR 3D Airspace (`airspace.pmtiles`).
    case faaNasrAirspace = "faa-nasr-airspace"
    /// FAA 28-Day NASR Waypoints, VOR/VORTAC/NDB Navaids & Airports (`nasr_waypoints.bin`).
    case faaNasrWaypoints = "faa-nasr-waypoints"
    /// FAA 28-Day Airport Surface Pavement, Markings & Taxiway Network (`airport_surface.pmtiles`).
    case faaAirportSurface = "faa-airport-surface"
    /// FAA 28-Day Instrument Procedures & Airways (`cifp_procedures.bin`).
    case faaCifp = "faa-cifp"
    /// FAA 28-Day Terminal Procedure Plates & Airport Diagrams (`dtpp_plates.bin`).
    case faaDtpp = "faa-dtpp"
    /// FAA 56-Day VFR Sectional Raster Charts (`vfr_sectional.pmtiles`, `1:500,000`).
    case faaVfrSectional = "faa-vfr-sectional"
    /// FAA 56-Day VFR Terminal Area Raster Charts (`vfr_terminal.pmtiles`, `1:250,000`).
    case faaVfrTerminal = "faa-vfr-terminal"
    /// FAA 56-Day IFR Enroute Low Altitude Charts (`ifr_low.pmtiles`).
    case faaIfrLow = "faa-ifr-low"
    /// FAA 56-Day IFR Enroute High Altitude Charts (`ifr_high.pmtiles`).
    case faaIfrHigh = "faa-ifr-high"

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .faaNasrAirspace: "3D NASR Airspace"
        case .faaNasrWaypoints: "US Waypoints & Navaids"
        case .faaAirportSurface: "US Airport Surface"
        case .faaCifp: "US Procedures & Airways"
        case .faaDtpp: "US Terminal Procedure Plates"
        case .faaVfrSectional: "US VFR Sectional (1:500k)"
        case .faaVfrTerminal: "US VFR Terminal TAC (1:250k)"
        case .faaIfrLow: "US IFR Enroute Low"
        case .faaIfrHigh: "US IFR Enroute High"
        }
    }

    public var cadenceBadge: String {
        switch self {
        case .faaNasrAirspace, .faaNasrWaypoints, .faaAirportSurface, .faaCifp, .faaDtpp:
            "28d AIRAC"
        case .faaVfrSectional, .faaVfrTerminal, .faaIfrLow, .faaIfrHigh:
            "56d FAA"
        }
    }

    public var expectedFileName: String {
        switch self {
        case .faaNasrAirspace: "airspace.pmtiles"
        case .faaNasrWaypoints: "nasr_waypoints.bin"
        case .faaAirportSurface: "airport_surface.pmtiles"
        case .faaCifp: "cifp_procedures.bin"
        case .faaDtpp: "dtpp_plates.bin"
        case .faaVfrSectional: "vfr_sectional.pmtiles"
        case .faaVfrTerminal: "vfr_terminal.pmtiles"
        case .faaIfrLow: "ifr_low.pmtiles"
        case .faaIfrHigh: "ifr_high.pmtiles"
        }
    }

    /// Upstream authority & architectural compiler pipeline (`Flightbag` static cycle pack + `world-notices` live amendments).
    public var provenanceSubtitle: String {
        switch self {
        case .faaNasrAirspace:
            "Flightbag NASR compiler (airspace.pmtiles) + world-notices live TFR / SUA schedules"
        case .faaNasrWaypoints:
            "Flightbag 28-day NASR APT / NAV / FIX / AWY binary index (nasr_waypoints.bin)"
        case .faaAirportSurface:
            "Flightbag deterministic airport surface compiler (airport_surface.pmtiles, NASR + FAA AIS + Overture)"
        case .faaCifp:
            "Flightbag ARINC 424-18 airway & SID / STAR / Approach legs (cifp_procedures.bin) + world-notices FDC amendments"
        case .faaDtpp:
            "Flightbag FAA d-TPP GeoPDF approach plates & airport diagrams (dtpp_plates.bin)"
        case .faaVfrSectional:
            "Flightbag FAA VFR Sectional GeoTIFF harvester (vfr_sectional.pmtiles, z0..12)"
        case .faaVfrTerminal:
            "Flightbag FAA VFR Terminal TAC GeoTIFF harvester (vfr_terminal.pmtiles, z10..12)"
        case .faaIfrLow:
            "Flightbag FAA IFR_AreaLow GeoTIFF harvester (ifr_low.pmtiles, z0..11)"
        case .faaIfrHigh:
            "Flightbag FAA IFR_High GeoTIFF harvester (ifr_high.pmtiles, z0..9)"
        }
    }

    /// True when this authority's primary offline payload is a PMTiles v3 archive.
    public var isPmtilesArchive: Bool {
        expectedFileName.hasSuffix(".pmtiles")
    }

    /// True when this authority belongs to the 56-day FAA Aeronautical Chart series.
    public var isChartSeries: Bool {
        switch self {
        case .faaVfrSectional, .faaVfrTerminal, .faaIfrLow, .faaIfrHigh:
            return true
        case .faaNasrAirspace, .faaNasrWaypoints, .faaAirportSurface, .faaCifp, .faaDtpp:
            return false
        }
    }

    /// Maps manifests using underscore or hyphen authority slugs (`"faa_vfr_sectional"` / `"faa-vfr-sectional"`).
    public static func fromManifestSlug(_ raw: String, fileName: String = "") -> AeroDataAuthority? {
        let normalized = raw.lowercased().replacingOccurrences(of: "_", with: "-")
        switch normalized {
        case "faa-nasr-airspace":
            return .faaNasrAirspace
        case "faa-nasr-waypoints":
            return .faaNasrWaypoints
        case "faa-airport-surface":
            return .faaAirportSurface
        case "faa-nasr":
            if fileName.hasSuffix(".bin") { return .faaNasrWaypoints }
            if (fileName as NSString).lastPathComponent == "airport_surface.pmtiles" {
                return .faaAirportSurface
            }
            return .faaNasrAirspace
        case "faa-cifp", "faa-cifp-arinc424", "cifp":
            return .faaCifp
        case "faa-dtpp", "dtpp":
            return .faaDtpp
        case "faa-vfr-sectional":
            return .faaVfrSectional
        case "faa-vfr-terminal":
            return .faaVfrTerminal
        case "faa-ifr-low":
            return .faaIfrLow
        case "faa-ifr-high":
            return .faaIfrHigh
        default:
            return nil
        }
    }
}

/// Verified offline pack entry installed in the bundle seed or `Application Support/AeroDataStore`.
public struct InstalledAeroPack: Codable, Equatable, Identifiable, Sendable {
    public var authority: AeroDataAuthority
    public var airacCode: String
    public var effectiveDate: String
    public var expiresDate: String
    public var effectiveFromUtc: Date
    public var effectiveUntilUtc: Date
    public var sha256Hex: String
    public var sizeBytes: Int64
    public var minZoom: Int
    public var maxZoom: Int
    public var bounds: [Double]
    public var filePath: String
    public var isBundledSeed: Bool

    public var id: String {
        "\(authority.rawValue):\(effectiveDate):\(airacCode)"
    }

    /// True when this record only represents an on-demand regional tile cache sentinel rather than a complete archive.
    public var isOfflineTileCacheSentinel: Bool {
        filePath.hasSuffix("offline_tile_cache.json")
    }

    /// True when this record points to a complete downloadable or bundled cycle archive (`.pmtiles` or `.bin`).
    public var isFullArchive: Bool {
        !isOfflineTileCacheSentinel
    }

    public init(
        authority: AeroDataAuthority,
        airacCode: String,
        effectiveDate: String,
        expiresDate: String,
        effectiveFromUtc: Date,
        effectiveUntilUtc: Date,
        sha256Hex: String,
        sizeBytes: Int64,
        minZoom: Int,
        maxZoom: Int,
        bounds: [Double],
        filePath: String,
        isBundledSeed: Bool
    ) {
        self.authority = authority
        self.airacCode = airacCode
        self.effectiveDate = effectiveDate
        self.expiresDate = expiresDate
        self.effectiveFromUtc = effectiveFromUtc
        self.effectiveUntilUtc = effectiveUntilUtc
        self.sha256Hex = sha256Hex
        self.sizeBytes = sizeBytes
        self.minZoom = minZoom
        self.maxZoom = maxZoom
        self.bounds = bounds
        self.filePath = filePath
        self.isBundledSeed = isBundledSeed
    }

    /// Half-open ICAO AIRAC / FAA validity interval `[effectiveFromUtc, effectiveUntilUtc)`.
    public func isEffective(at referenceUtc: Date) -> Bool {
        effectiveFromUtc <= referenceUtc && referenceUtc < effectiveUntilUtc
    }

    /// Formatted file size (`"6.78 GB"`, `"490.1 MB"`, `"2.00 MB"`).
    public var formattedSize: String {
        let mb = Double(max(sizeBytes, 0)) / (1024.0 * 1024.0)
        if mb >= 1024.0 {
            return String(format: "%.2f GB", mb / 1024.0)
        }
        if mb >= 10.0 {
            return String(format: "%.1f MB", mb)
        }
        return String(format: "%.2f MB", mb)
    }

    /// Short SHA-256 provenance fingerprint (`"75e375ab…"`).
    public var shortSha256: String {
        guard sha256Hex.count >= 8 else { return sha256Hex }
        return String(sha256Hex.prefix(8))
    }
}

/// Deterministic cycle currency & offline availability classification (`v99n62` `Freshness` + strict invalidation).
public enum AeroPackValidity: Equatable, Sendable {
    /// Installed offline pack is within `[effectiveFromUtc, effectiveUntilUtc)` and verified on disk.
    case valid(pack: InstalledAeroPack, remainingSeconds: TimeInterval, hasPrefetchNext: Bool)
    /// Installed pack is past `effectiveUntilUtc` and no successor cycle has been downloaded — **STRICTLY INVALID**.
    case expiredInvalid(lastPack: InstalledAeroPack, expiredSecondsAgo: TimeInterval)
    /// Only a future prefetch cycle is present (`referenceUtc < effectiveFromUtc`) — not yet effective.
    case notYetEffective(nextPack: InstalledAeroPack, startsInSeconds: TimeInterval)
    /// Pack has not been downloaded to offline storage — cannot be rendered (online tile fallback is forbidden).
    case notDownloaded

    /// Returns the `InstalledAeroPack` **only** when `.valid`; returns `nil` when expired, future, or missing.
    public var activePack: InstalledAeroPack? {
        if case .valid(let pack, _, _) = self {
            return pack
        }
        return nil
    }

    public var isValidForUse: Bool {
        activePack != nil
    }

    public var isExpiredInvalid: Bool {
        if case .expiredInvalid = self { return true }
        return false
    }

    public var badgeText: String {
        switch self {
        case .valid(let pack, let remSec, let prefetch):
            let days = max(Int(floor(remSec / 86_400.0)), 0)
            let suffix = prefetch ? " +NEXT" : ""
            return "VALID · \(pack.airacCode) (\(days)d)\(suffix)"
        case .expiredInvalid(let lastPack, _):
            return "EXPIRED · \(lastPack.airacCode) INVALID"
        case .notYetEffective(let nextPack, _):
            return "PENDING · \(nextPack.airacCode)"
        case .notDownloaded:
            return "NOT DOWNLOADED"
        }
    }

    public var shortTag: String {
        switch self {
        case .valid(let pack, _, _):
            "CYCLE \(pack.airacCode)"
        case .expiredInvalid:
            "EXPIRED · INVALID"
        case .notYetEffective:
            "NOT EFFECTIVE"
        case .notDownloaded:
            "OFFLINE REQ"
        }
    }

    public var detailNote: String {
        switch self {
        case .valid(let pack, _, _):
            "Offline verified (\(pack.formattedSize), sha256 \(pack.shortSha256)…) · Effective \(pack.effectiveDate) → \(pack.expiresDate) 09:01Z"
        case .expiredInvalid(let lastPack, _):
            "Expired \(AiracCycleGrid.formatUtcShort(lastPack.effectiveUntilUtc)) with no updated cycle downloaded — suppressed as INVALID."
        case .notYetEffective(let nextPack, _):
            "Prefetched cycle \(nextPack.airacCode) activates \(AiracCycleGrid.formatUtcShort(nextPack.effectiveFromUtc))."
        case .notDownloaded:
            "Offline pre-download required before use. Unverified live chart streaming is disabled."
        }
    }
}

/// Immutable snapshot of currently valid offline packs passed into `EarthStyleBuilder`.
/// Excludes volatile countdown seconds so `Equatable` only changes when pack validity or cycle paths change.
public struct ResolvedAeroPackSet: Equatable, Sendable {
    public let airspace: InstalledAeroPack?
    public let waypoints: InstalledAeroPack?
    public let airportSurface: InstalledAeroPack?
    public let cifpProcedures: InstalledAeroPack?
    public let dtppPlates: InstalledAeroPack?
    public let vfrSectional: InstalledAeroPack?
    public let vfrTerminal: InstalledAeroPack?
    public let ifrLow: InstalledAeroPack?
    public let ifrHigh: InstalledAeroPack?

    public init(
        airspace: InstalledAeroPack?,
        waypoints: InstalledAeroPack?,
        airportSurface: InstalledAeroPack? = nil,
        cifpProcedures: InstalledAeroPack? = nil,
        dtppPlates: InstalledAeroPack? = nil,
        vfrSectional: InstalledAeroPack?,
        vfrTerminal: InstalledAeroPack?,
        ifrLow: InstalledAeroPack?,
        ifrHigh: InstalledAeroPack?
    ) {
        self.airspace = airspace
        self.waypoints = waypoints
        self.airportSurface = airportSurface
        self.cifpProcedures = cifpProcedures
        self.dtppPlates = dtppPlates
        self.vfrSectional = vfrSectional
        self.vfrTerminal = vfrTerminal
        self.ifrLow = ifrLow
        self.ifrHigh = ifrHigh
    }
}

/// Remote manifest sync progress state (`v99n62` `sync` workflow).
public enum AeroDataSyncState: Equatable, Sendable {
    case idle
    case checkingManifest
    case downloading(authority: AeroDataAuthority, fraction: Double)
    case synced(summary: String, checkedAtUtc: Date)
    case failed(message: String)
}

/// Remote manifest item (`v99n62` `ManifestEntry` + `Flightbag` `RollingEntry` dual-schema compatible).
public struct RemoteAeroManifestEntry: Codable, Equatable, Sendable {
    public let authority: String
    public let airac: String
    public let effectiveOn: String
    public let nextEffectiveOn: String
    public let effectiveFromUtc: String?
    public let effectiveUntilUtc: String?
    public let file: String?
    public let url: String
    public let sha256: String
    public let bytes: Int64
    public let minZoom: Int?
    public let maxZoom: Int?
    public let bounds: [Double]?
    public let cid: String?
    public let mirrorUrls: [String]?
    /// Display name of a chart-set member, e.g. `Northeast 1` for a d-TPP volume.
    public let title: String?
    /// Two-letter state codes a chart-set member covers.
    public let states: [String]?
    /// Boxes `[west, south, east, north]` the item actually covers, finer than `bounds`, when published.
    public let coverage: [[Double]]?

    enum CodingKeys: String, CodingKey {
        case authority
        case airac
        case airacCode = "airac_code"
        case effectiveOn = "effective_on"
        case effectiveDate = "effective_date"
        case nextEffectiveOn = "next_effective_on"
        case expiresDate = "expires_date"
        case effectiveFromUtc = "effective_from_utc"
        case effectiveUntilUtc = "effective_until_utc"
        case file
        case url
        case sha256
        case sha256Hex = "sha256_hex"
        case bytes
        case sizeBytes = "size_bytes"
        case minZoom = "min_zoom"
        case maxZoom = "max_zoom"
        case bounds
        case cid
        case ipfsCid = "ipfs_cid"
        case mirrorUrls = "mirror_urls"
        case title
        case states
        case coverage
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.authority = try c.decode(String.self, forKey: .authority)
        if let v = try c.decodeIfPresent(String.self, forKey: .airac) {
            self.airac = v
        } else {
            self.airac = try c.decode(String.self, forKey: .airacCode)
        }
        if let v = try c.decodeIfPresent(String.self, forKey: .effectiveOn) {
            self.effectiveOn = v
        } else {
            self.effectiveOn = try c.decode(String.self, forKey: .effectiveDate)
        }
        if let v = try c.decodeIfPresent(String.self, forKey: .nextEffectiveOn) {
            self.nextEffectiveOn = v
        } else {
            self.nextEffectiveOn = try c.decode(String.self, forKey: .expiresDate)
        }
        self.effectiveFromUtc = try c.decodeIfPresent(String.self, forKey: .effectiveFromUtc)
        self.effectiveUntilUtc = try c.decodeIfPresent(String.self, forKey: .effectiveUntilUtc)
        self.file = try c.decodeIfPresent(String.self, forKey: .file)
        self.url = try c.decode(String.self, forKey: .url)
        if let v = try c.decodeIfPresent(String.self, forKey: .sha256) {
            self.sha256 = v
        } else {
            self.sha256 = try c.decode(String.self, forKey: .sha256Hex)
        }
        if let v = try c.decodeIfPresent(Int64.self, forKey: .bytes) {
            self.bytes = v
        } else {
            self.bytes = try c.decode(Int64.self, forKey: .sizeBytes)
        }
        self.minZoom = try c.decodeIfPresent(Int.self, forKey: .minZoom)
        self.maxZoom = try c.decodeIfPresent(Int.self, forKey: .maxZoom)
        self.bounds = try c.decodeIfPresent([Double].self, forKey: .bounds)
        if let primaryCid = try c.decodeIfPresent(String.self, forKey: .cid), !primaryCid.isEmpty {
            self.cid = primaryCid
        } else {
            self.cid = try c.decodeIfPresent(String.self, forKey: .ipfsCid)
        }
        self.mirrorUrls = try c.decodeIfPresent([String].self, forKey: .mirrorUrls)
        self.title = try c.decodeIfPresent(String.self, forKey: .title)
        self.states = try c.decodeIfPresent([String].self, forKey: .states)
        self.coverage = try c.decodeIfPresent([[Double]].self, forKey: .coverage)
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(authority, forKey: .authority)
        try c.encode(airac, forKey: .airac)
        try c.encode(effectiveOn, forKey: .effectiveOn)
        try c.encode(nextEffectiveOn, forKey: .nextEffectiveOn)
        try c.encodeIfPresent(effectiveFromUtc, forKey: .effectiveFromUtc)
        try c.encodeIfPresent(effectiveUntilUtc, forKey: .effectiveUntilUtc)
        try c.encodeIfPresent(file, forKey: .file)
        try c.encode(url, forKey: .url)
        try c.encode(sha256, forKey: .sha256)
        try c.encode(bytes, forKey: .bytes)
        try c.encodeIfPresent(minZoom, forKey: .minZoom)
        try c.encodeIfPresent(maxZoom, forKey: .maxZoom)
        try c.encodeIfPresent(bounds, forKey: .bounds)
        try c.encodeIfPresent(cid, forKey: .cid)
        try c.encodeIfPresent(mirrorUrls, forKey: .mirrorUrls)
        try c.encodeIfPresent(title, forKey: .title)
        try c.encodeIfPresent(states, forKey: .states)
        try c.encodeIfPresent(coverage, forKey: .coverage)
    }
}

/// Offline aeronautical chart, 3D airspace, and NASR navdata store with SHA-256 verification,
/// `current` + `prefetch` (`upcoming`) cycle slots, pruning, and strict expiration invalidation.
@MainActor
@Observable
public final class AeroDataPackStore {
    public static let defaultPrimaryManifestUrl = URL(
        string: "https://github.com/SokolySystems/Flightbag/releases/download/flightbag-manifest/manifest.json"
    )
    public static let defaultFallbackManifestUrl = URL(
        string: "https://sokolysystems.github.io/Flightbag/manifest.json"
    )
    /// Complete 8-authority schema-v2 AIRAC + 56-day chart manifest pinned on `claw` Kubo IPFS.
    public static let defaultIpfsManifestCid = "bafkreih6bfkfe3s4nqbyenuggl7xgljpgtvyjkjy4abbtia2yh2jqp2aca"
    /// Public gateways only, so a device anywhere downloads straight from IPFS with no gateway of
    /// the operator's own. Filebase pins every file the product names point at and resolves their
    /// IPNS names; the public ones fall back for anything it lacks. A private gateway is used only
    /// when the user picks it (`customIpfsGatewayBaseUrl`).
    public static let defaultIpfsGatewayBaseUrls: [String] = [
        "https://ipfs.filebase.io/ipfs",
        "https://dweb.link/ipfs",
        "https://ipfs.io/ipfs",
    ]
    private static let customIpfsGatewayDefaultsKey = "flightdeck.aeroData.customIpfsGateway"

    /// Installed offline packs across bundled seeds and downloaded cycles.
    public private(set) var installedPacks: [InstalledAeroPack] = []
    @ObservationIgnored private var airspaceDatumsByDigest: [String: Bool] = [:]
    /// Authorities explicitly evicted/disabled locally by the user for testing or storage management.
    public private(set) var disabledSeedAuthorities: Set<AeroDataAuthority> = []
    /// Optional deterministic UTC clock override (`nil` = live system UTC `Date()`).
    public var referenceUtcOverride: Date?
    /// Current manifest sync status.
    public private(set) var syncState: AeroDataSyncState = .idle
    /// Monotonic counter incremented whenever pack installation, eviction, or clock override changes.
    public private(set) var storeRevision: UInt64 = 1
    /// Published cycle catalog discovered from the remote manifest for each authority (current & upcoming cycles).
    public private(set) var availableRemoteEntries: [AeroDataAuthority: [RemoteAeroManifestEntry]] = [:]
    /// Timestamp of the last successful remote manifest catalog inspection.
    public private(set) var lastCatalogCheckUtc: Date?
    /// Changes whenever a Sectional sheet is installed or removed, so the map redraws its set.
    public internal(set) var sectionalSheetRevision: UInt64 = 0
    /// Changes whenever a d-TPP volume is installed or removed, so plate lookups refresh.
    public internal(set) var dtppVolumeRevision: UInt64 = 0
    /// Members of each chart set in effect now, as the manifest lists them.
    public internal(set) var listedChartSetMembers: [ChartSet: [ChartSheets.Sheet]] = [:]
    /// Members of each chart set's next edition, listed ahead of its effective date.
    public internal(set) var upcomingChartSetMembers: [ChartSet: [ChartSheets.Sheet]] = [:]
    /// Changes whenever a member of a set is installed or removed.
    public internal(set) var chartSetRevisions: [ChartSet: UInt64] = [:]
    /// What the user keeps on the device; each subscribed item is kept current.
    public let subscriptions: AeroSubscriptions
    /// Per-item download progress for the Downloads screens.
    public let activity = AeroDownloadActivity()
    /// The running sheet download queue, so it can be cancelled.
    @ObservationIgnored var sheetQueueTask: Task<Void, Never>?
    /// Members added to the queue since it was last empty, in order.
    @ObservationIgnored var sheetQueuePending: [ChartSheets.Sheet] = []
    /// The running product download queue; product syncs run one after another.
    @ObservationIgnored var productQueueTask: Task<Void, Never>?
    /// Authorities currently pending or transferring in the product queue.
    @ObservationIgnored var productQueuePending: [AeroDataAuthority] = []
    /// Plate providers beyond the FAA d-TPP, such as a linked Jeppesen account, in no particular
    /// order; ``ChartProviderRegistry`` decides which are used and in what order.
    public var additionalPlateSources: [any PlateSource] = []
    /// Opened plate packs by path, so each catalog is decoded once.
    @ObservationIgnored var plateArchiveCache: [String: DtppPlateArchive] = [:]
    /// Optional user-configured IPFS HTTP gateway base (for example `"http://192.0.2.10:8080/ipfs"`).
    public var customIpfsGatewayBaseUrl: String {
        didSet {
            let trimmed = Self.normalizeGatewayBaseUrl(customIpfsGatewayBaseUrl)
            if trimmed != customIpfsGatewayBaseUrl {
                customIpfsGatewayBaseUrl = trimmed
                return
            }
            if trimmed.isEmpty {
                UserDefaults.standard.removeObject(forKey: Self.customIpfsGatewayDefaultsKey)
            } else {
                UserDefaults.standard.set(trimmed, forKey: Self.customIpfsGatewayDefaultsKey)
            }
            storeRevision &+= 1
        }
    }

    @ObservationIgnored private let storeRootDirectory: URL
    var fplSubdirectoryPath: String {
        storeRootDirectory.appendingPathComponent("fpl", isDirectory: true).path
    }
    @ObservationIgnored private let indexFileUrl: URL
    @ObservationIgnored private var didAttemptLaunchSync: Bool = false

    public init(
        storeDirectory: URL? = nil,
        resourceDirectoryOverride: URL? = nil,
        subscriptionDefaults: UserDefaults = .standard
    ) {
        let root: URL
        if let storeDirectory {
            root = storeDirectory
        } else {
            let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
                ?? URL(fileURLWithPath: NSTemporaryDirectory())
            root = appSupport.appendingPathComponent("AeroDataStore", isDirectory: true)
        }
        try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        AeroChartTileProxy.markExcludedFromBackup(root)
        self.storeRootDirectory = root
        self.indexFileUrl = root.appendingPathComponent("store_index.json")
        self.customIpfsGatewayBaseUrl = Self.normalizeGatewayBaseUrl(
            UserDefaults.standard.string(forKey: Self.customIpfsGatewayDefaultsKey) ?? ""
        )
        self.subscriptions = AeroSubscriptions(defaults: subscriptionDefaults)

        var loaded: [InstalledAeroPack] = Self.discoverBundledSeedPacks(resourceDirectoryOverride: resourceDirectoryOverride)
        let index = Self.readableIndex(at: indexFileUrl)
        let persisted = (index ?? []).map { Self.relocated($0, into: root) }
        if index != nil {
            Self.removeUnreferencedPackFiles(in: root, referenced: persisted)
        }
        for pack in persisted where FileManager.default.fileExists(atPath: pack.filePath) {
            if pack.authority.isPmtilesArchive && pack.isFullArchive && PmtilesArchiveReader(filePath: pack.filePath) == nil {
                continue
            }
            if !loaded.contains(where: { $0.id == pack.id && $0.filePath == pack.filePath }) {
                loaded.append(pack)
            }
        }
        self.installedPacks = loaded
        _ = pruneExpiredCycles()
        seedSubscriptionsIfNeeded()
    }

    /// Ordered, deduplicated IPFS gateway base URLs (custom user override first, then the public defaults).
    public var activeIpfsGatewayBaseUrls: [String] {
        var bases: [String] = []
        let custom = Self.normalizeGatewayBaseUrl(customIpfsGatewayBaseUrl)
        if !custom.isEmpty {
            bases.append(custom)
        }
        for fallback in Self.defaultIpfsGatewayBaseUrls {
            let norm = Self.normalizeGatewayBaseUrl(fallback)
            if !norm.isEmpty && !bases.contains(norm) {
                bases.append(norm)
            }
        }
        return bases
    }

    private static func normalizeGatewayBaseUrl(_ raw: String) -> String {
        var trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        while trimmed.hasSuffix("/") {
            trimmed.removeLast()
        }
        return trimmed
    }

    /// Effective UTC reference timestamp (`referenceUtcOverride ?? Date()`).
    public var effectiveReferenceUtc: Date {
        referenceUtcOverride ?? Date()
    }

    /// Sets or clears a deterministic UTC clock override for cycle-expiration verification.
    public func setReferenceUtcOverride(_ overrideUtc: Date?) {
        referenceUtcOverride = overrideUtc
        AeroChartTileProxy.shared.setReferenceUtcOverride(overrideUtc)
        syncChartTileProxy()
        storeRevision &+= 1
    }

    private func syncChartTileProxy() {
        AeroChartTileProxy.shared.configureActivePacks(resolvedPackSet(), referenceUtcOverride: referenceUtcOverride)
    }

    private func preservesAirspaceDatums(_ pack: InstalledAeroPack) -> Bool {
        if let known = airspaceDatumsByDigest[pack.sha256Hex] { return known }
        let supported = PmtilesArchiveReader.preservesAirspaceDatums(atPath: pack.filePath)
        if !pack.sha256Hex.isEmpty { airspaceDatumsByDigest[pack.sha256Hex] = supported }
        return supported
    }

    /// Evaluates strict offline availability and AIRAC / FAA cycle validity for `authority` at `utc`.
    public func validity(for authority: AeroDataAuthority, at utc: Date? = nil) -> AeroPackValidity {
        let refUtc = utc ?? effectiveReferenceUtc
        let candidates = installedPacks.filter { pack in
            guard pack.authority == authority else { return false }
            if pack.isBundledSeed && disabledSeedAuthorities.contains(authority) {
                return false
            }
            return FileManager.default.fileExists(atPath: pack.filePath)
                && (authority != .faaNasrAirspace || preservesAirspaceDatums(pack))
        }

        guard !candidates.isEmpty else {
            return .notDownloaded
        }

        let activeMatches = candidates
            .filter { $0.isEffective(at: refUtc) }
            .sorted { a, b in
                if a.effectiveFromUtc != b.effectiveFromUtc {
                    return a.effectiveFromUtc > b.effectiveFromUtc
                }
                if a.isFullArchive != b.isFullArchive {
                    return a.isFullArchive
                }
                if authority == .faaNasrWaypoints {
                    let aComm = Self.hasFbcomm01Trailer(atPath: a.filePath)
                    let bComm = Self.hasFbcomm01Trailer(atPath: b.filePath)
                    if aComm != bComm {
                        return aComm
                    }
                }
                if a.isBundledSeed != b.isBundledSeed {
                    return !a.isBundledSeed
                }
                return a.filePath < b.filePath
            }

        let futureMatches = candidates
            .filter { $0.effectiveFromUtc > refUtc }
            .sorted { $0.effectiveFromUtc < $1.effectiveFromUtc }

        if let current = activeMatches.first {
            let remaining = max(current.effectiveUntilUtc.timeIntervalSince(refUtc), 0.0)
            return .valid(
                pack: current,
                remainingSeconds: remaining,
                hasPrefetchNext: !futureMatches.isEmpty
            )
        }

        let expiredMatches = candidates
            .filter { refUtc >= $0.effectiveUntilUtc }
            .sorted { $0.effectiveUntilUtc > $1.effectiveUntilUtc }

        if let latestExpired = expiredMatches.first {
            let age = max(refUtc.timeIntervalSince(latestExpired.effectiveUntilUtc), 0.0)
            return .expiredInvalid(lastPack: latestExpired, expiredSecondsAgo: age)
        }

        if let earliestFuture = futureMatches.first {
            let untilStart = max(earliestFuture.effectiveFromUtc.timeIntervalSince(refUtc), 0.0)
            return .notYetEffective(nextPack: earliestFuture, startsInSeconds: untilStart)
        }

        return .notDownloaded
    }

    /// Returns the prefetched upcoming (`effectiveFromUtc > refUtc`) full archive pack for `authority`, if present.
    public func prefetchedUpcomingPack(for authority: AeroDataAuthority, at utc: Date? = nil) -> InstalledAeroPack? {
        let refUtc = utc ?? effectiveReferenceUtc
        return installedPacks
            .filter { pack in
                pack.authority == authority
                    && pack.isFullArchive
                    && pack.effectiveFromUtc > refUtc
                    && !(pack.isBundledSeed && disabledSeedAuthorities.contains(authority))
                    && FileManager.default.fileExists(atPath: pack.filePath)
                    && (authority != .faaNasrAirspace || preservesAirspaceDatums(pack))
            }
            .sorted { $0.effectiveFromUtc < $1.effectiveFromUtc }
            .first
    }

    /// Returns remote manifest entries known for `authority` (sorted newest effective date first).
    public func availableCycles(for authority: AeroDataAuthority) -> [RemoteAeroManifestEntry] {
        availableRemoteEntries[authority] ?? []
    }

    /// Resolves the active valid pack set at `utc` (`nil` for any expired, pending, or missing authority).
    public func resolvedPackSet(at utc: Date? = nil) -> ResolvedAeroPackSet {
        let refUtc = utc ?? effectiveReferenceUtc
        return ResolvedAeroPackSet(
            airspace: validity(for: .faaNasrAirspace, at: refUtc).activePack,
            waypoints: validity(for: .faaNasrWaypoints, at: refUtc).activePack,
            airportSurface: validity(for: .faaAirportSurface, at: refUtc).activePack,
            cifpProcedures: validity(for: .faaCifp, at: refUtc).activePack,
            dtppPlates: validity(for: .faaDtpp, at: refUtc).activePack,
            vfrSectional: validity(for: .faaVfrSectional, at: refUtc).activePack,
            vfrTerminal: validity(for: .faaVfrTerminal, at: refUtc).activePack,
            ifrLow: validity(for: .faaIfrLow, at: refUtc).activePack,
            ifrHigh: validity(for: .faaIfrHigh, at: refUtc).activePack
        )
    }

    /// Worst-case health summary across all installed offline authorities (`28d` NASR/CIFP + `56d` VFR/IFR charts).
    public func overallHealthSummary(at utc: Date? = nil) -> (label: String, hasExpired: Bool) {
        let refUtc = utc ?? effectiveReferenceUtc
        var expiredCodes: [String] = []
        var activeCode: String?

        for auth in AeroDataAuthority.allCases {
            switch validity(for: auth, at: refUtc) {
            case .valid(let pack, _, _):
                if activeCode == nil || auth == .faaNasrAirspace || auth == .faaCifp {
                    activeCode = pack.airacCode
                }
            case .expiredInvalid(let lastPack, _):
                if !expiredCodes.contains(lastPack.airacCode) {
                    expiredCodes.append(lastPack.airacCode)
                }
            case .notYetEffective, .notDownloaded:
                break
            }
        }

        for set in [ChartSet.sectional, .dtppVolumes] {
            let summary = chartSetInstallSummary(for: set, at: refUtc)
            if summary.expiredCount > 0 {
                let expiredAirac = summary.latestExpiredUntilUtc.map { AiracCycleGrid.airacCode(at: $0.addingTimeInterval(-3600)) } ?? "CHARTSET"
                if !expiredCodes.contains(expiredAirac) {
                    expiredCodes.append(expiredAirac)
                }
            }
            if activeCode == nil, summary.validCount > 0, let from = summary.activeEffectiveFromUtc {
                activeCode = AiracCycleGrid.airacCode(at: from)
            }
        }

        if !expiredCodes.isEmpty {
            return ("EXPIRED · INVALID", true)
        }
        let resolvedCode = activeCode ?? AiracCycleGrid.airacCode(at: refUtc)
        return ("AIRAC \(resolvedCode) · VALID", false)
    }

    /// Toggles whether a bundled seed pack is active or locally offloaded, or deletes a downloaded pack.
    public func removeOrOffloadPack(for authority: AeroDataAuthority) {
        let downloaded = installedPacks.filter { $0.authority == authority && !$0.isBundledSeed }
        for pack in downloaded {
            try? FileManager.default.removeItem(atPath: pack.filePath)
        }
        installedPacks.removeAll { $0.authority == authority && !$0.isBundledSeed }
        if installedPacks.contains(where: { $0.authority == authority && $0.isBundledSeed }) {
            disabledSeedAuthorities.insert(authority)
        }
        persistDownloadedPacks()
        syncChartTileProxy()
        storeRevision &+= 1
    }

    /// Restores a bundled seed pack that was previously offloaded in-session.
    public func restoreBundledSeedIfPresent(for authority: AeroDataAuthority) {
        disabledSeedAuthorities.remove(authority)
        syncChartTileProxy()
        storeRevision &+= 1
    }

    public func canRestoreBundledSeed(for authority: AeroDataAuthority) -> Bool {
        disabledSeedAuthorities.contains(authority)
            && installedPacks.contains(where: { $0.authority == authority && $0.isBundledSeed })
    }

    /// Prunes expired non-bundled cycle files from `Application Support/AeroDataStore` (`v99n62` `prune_authority`).
    @discardableResult
    public func pruneExpiredCycles(at utc: Date? = nil) -> Int {
        let refUtc = utc ?? effectiveReferenceUtc
        var removedCount = 0
        var retained: [InstalledAeroPack] = []
        for pack in installedPacks {
            if !pack.isBundledSeed && refUtc >= pack.effectiveUntilUtc {
                try? FileManager.default.removeItem(atPath: pack.filePath)
                removedCount += 1
            } else {
                retained.append(pack)
            }
        }
        if removedCount > 0 {
            installedPacks = retained
            persistDownloadedPacks()
            storeRevision &+= 1
        }
        var activeDates: [AeroDataAuthority: Set<String>] = [:]
        for pack in retained where refUtc < pack.effectiveUntilUtc {
            activeDates[pack.authority, default: []].insert(pack.effectiveDate)
        }
        AeroChartTileProxy.shared.pruneExpiredCaches(activeDatesByAuthority: activeDates)
        syncChartTileProxy()
        return removedCount
    }

    /// Triggers a single-authority manifest sync (e.g. from a per-pack `Download` button).
    public func syncAuthority(_ authority: AeroDataAuthority) async {
        await syncFromManifest(onlyAuthorities: [authority])
    }

    /// Fetches the remote publishing manifest (without downloading cycle blobs) to update `availableRemoteEntries`.
    public func refreshRemoteCatalog(
        primaryUrl: URL? = AeroDataPackStore.defaultPrimaryManifestUrl,
        fallbackUrl: URL? = AeroDataPackStore.defaultFallbackManifestUrl
    ) async {
        _ = await fetchRemoteManifestCatalog(primaryUrl: primaryUrl, fallbackUrl: fallbackUrl)
    }

    /// Downloads a verified offline region of FAA 56-day chart tiles (`VFR Sectional`, `VFR TAC`,
    /// `IFR Low`, or `IFR High`) bound to the current cycle's exact `09:01Z` expiry window.
    public func downloadOfflineChartRegion(
        for authority: AeroDataAuthority,
        centerLat: Double,
        centerLon: Double,
        halfSpanDeg: Double = 1.5,
        zooms: [Int]? = nil
    ) async {
        let targetZooms: [Int]
        switch authority {
        case .faaVfrSectional:
            targetZooms = zooms ?? [7, 8, 9, 10, 11, 12]
        case .faaVfrTerminal:
            targetZooms = zooms ?? [10, 11, 12]
        case .faaIfrLow:
            targetZooms = zooms ?? [7, 8, 9, 10, 11]
        case .faaIfrHigh:
            targetZooms = zooms ?? [5, 6, 7, 8, 9]
        case .faaNasrAirspace, .faaNasrWaypoints, .faaAirportSurface, .faaCifp, .faaDtpp:
            syncState = .failed(message: "\(authority.title) requires AIRAC manifest archive download.")
            return
        }

        let cycle = AiracCycleGrid.current56DayChartCycle(at: effectiveReferenceUtc)
        let hasActiveFullArchive = installedPacks.contains { pack in
            pack.authority == authority
                && pack.effectiveDate == cycle.effectiveDate
                && pack.isFullArchive
                && !(pack.isBundledSeed && disabledSeedAuthorities.contains(authority))
                && FileManager.default.fileExists(atPath: pack.filePath)
        }

        var createdSentinelPack: InstalledAeroPack?
        var createdSentinelUrl: URL?
        if !hasActiveFullArchive {
            let cycleDir = storeRootDirectory
                .appendingPathComponent(authority.rawValue, isDirectory: true)
                .appendingPathComponent(cycle.effectiveDate, isDirectory: true)
            do {
                try FileManager.default.createDirectory(at: cycleDir, withIntermediateDirectories: true)
                AeroChartTileProxy.markExcludedFromBackup(cycleDir)
            } catch {
                syncState = .failed(message: "Unable to create offline cache directory: \(error.localizedDescription)")
                return
            }

            let sentinelUrl = cycleDir.appendingPathComponent("offline_tile_cache.json")
            let meta: [String: Any] = [
                "authority": authority.rawValue,
                "airac": cycle.airacCode,
                "effective_date": cycle.effectiveDate,
                "expires_date": cycle.expiresDate,
                "bounds": [-180.0, 16.63, -63.28, 71.97],
            ]
            guard let metaData = try? JSONSerialization.data(withJSONObject: meta, options: [.sortedKeys]) else {
                syncState = .failed(message: "Failed to encode offline chart pack metadata.")
                return
            }
            try? metaData.write(to: sentinelUrl, options: .atomic)
            AeroChartTileProxy.markExcludedFromBackup(sentinelUrl)
            let sha = (try? Self.computeFileSha256Hex(at: sentinelUrl)) ?? ""

            let pack = InstalledAeroPack(
                authority: authority,
                airacCode: cycle.airacCode,
                effectiveDate: cycle.effectiveDate,
                expiresDate: cycle.expiresDate,
                effectiveFromUtc: cycle.effectiveFromUtc,
                effectiveUntilUtc: cycle.effectiveUntilUtc,
                sha256Hex: sha,
                sizeBytes: Int64(metaData.count),
                minZoom: targetZooms.min() ?? 5,
                maxZoom: targetZooms.max() ?? 12,
                bounds: [-180.0, 16.63, -63.28, 71.97],
                filePath: sentinelUrl.path,
                isBundledSeed: false
            )
            installedPacks.removeAll { $0.id == pack.id && !$0.isBundledSeed && $0.isOfflineTileCacheSentinel }
            installedPacks.append(pack)
            disabledSeedAuthorities.remove(authority)
            createdSentinelPack = pack
            createdSentinelUrl = sentinelUrl
        }

        AeroChartTileProxy.shared.startIfNeeded()
        syncChartTileProxy()

        syncState = .downloading(authority: authority, fraction: 0.05)
        let res = await AeroChartTileProxy.shared.precacheRegion(
            authority: authority,
            effectiveDate: cycle.effectiveDate,
            minLat: centerLat - halfSpanDeg,
            maxLat: centerLat + halfSpanDeg,
            minLon: centerLon - halfSpanDeg,
            maxLon: centerLon + halfSpanDeg,
            zooms: targetZooms
        ) { [weak self] done, total in
            let frac = min(max(Double(done) / Double(max(total, 1)), 0.05), 0.98)
            Task { @MainActor [weak self] in
                self?.syncState = .downloading(authority: authority, fraction: frac)
            }
        }

        if let sentinelPack = createdSentinelPack {
            let stats = AeroChartTileProxy.shared.cacheStats(for: authority)
            if let idx = installedPacks.firstIndex(where: { $0.id == sentinelPack.id && !$0.isBundledSeed && $0.isOfflineTileCacheSentinel }) {
                installedPacks[idx].sizeBytes = max(stats.totalBytes, sentinelPack.sizeBytes)
            }
            if res.downloaded == 0 && res.skippedExisting == 0 && res.failed > 0 {
                installedPacks.removeAll { $0.id == sentinelPack.id && !$0.isBundledSeed && $0.isOfflineTileCacheSentinel }
                if let createdSentinelUrl {
                    try? FileManager.default.removeItem(at: createdSentinelUrl)
                }
                persistDownloadedPacks()
                syncChartTileProxy()
                storeRevision &+= 1
                syncState = .failed(message: "\(authority.title): Offline chart tile download failed (\(res.failed) tiles).")
                return
            }
        }

        persistDownloadedPacks()
        syncChartTileProxy()
        storeRevision &+= 1
        if hasActiveFullArchive && res.downloaded == 0 && res.skippedExisting == 0 && res.failed > 0 {
            syncState = .failed(message: "\(authority.title): Regional tile fill failed (\(res.failed) tiles); offline PMTiles archive remains active.")
        } else {
            syncState = .synced(
                summary: "\(authority.title) cached +\(res.downloaded) tiles (\(res.skippedExisting) existing) for cycle \(cycle.effectiveDate).",
                checkedAtUtc: Date()
            )
        }
    }

    /// Once per app launch, quietly brings every subscription up to date: products missing,
    /// expired, or expiring within 7 days, and subscribed Sectional sheets of the current and the
    /// next edition.
    public func syncIfNeededInBackground() async {
        guard !didAttemptLaunchSync else { return }
        didAttemptLaunchSync = true
        await refreshRemoteCatalog()
        startSheetQueue(for: subscribedSheetsMissing())
        let refUtc = effectiveReferenceUtc
        let subscribed = subscriptions.products
        let needsSync = subscribed.contains { auth in
            switch validity(for: auth, at: refUtc) {
            case .expiredInvalid, .notDownloaded:
                return true
            case .valid(let pack, let remaining, let hasPrefetchNext):
                // A published next edition is fetched as soon as it is listed, not days before.
                let nextListed = availableCycles(for: auth).contains { $0.effectiveOn > pack.effectiveDate }
                return remaining < 7.0 * 86_400.0 || (!hasPrefetchNext && nextListed)
            case .notYetEffective:
                return false
            }
        }
        guard needsSync else { return }
        await syncFromManifest(onlyAuthorities: subscribed)
    }

    private func fetchRemoteManifestCatalog(
        primaryUrl: URL?,
        fallbackUrl: URL?
    ) async -> (entries: [RemoteAeroManifestEntry], error: String?) {
        var candidateUrls = [primaryUrl, fallbackUrl].compactMap { $0 }
        for base in activeIpfsGatewayBaseUrls {
            if let ipfsManifest = URL(string: "\(base)/\(Self.defaultIpfsManifestCid)"),
               !candidateUrls.contains(ipfsManifest) {
                candidateUrls.append(ipfsManifest)
            }
        }
        guard !candidateUrls.isEmpty else {
            return ([], "No manifest URL configured.")
        }

        var mergedEntries: [RemoteAeroManifestEntry] = []
        var lastError: String = "Manifest unreachable"
        var ipnsNames = Self.productIpnsNames

        // Fetch primary/fallback AND first reachable IPFS manifest so both 28d releases and 56d charts appear.
        var fetchedPrimary = false
        var fetchedIpfs = false
        for url in candidateUrls {
            let isIpfsUrl = url.path.contains("/ipfs/")
            if (isIpfsUrl && fetchedIpfs) || (!isIpfsUrl && fetchedPrimary) {
                continue
            }
            do {
                let isPrivateHost = Self.isLocalOrPrivateUrl(url)
                var req = URLRequest(
                    url: url,
                    cachePolicy: .reloadIgnoringLocalCacheData,
                    timeoutInterval: isPrivateHost ? 3.5 : 15.0
                )
                req.setValue("SokolyEFB/0.4 (AeroDataStore)", forHTTPHeaderField: "User-Agent")
                let (data, resp) = try await URLSession.shared.data(for: req)
                if let http = resp as? HTTPURLResponse {
                    if !(200...299).contains(http.statusCode) {
                        lastError = "HTTP \(http.statusCode) from \(url.host ?? url.absoluteString)"
                        continue
                    }
                    let mime = (http.mimeType ?? "").lowercased()
                    if mime.contains("html") {
                        lastError = "HTML gateway notice from \(url.host ?? url.absoluteString)"
                        continue
                    }
                }
                let decoded = Self.parseRemoteManifestEntries(data)
                ipnsNames.merge(Self.parseIpnsNames(data)) { _, published in published }
                if !decoded.isEmpty {
                    Self.mergeManifestEntries(&mergedEntries, incoming: decoded)
                    if isIpfsUrl { fetchedIpfs = true } else { fetchedPrimary = true }
                    if fetchedPrimary && fetchedIpfs { break }
                }
            } catch {
                lastError = error.localizedDescription
            }
        }

        let ipnsEntries = await fetchIpnsProductManifests(
            names: ipnsNames,
            gateways: activeIpfsGatewayBaseUrls,
            cacheDirectory: storeRootDirectory.appendingPathComponent("ipns-cache", isDirectory: true)
        )
        Self.mergeManifestEntries(&mergedEntries, incoming: ipnsEntries)

        if !mergedEntries.isEmpty {
            for set in ChartSet.all {
                listedChartSetMembers[set] = ChartSheets.sheets(in: mergedEntries, at: effectiveReferenceUtc, set: set)
                upcomingChartSetMembers[set] = ChartSheets.upcomingSheets(in: mergedEntries, at: effectiveReferenceUtc, set: set)
            }
            var grouped: [AeroDataAuthority: [RemoteAeroManifestEntry]] = [:]
            for entry in mergedEntries {
                guard let auth = AeroDataAuthority.fromManifestSlug(entry.authority, fileName: entry.file ?? entry.url) else {
                    continue
                }
                grouped[auth, default: []].append(entry)
            }
            for auth in grouped.keys {
                grouped[auth]?.sort { $0.effectiveOn > $1.effectiveOn }
            }
            availableRemoteEntries = grouped
            lastCatalogCheckUtc = Date()
            return (mergedEntries, nil)
        }
        return ([], lastError)
    }

    /// Polls the remote Flightbag / `v99n62` manifest + pinned IPFS manifest, downloads missing `current` + `prefetch`
    /// cycles, verifies `SHA-256` + archive headers before atomic installation, and prunes expired cycles.
    public func syncFromManifest(
        primaryUrl: URL? = AeroDataPackStore.defaultPrimaryManifestUrl,
        fallbackUrl: URL? = AeroDataPackStore.defaultFallbackManifestUrl,
        onlyAuthorities: Set<AeroDataAuthority>? = nil
    ) async {
        syncState = .checkingManifest
        let refUtc = effectiveReferenceUtc
        let (mergedEntries, fetchErr) = await fetchRemoteManifestCatalog(primaryUrl: primaryUrl, fallbackUrl: fallbackUrl)

        let targetAuthorities = AeroDataAuthority.allCases.filter { auth in
            onlyAuthorities?.contains(auth) ?? true
        }

        if Task.isCancelled {
            for auth in targetAuthorities {
                activity.cancelEntry(id: Self.productEntryId(auth))
                if activity.phase(of: .product(auth))?.isActive == true {
                    activity.phases[.product(auth)] = nil
                }
            }
            productQueuePending.removeAll { targetAuthorities.contains($0) }
            return
        }

        guard !mergedEntries.isEmpty else {
            let errText = "Offline / Manifest fetch failed: \(fetchErr ?? "Manifest unreachable")"
            syncState = .failed(message: errText)
            for auth in targetAuthorities {
                activity.finishEntry(id: Self.productEntryId(auth))
                if onlyAuthorities != nil {
                    activity.phases[.product(auth)] = .failed(errText)
                } else {
                    activity.phases[.product(auth)] = nil
                }
            }
            productQueuePending.removeAll { targetAuthorities.contains($0) }
            return
        }

        var downloadedCount = 0
        var verifiedExistingCount = 0
        var authorityErrors: [String] = []
        var missingRemoteAuthorities: [AeroDataAuthority] = []

        struct PlannedProductDownload {
            let authority: AeroDataAuthority
            let remote: RemoteAeroManifestEntry
            let effFrom: Date
            let effUntil: Date
            let entryId: String
        }

        var plansByAuthority: [(authority: AeroDataAuthority, remotes: [PlannedProductDownload])] = []
        for authority in targetAuthorities {
            activity.cancelEntry(id: Self.productEntryId(authority))
            let matching = mergedEntries.filter {
                AeroDataAuthority.fromManifestSlug($0.authority, fileName: $0.file ?? $0.url) == authority
            }
            guard !matching.isEmpty else {
                missingRemoteAuthorities.append(authority)
                if activity.phase(of: .product(authority)) == .queued {
                    activity.phases[.product(authority)] = nil
                }
                continue
            }

            let wanted = Self.selectCurrentAndPrefetch(entries: matching, at: refUtc)
            var pendingRemotes: [PlannedProductDownload] = []
            for remote in wanted {
                guard let effFrom = Self.resolveEffectiveFrom(remote),
                      let effUntil = Self.resolveEffectiveUntil(remote) else {
                    continue
                }
                if hasVerifiedInstalledPack(authority: authority, effectiveDate: remote.effectiveOn, sha256Hex: remote.sha256) {
                    verifiedExistingCount += 1
                    continue
                }
                let entryId = Self.productEntryId(authority, edition: remote.effectiveOn)
                pendingRemotes.append(
                    PlannedProductDownload(
                        authority: authority,
                        remote: remote,
                        effFrom: effFrom,
                        effUntil: effUntil,
                        entryId: entryId
                    )
                )
            }

            if pendingRemotes.isEmpty {
                if activity.phase(of: .product(authority))?.isActive == true {
                    activity.phases[.product(authority)] = nil
                }
            } else {
                activity.phases[.product(authority)] = .queued
                for planned in pendingRemotes {
                    activity.enqueueEntry(AeroDownloadQueueEntry(
                        id: planned.entryId,
                        item: .product(authority),
                        title: Self.productDisplayTitle(authority),
                        category: Self.productCategory(authority),
                        editionLabel: planned.effFrom > refUtc ? "Next \(planned.remote.effectiveOn)" : nil,
                        totalBytes: planned.remote.bytes,
                        phase: .queued
                    ))
                }
                plansByAuthority.append((authority: authority, remotes: pendingRemotes))
            }
        }

        for plan in plansByAuthority {
            let authority = plan.authority
            for (idx, itemPlan) in plan.remotes.enumerated() {
                if Task.isCancelled {
                    for rem in plansByAuthority.flatMap(\.remotes) {
                        activity.cancelEntry(id: rem.entryId)
                        if activity.phase(of: .product(rem.authority))?.isActive == true {
                            activity.phases[.product(rem.authority)] = nil
                        }
                    }
                    productQueuePending.removeAll { targetAuthorities.contains($0) }
                    activity.resetBatchIfIdle()
                    return
                }
                do {
                    syncState = .downloading(authority: authority, fraction: 0.02)
                    activity.phases[.product(authority)] = .downloading(0)
                    activity.updateEntryProgress(id: itemPlan.entryId, fraction: 0)
                    let installed = try await downloadAndVerifyPack(
                        remote: itemPlan.remote,
                        authority: authority,
                        effectiveFrom: itemPlan.effFrom,
                        effectiveUntil: itemPlan.effUntil,
                        entryId: itemPlan.entryId
                    )
                    installedPacks.removeAll {
                        !$0.isBundledSeed && (
                            $0.id == installed.id
                                || ($0.authority == authority && $0.effectiveDate == itemPlan.remote.effectiveOn && $0.isOfflineTileCacheSentinel)
                        )
                    }
                    installedPacks.append(installed)
                    disabledSeedAuthorities.remove(authority)
                    downloadedCount += 1
                    activity.phases[.product(authority)] = (idx + 1 < plan.remotes.count) ? .queued : nil
                    activity.finishEntry(id: itemPlan.entryId)
                } catch is CancellationError {
                    for rem in plansByAuthority.flatMap(\.remotes) {
                        activity.cancelEntry(id: rem.entryId)
                        if activity.phase(of: .product(rem.authority))?.isActive == true {
                            activity.phases[.product(rem.authority)] = nil
                        }
                    }
                    productQueuePending.removeAll { targetAuthorities.contains($0) }
                    activity.resetBatchIfIdle()
                    return
                } catch {
                    authorityErrors.append("\(authority.title): \(error.localizedDescription)")
                    activity.phases[.product(authority)] = .failed(error.localizedDescription)
                    activity.finishEntry(id: itemPlan.entryId)
                }
            }
        }

        productQueuePending.removeAll { targetAuthorities.contains($0) }
        activity.resetBatchIfIdle()

        let pruned = pruneExpiredCycles(at: refUtc)
        persistDownloadedPacks()
        syncChartTileProxy()
        storeRevision &+= 1
        if !authorityErrors.isEmpty && (downloadedCount == 0 && verifiedExistingCount == 0 || onlyAuthorities != nil) {
            syncState = .failed(message: authorityErrors.joined(separator: " | "))
        } else if !authorityErrors.isEmpty {
            syncState = .failed(
                message: "Downloaded \(downloadedCount), verified \(verifiedExistingCount); failed: \(authorityErrors.joined(separator: "; "))"
            )
        } else if let onlyAuthorities,
                  !onlyAuthorities.isEmpty,
                  downloadedCount == 0,
                  verifiedExistingCount == 0,
                  !missingRemoteAuthorities.isEmpty {
            let names = missingRemoteAuthorities.map(\.title).joined(separator: ", ")
            syncState = .failed(message: "\(names): No published package in remote manifest yet.")
        } else {
            syncState = .synced(
                summary: "Downloaded \(downloadedCount), verified \(verifiedExistingCount), pruned \(pruned).",
                checkedAtUtc: Date()
            )
        }
    }

    // MARK: - Internal Verification, Atomic Write & Seed Discovery

    static func mergeManifestEntries(
        _ base: inout [RemoteAeroManifestEntry],
        incoming: [RemoteAeroManifestEntry]
    ) {
        for item in incoming {
            let keyAuth = item.authority.lowercased()
            let keySha = item.sha256.lowercased()
            if let existingIdx = base.firstIndex(where: {
                $0.authority.lowercased() == keyAuth
                    && $0.effectiveOn == item.effectiveOn
                    && $0.sha256.lowercased() == keySha
            }) {
                // Prefer the entry carrying IPFS CID / mirror metadata.
                if (base[existingIdx].cid ?? "").isEmpty && !(item.cid ?? "").isEmpty {
                    base[existingIdx] = item
                }
            } else {
                base.append(item)
            }
        }
    }

    nonisolated static func isLocalOrPrivateUrl(_ url: URL) -> Bool {
        let host = (url.host ?? "").lowercased()
        if host.hasSuffix(".local") || host == "localhost" || host == "127.0.0.1" || host == "::1" { return true }
        if host.hasPrefix("192.168.") || host.hasPrefix("10.") || host.hasPrefix("100.") { return true }
        return false
    }

    private func hasVerifiedInstalledPack(
        authority: AeroDataAuthority,
        effectiveDate: String,
        sha256Hex: String
    ) -> Bool {
        installedPacks.contains { pack in
            guard pack.authority == authority,
                  pack.effectiveDate == effectiveDate,
                  pack.isFullArchive,
                  !(pack.isBundledSeed && disabledSeedAuthorities.contains(authority)),
                  pack.sha256Hex.caseInsensitiveCompare(sha256Hex) == .orderedSame,
                  FileManager.default.fileExists(atPath: pack.filePath) else {
                return false
            }
            if authority.isPmtilesArchive {
                return PmtilesArchiveReader(filePath: pack.filePath) != nil
                    && (authority != .faaNasrAirspace || preservesAirspaceDatums(pack))
            }
            return true
        }
    }

    func buildCandidateDownloadUrls(for remote: RemoteAeroManifestEntry) -> [URL] {
        var ordered: [URL] = []
        func appendUnique(_ url: URL?) {
            guard let url, !ordered.contains(url) else { return }
            ordered.append(url)
        }

        // A content address is fetched from IPFS first; the Release URL and mirrors are the
        // fallback. Every source is held to the manifest's SHA-256 alike.
        if let cid = remote.cid?.trimmingCharacters(in: .whitespacesAndNewlines), !cid.isEmpty {
            for base in activeIpfsGatewayBaseUrls {
                appendUnique(URL(string: "\(base)/\(cid)"))
            }
        }
        appendUnique(URL(string: remote.url))
        for rawMirror in remote.mirrorUrls ?? [] {
            appendUnique(URL(string: rawMirror))
        }
        return ordered
    }

    private func downloadAndVerifyPack(
        remote: RemoteAeroManifestEntry,
        authority: AeroDataAuthority,
        effectiveFrom: Date,
        effectiveUntil: Date,
        entryId: String? = nil
    ) async throws -> InstalledAeroPack {
        let urlsToTry = buildCandidateDownloadUrls(for: remote)
        guard !urlsToTry.isEmpty else {
            throw NSError(domain: "AeroDataStore", code: 1, userInfo: [NSLocalizedDescriptionKey: "Invalid blob URL"])
        }

        let cycleDir = storeRootDirectory
            .appendingPathComponent(authority.rawValue, isDirectory: true)
            .appendingPathComponent(remote.effectiveOn, isDirectory: true)
        try FileManager.default.createDirectory(at: cycleDir, withIntermediateDirectories: true)
        AeroChartTileProxy.markExcludedFromBackup(cycleDir)

        let destUrl = cycleDir.appendingPathComponent(authority.expectedFileName)
        let tmpUrl = cycleDir.appendingPathComponent("\(authority.expectedFileName).tmp")

        var lastErr: Error?
        for candidateUrl in urlsToTry {
            try Task.checkCancellation()
            do {
                let isPrivate = Self.isLocalOrPrivateUrl(candidateUrl)
                let config = URLSessionConfiguration.ephemeral
                config.timeoutIntervalForRequest = isPrivate ? 15.0 : 30.0
                config.timeoutIntervalForResource = 3600.0
                let tempDownloadedUrl = try await AeroPackStreamDownloader.download(
                    from: candidateUrl,
                    configuration: config,
                    expectedBytes: remote.bytes
                ) { [weak self] fraction in
                    Task { @MainActor [weak self] in
                        self?.syncState = .downloading(authority: authority, fraction: 0.02 + fraction * 0.84)
                        self?.activity.phases[.product(authority)] = .downloading(fraction)
                        if let entryId {
                            self?.activity.updateEntryProgress(id: entryId, fraction: fraction)
                        }
                    }
                }
                syncState = .downloading(authority: authority, fraction: 0.90)
                activity.phases[.product(authority)] = .verifying
                if let entryId {
                    activity.markEntryVerifying(id: entryId)
                }
                if FileManager.default.fileExists(atPath: tmpUrl.path) {
                    try FileManager.default.removeItem(at: tmpUrl)
                }
                try FileManager.default.moveItem(at: tempDownloadedUrl, to: tmpUrl)

                let expectsPmtiles = authority.isPmtilesArchive
                let (computedSha, validArchive) = try await Task.detached(priority: .utility) { () -> (String, Bool) in
                    let sha = try AeroDataPackStore.computeFileSha256Hex(at: tmpUrl)
                    let ok = expectsPmtiles ? (PmtilesArchiveReader(filePath: tmpUrl.path) != nil) : true
                    return (sha, ok)
                }.value

                guard computedSha.caseInsensitiveCompare(remote.sha256) == .orderedSame else {
                    try? FileManager.default.removeItem(at: tmpUrl)
                    throw NSError(
                        domain: "AeroDataStore",
                        code: 2,
                        userInfo: [
                            NSLocalizedDescriptionKey: "SHA-256 mismatch (expected \(remote.sha256.prefix(8))…, got \(computedSha.prefix(8))…)",
                        ]
                    )
                }
                guard validArchive else {
                    try? FileManager.default.removeItem(at: tmpUrl)
                    throw NSError(
                        domain: "AeroDataStore",
                        code: 4,
                        userInfo: [
                            NSLocalizedDescriptionKey: "Invalid PMTiles v3 header in downloaded \(authority.expectedFileName)",
                        ]
                    )
                }
                if authority == .faaNasrAirspace && !PmtilesArchiveReader.preservesAirspaceDatums(atPath: tmpUrl.path) {
                    try? FileManager.default.removeItem(at: tmpUrl)
                    throw NSError(
                        domain: "AeroDataStore",
                        code: 5,
                        userInfo: [NSLocalizedDescriptionKey: "The airspace archive lacks published NASR altitude references."]
                    )
                }
                syncState = .downloading(authority: authority, fraction: 0.98)

                if FileManager.default.fileExists(atPath: destUrl.path) {
                    try FileManager.default.removeItem(at: destUrl)
                }
                try FileManager.default.moveItem(at: tmpUrl, to: destUrl)
                AeroChartTileProxy.markExcludedFromBackup(destUrl)
                let sentinelUrl = cycleDir.appendingPathComponent("offline_tile_cache.json")
                if FileManager.default.fileExists(atPath: sentinelUrl.path) {
                    try? FileManager.default.removeItem(at: sentinelUrl)
                }

                let attrs = try? FileManager.default.attributesOfItem(atPath: destUrl.path)
                let diskSize = (attrs?[.size] as? NSNumber)?.int64Value ?? remote.bytes

                return InstalledAeroPack(
                    authority: authority,
                    airacCode: remote.airac,
                    effectiveDate: remote.effectiveOn,
                    expiresDate: remote.nextEffectiveOn,
                    effectiveFromUtc: effectiveFrom,
                    effectiveUntilUtc: effectiveUntil,
                    sha256Hex: computedSha,
                    sizeBytes: diskSize,
                    minZoom: remote.minZoom ?? 0,
                    maxZoom: remote.maxZoom ?? 12,
                    bounds: remote.bounds ?? [-180.0, -85.0, 180.0, 85.0],
                    filePath: destUrl.path,
                    isBundledSeed: false
                )
            } catch {
                if error is CancellationError || (error as? URLError)?.code == .cancelled || Task.isCancelled {
                    try? FileManager.default.removeItem(at: tmpUrl)
                    throw CancellationError()
                }
                lastErr = error
            }
        }
        throw lastErr ?? NSError(domain: "AeroDataStore", code: 3, userInfo: [NSLocalizedDescriptionKey: "Download failed"])
    }

    nonisolated public static func computeFileSha256Hex(at url: URL) throws -> String {
        let fd = Darwin.open(url.path, O_RDONLY)
        guard fd >= 0 else {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .ENOENT)
        }
        defer { Darwin.close(fd) }
        var hasher = SHA256()
        let chunkCapacity = 4 * 1024 * 1024
        var buffer = [UInt8](repeating: 0, count: chunkCapacity)
        while true {
            let bytesRead = buffer.withUnsafeMutableBytes { rawBuf -> Int in
                guard let base = rawBuf.baseAddress else { return -1 }
                return Darwin.read(fd, base, chunkCapacity)
            }
            if bytesRead > 0 {
                buffer.withUnsafeBytes { rawBuf in
                    let slice = UnsafeRawBufferPointer(start: rawBuf.baseAddress, count: bytesRead)
                    hasher.update(bufferPointer: slice)
                }
            } else if bytesRead == 0 {
                break
            } else if errno == EINTR {
                continue
            } else {
                throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
            }
        }
        let digest = hasher.finalize()
        return digest.map { String(format: "%02x", $0) }.joined()
    }

    nonisolated static func hasFbcomm01Trailer(atPath path: String) -> Bool {
        guard let handle = FileHandle(forReadingAtPath: path) else { return false }
        defer { try? handle.close() }
        guard let endOffset = try? handle.seekToEnd(), endOffset >= 16 else { return false }
        try? handle.seek(toOffset: endOffset - 8)
        let tail = (try? handle.read(upToCount: 8)) ?? Data()
        return tail == Data("FBCOMM01".utf8)
    }

    private func persistDownloadedPacks() {
        let nonSeed = installedPacks.filter { !$0.isBundledSeed }
        do {
            try FileManager.default.createDirectory(at: storeRootDirectory, withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.dateEncodingStrategy = .iso8601
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            let data = try encoder.encode(nonSeed)
            let tmp = indexFileUrl.appendingPathExtension("tmp")
            try data.write(to: tmp, options: .atomic)
            if FileManager.default.fileExists(atPath: indexFileUrl.path) {
                try FileManager.default.removeItem(at: indexFileUrl)
            }
            try FileManager.default.moveItem(at: tmp, to: indexFileUrl)
        } catch {
            // Keep in-memory state intact even if sandbox disk is read-only.
        }
    }

    /// Entries of a manifest (`{"entries": [...]}` or a bare array). Each entry decodes on its
    /// own, so one this build cannot read does not hide the rest.
    nonisolated public static func parseRemoteManifestEntries(_ data: Data) -> [RemoteAeroManifestEntry] {
        let root = try? JSONSerialization.jsonObject(with: data)
        let items = ((root as? [String: Any])?["entries"] as? [Any]) ?? (root as? [Any]) ?? []
        let decoder = JSONDecoder()
        return items.compactMap { item in
            guard let itemData = try? JSONSerialization.data(withJSONObject: item) else { return nil }
            return try? decoder.decode(RemoteAeroManifestEntry.self, from: itemData)
        }
    }

    private static func resolveEffectiveFrom(_ entry: RemoteAeroManifestEntry) -> Date? {
        if let utc = entry.effectiveFromUtc, let parsed = AiracCycleGrid.parseIso8601Utc(utc) {
            return parsed
        }
        return AiracCycleGrid.parseIso8601Utc(entry.effectiveOn)
    }

    private static func resolveEffectiveUntil(_ entry: RemoteAeroManifestEntry) -> Date? {
        if let utc = entry.effectiveUntilUtc, let parsed = AiracCycleGrid.parseIso8601Utc(utc) {
            return parsed
        }
        return AiracCycleGrid.parseIso8601Utc(entry.nextEffectiveOn)
    }

    private static func selectCurrentAndPrefetch(
        entries: [RemoteAeroManifestEntry],
        at refUtc: Date
    ) -> [RemoteAeroManifestEntry] {
        var selected: [RemoteAeroManifestEntry] = []
        let active = entries
            .filter { item in
                guard let s = resolveEffectiveFrom(item), let e = resolveEffectiveUntil(item) else { return false }
                return s <= refUtc && refUtc < e
            }
            .sorted { (resolveEffectiveFrom($0) ?? .distantPast) > (resolveEffectiveFrom($1) ?? .distantPast) }
        if let cur = active.first {
            selected.append(cur)
        }
        let upcoming = entries
            .filter { item in
                guard let s = resolveEffectiveFrom(item) else { return false }
                return s > refUtc
            }
            .sorted { (resolveEffectiveFrom($0) ?? .distantFuture) < (resolveEffectiveFrom($1) ?? .distantFuture) }
        if let next = upcoming.first {
            selected.append(next)
        }
        return selected
    }

    // MARK: - Bundled `Flightbag` Cycle Seed Loader

    /// Repository `target/ipad-bundle-resources` directory resolved relative to `#filePath` for unit tests across any worktree.
    nonisolated static var repoStagedResourcesDirectory: URL {
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<6 {
            u.deleteLastPathComponent()
        }
        return u.appendingPathComponent("target/ipad-bundle-resources", isDirectory: true)
    }

    private static func locateResourceUrl(
        name: String,
        ext: String,
        overrideDir: URL?
    ) -> URL? {
        if let dir = overrideDir {
            let candidate = dir.appendingPathComponent("\(name).\(ext)")
            if FileManager.default.fileExists(atPath: candidate.path) {
                return candidate
            }
        }
        if let bundled = Bundle.main.url(forResource: name, withExtension: ext) {
            return bundled
        }
        let devCandidate = repoStagedResourcesDirectory.appendingPathComponent("\(name).\(ext)")
        if FileManager.default.fileExists(atPath: devCandidate.path) {
            return devCandidate
        }
        return nil
    }

    private static func discoverBundledSeedPacks(resourceDirectoryOverride: URL?) -> [InstalledAeroPack] {
        var packs: [InstalledAeroPack] = []

        // 1. 28-day FAA NASR (`flightbag_nasr_manifest.json` -> `airspace.pmtiles` + `nasr_waypoints.bin`)
        if let nasrJsonUrl = locateResourceUrl(
            name: "flightbag_nasr_manifest",
            ext: "json",
            overrideDir: resourceDirectoryOverride
        ),
           let data = try? Data(contentsOf: nasrJsonUrl),
           let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let airac = obj["airac_code"] as? String,
           let effDate = obj["effective_date"] as? String,
           let expDate = obj["expires_date"] as? String,
           let fromStr = obj["effective_from_utc"] as? String,
           let untilStr = obj["effective_until_utc"] as? String,
           let effFrom = AiracCycleGrid.parseIso8601Utc(fromStr),
           let effUntil = AiracCycleGrid.parseIso8601Utc(untilStr) {
            if let airDict = obj["airspace_pmtiles"] as? [String: Any],
               let pmtilesUrl = locateResourceUrl(
                   name: "airspace",
                   ext: "pmtiles",
                   overrideDir: resourceDirectoryOverride
               ) {
                let sha = (airDict["sha256_hex"] as? String) ?? ""
                let bytes = (airDict["size_bytes"] as? NSNumber)?.int64Value ?? 0
                let minZ = (airDict["min_zoom"] as? Int) ?? 2
                let maxZ = (airDict["max_zoom"] as? Int) ?? 10
                let bounds = (airDict["bounds"] as? [Double]) ?? [-180.0, -14.58, 180.0, 82.0]
                packs.append(
                    InstalledAeroPack(
                        authority: .faaNasrAirspace,
                        airacCode: airac,
                        effectiveDate: effDate,
                        expiresDate: expDate,
                        effectiveFromUtc: effFrom,
                        effectiveUntilUtc: effUntil,
                        sha256Hex: sha,
                        sizeBytes: bytes,
                        minZoom: minZ,
                        maxZoom: maxZ,
                        bounds: bounds,
                        filePath: pmtilesUrl.path,
                        isBundledSeed: true
                    )
                )
            }

            if let wptUrl = locateResourceUrl(
                name: "nasr_waypoints",
                ext: "bin",
                overrideDir: resourceDirectoryOverride
            ) {
                let attrs = try? FileManager.default.attributesOfItem(atPath: wptUrl.path)
                let size = (attrs?[.size] as? NSNumber)?.int64Value ?? 0
                let upstreamSha = ((obj["upstream_nasr"] as? [String: Any])?["sha256_hex"] as? String) ?? ""
                packs.append(
                    InstalledAeroPack(
                        authority: .faaNasrWaypoints,
                        airacCode: airac,
                        effectiveDate: effDate,
                        expiresDate: expDate,
                        effectiveFromUtc: effFrom,
                        effectiveUntilUtc: effUntil,
                        sha256Hex: upstreamSha,
                        sizeBytes: size,
                        minZoom: 0,
                        maxZoom: 16,
                        bounds: [-180.0, -14.58, 180.0, 82.0],
                        filePath: wptUrl.path,
                        isBundledSeed: true
                    )
                )
            }
        }

        // 1b. 28-day FAA CIFP (`cifp_faa_cifp.json` -> `cifp_procedures.bin`)
        if let cifpJsonUrl = locateResourceUrl(
            name: "cifp_faa_cifp",
            ext: "json",
            overrideDir: resourceDirectoryOverride
        ),
           let cifpBinUrl = locateResourceUrl(
               name: "cifp_procedures",
               ext: "bin",
               overrideDir: resourceDirectoryOverride
           ),
           let data = try? Data(contentsOf: cifpJsonUrl),
           let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let airac = obj["airac_code"] as? String,
           let effDate = obj["effective_date"] as? String,
           let expDate = obj["expires_date"] as? String,
           let fromStr = obj["effective_from_utc"] as? String,
           let untilStr = obj["effective_until_utc"] as? String,
           let effFrom = AiracCycleGrid.parseIso8601Utc(fromStr),
           let effUntil = AiracCycleGrid.parseIso8601Utc(untilStr),
           let binDict = obj["cifp_binary"] as? [String: Any] {
            let sha = (binDict["sha256_hex"] as? String) ?? ""
            let bytes = (binDict["size_bytes"] as? NSNumber)?.int64Value ?? 0
            let bounds = (binDict["bounds"] as? [Double]) ?? [-180.0, -14.63, 180.0, 71.40]
            packs.append(
                InstalledAeroPack(
                    authority: .faaCifp,
                    airacCode: airac,
                    effectiveDate: effDate,
                    expiresDate: expDate,
                    effectiveFromUtc: effFrom,
                    effectiveUntilUtc: effUntil,
                    sha256Hex: sha,
                    sizeBytes: bytes,
                    minZoom: 0,
                    maxZoom: 16,
                    bounds: bounds,
                    filePath: cifpBinUrl.path,
                    isBundledSeed: true
                )
            )
        }

        // 1c. 28-day FAA d-TPP Terminal Procedure Plates (`dtpp_faa_dtpp.json` -> `dtpp_plates.bin`)
        if let dtppJsonUrl = locateResourceUrl(
            name: "dtpp_faa_dtpp",
            ext: "json",
            overrideDir: resourceDirectoryOverride
        ),
           let dtppBinUrl = locateResourceUrl(
               name: "dtpp_plates",
               ext: "bin",
               overrideDir: resourceDirectoryOverride
           ),
           let data = try? Data(contentsOf: dtppJsonUrl),
           let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let airac = obj["airac_code"] as? String,
           let effDate = obj["effective_date"] as? String,
           let expDate = obj["expires_date"] as? String,
           let fromStr = obj["effective_from_utc"] as? String,
           let untilStr = obj["effective_until_utc"] as? String,
           let effFrom = AiracCycleGrid.parseIso8601Utc(fromStr),
           let effUntil = AiracCycleGrid.parseIso8601Utc(untilStr),
           let binDict = obj["dtpp_binary"] as? [String: Any] {
            let sha = (binDict["sha256_hex"] as? String) ?? ""
            let bytes = (binDict["size_bytes"] as? NSNumber)?.int64Value ?? 0
            let bounds = (binDict["bounds"] as? [Double]) ?? [-179.9, 17.5, -64.0, 71.6]
            packs.append(
                InstalledAeroPack(
                    authority: .faaDtpp,
                    airacCode: airac,
                    effectiveDate: effDate,
                    expiresDate: expDate,
                    effectiveFromUtc: effFrom,
                    effectiveUntilUtc: effUntil,
                    sha256Hex: sha,
                    sizeBytes: bytes,
                    minZoom: 0,
                    maxZoom: 16,
                    bounds: bounds,
                    filePath: dtppBinUrl.path,
                    isBundledSeed: true
                )
            )
        }

        // 1d. 28-day FAA Airport Surface (`airport_surface_faa_airport_surface.json` -> `airport_surface.pmtiles`)
        if let surfJsonUrl = locateResourceUrl(
            name: "airport_surface_faa_airport_surface",
            ext: "json",
            overrideDir: resourceDirectoryOverride
        ),
           let surfPmUrl = locateResourceUrl(
               name: "airport_surface",
               ext: "pmtiles",
               overrideDir: resourceDirectoryOverride
           ),
           let data = try? Data(contentsOf: surfJsonUrl),
           let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let airac = obj["airac_code"] as? String,
           let effDate = obj["effective_date"] as? String,
           let expDate = obj["expires_date"] as? String,
           let fromStr = obj["effective_from_utc"] as? String,
           let untilStr = obj["effective_until_utc"] as? String,
           let effFrom = AiracCycleGrid.parseIso8601Utc(fromStr),
           let effUntil = AiracCycleGrid.parseIso8601Utc(untilStr),
           let surfDict = obj["airport_surface_pmtiles"] as? [String: Any] {
            let sha = (surfDict["sha256_hex"] as? String) ?? ""
            let bytes = (surfDict["size_bytes"] as? NSNumber)?.int64Value ?? 0
            let minZ = (surfDict["min_zoom"] as? Int) ?? 11
            let maxZ = (surfDict["max_zoom"] as? Int) ?? 15
            let bounds = (surfDict["bounds"] as? [Double]) ?? [-179.9, 17.5, -64.0, 71.6]
            packs.append(
                InstalledAeroPack(
                    authority: .faaAirportSurface,
                    airacCode: airac,
                    effectiveDate: effDate,
                    expiresDate: expDate,
                    effectiveFromUtc: effFrom,
                    effectiveUntilUtc: effUntil,
                    sha256Hex: sha,
                    sizeBytes: bytes,
                    minZoom: minZ,
                    maxZoom: maxZ,
                    bounds: bounds,
                    filePath: surfPmUrl.path,
                    isBundledSeed: true
                )
            )
        }

        // 2. 56-day FAA Visual & IFR Enroute Charts (`chart_faa_*.json` -> `*.pmtiles`)
        let chartSeeds: [(manifestName: String, pmtilesName: String, authority: AeroDataAuthority)] = [
            ("chart_faa_vfr_sectional", "vfr_sectional", .faaVfrSectional),
            ("chart_faa_vfr_terminal", "vfr_terminal", .faaVfrTerminal),
            ("chart_faa_ifr_low", "ifr_low", .faaIfrLow),
            ("chart_faa_ifr_high", "ifr_high", .faaIfrHigh),
        ]
        for seed in chartSeeds {
            guard let jsonUrl = locateResourceUrl(
                name: seed.manifestName,
                ext: "json",
                overrideDir: resourceDirectoryOverride
            ),
                  let pmtilesUrl = locateResourceUrl(
                      name: seed.pmtilesName,
                      ext: "pmtiles",
                      overrideDir: resourceDirectoryOverride
                  ),
                  let data = try? Data(contentsOf: jsonUrl),
                  let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let airac = obj["airac_code"] as? String,
                  let effDate = obj["effective_date"] as? String,
                  let expDate = obj["expires_date"] as? String,
                  let fromStr = obj["effective_from_utc"] as? String,
                  let untilStr = obj["effective_until_utc"] as? String,
                  let effFrom = AiracCycleGrid.parseIso8601Utc(fromStr),
                  let effUntil = AiracCycleGrid.parseIso8601Utc(untilStr),
                  let chartDict = obj["chart_pmtiles"] as? [String: Any] else {
                continue
            }
            let sha = (chartDict["sha256_hex"] as? String) ?? ""
            let bytes = (chartDict["size_bytes"] as? NSNumber)?.int64Value ?? 0
            let minZ = (chartDict["min_zoom"] as? Int) ?? 0
            let maxZ = (chartDict["max_zoom"] as? Int) ?? 12
            let bounds = (chartDict["bounds"] as? [Double]) ?? [-180.0, 16.63, -63.28, 71.97]
            packs.append(
                InstalledAeroPack(
                    authority: seed.authority,
                    airacCode: airac,
                    effectiveDate: effDate,
                    expiresDate: expDate,
                    effectiveFromUtc: effFrom,
                    effectiveUntilUtc: effUntil,
                    sha256Hex: sha,
                    sizeBytes: bytes,
                    minZoom: minZ,
                    maxZoom: maxZ,
                    bounds: bounds,
                    filePath: pmtilesUrl.path,
                    isBundledSeed: true
                )
            )
        }

        return packs
    }
}

