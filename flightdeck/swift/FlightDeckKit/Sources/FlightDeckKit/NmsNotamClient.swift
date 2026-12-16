import Foundation
@_exported import FlightDeckAuth

/// Health snapshot returned by `GET /v1/nms/healthz` on `sokoly-cloud` `nms-relay`.
public struct NmsRelayHealthStatus: Decodable, Equatable, Sendable {
    public let status: String
    public let service: String
    public let version: String
    public let nmsConfigured: Bool
    public let authMode: String
    public let activeNotamCount: Int
    public let lastSyncUtc: String?
    public let stale: Bool
    public let lastUpstreamError: String?
}

/// Wire output format accepted by all `/v1/nms/notams/*` endpoints.
public enum NmsResponseFormat: String, Codable, Equatable, Sendable {
    case json
    case geojson
}

/// Cache coverage classification returned in the NMS response envelope.
public enum NmsCoverage: String, Codable, Equatable, Sendable {
    case complete
    case partial
}

/// Vertical altitude datum reported on normalized NMS NOTAMs.
public enum NmsAltitudeDatum: String, Codable, Equatable, Sendable {
    case sfc
    case agl
    case msl
    case fl
    case unl
}

/// Issuer classification reported on normalized NMS NOTAMs.
public enum NmsClassification: String, Codable, Equatable, Sendable {
    case domestic = "DOM"
    case international = "INTL"
    case fdc = "FDC"
    case military = "MIL"
    case localMilitary = "LMIL"
}

/// Subject keyword on normalized NMS NOTAMs.
public enum NmsKeyword: String, Codable, Equatable, Sendable {
    case rwy = "RWY"
    case twy = "TWY"
    case ad = "AD"
    case nav = "NAV"
    case com = "COM"
    case airspace = "AIRSPACE"
    case obst = "OBST"
    case iap = "IAP"
    case tfr = "TFR"
    case sua = "SUA"
    case other = "OTHER"
}

/// Operational weight ordered from informational to critical closure/restriction.
public enum NmsSeverity: String, Codable, Equatable, Sendable {
    case info
    case advisory
    case caution
    case warning
}

/// Freshness metadata surfaced via `X-NMS-*` response headers (present on both JSON & GeoJSON replies).
public struct NmsHeaderFreshness: Equatable, Sendable {
    public let stale: Bool?
    public let asOfUtc: String?
    public let cacheAgeSeconds: Int?
    public let upstreamStatus: String?

    public init(stale: Bool?, asOfUtc: String?, cacheAgeSeconds: Int?, upstreamStatus: String?) {
        self.stale = stale
        self.asOfUtc = asOfUtc
        self.cacheAgeSeconds = cacheAgeSeconds
        self.upstreamStatus = upstreamStatus
    }

    static func parse(from response: HTTPURLResponse) -> NmsHeaderFreshness {
        let staleStr = response.value(forHTTPHeaderField: "X-NMS-Stale")?.trimmingCharacters(in: .whitespacesAndNewlines)
        let stale: Bool? = switch staleStr?.lowercased() {
        case "true", "1": true
        case "false", "0": false
        default: nil
        }
        let asOf = response.value(forHTTPHeaderField: "X-NMS-As-Of")
        let age = response.value(forHTTPHeaderField: "X-NMS-Cache-Age").flatMap { Int($0.trimmingCharacters(in: .whitespaces)) }
        let upstream = response.value(forHTTPHeaderField: "X-NMS-Upstream-Status")
        return NmsHeaderFreshness(stale: stale, asOfUtc: asOf, cacheAgeSeconds: age, upstreamStatus: upstream)
    }
}

/// GeoJSON geometry emitted on normalized NMS NOTAMs; a circle is `Point` + `circle_m`.
public enum NmsGeometry: Decodable, Equatable, Sendable {
    case point(lon: Double, lat: Double)
    case circle(lon: Double, lat: Double, radiusM: Double)
    case polygon(rings: [[[Double]]])
    case multiPolygon(polygons: [[[[Double]]]])

    enum CodingKeys: String, CodingKey {
        case type
        case coordinates
        case circleM = "circle_m"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .type)
        switch kind {
        case "Point":
            let coords = try c.decode([Double].self, forKey: .coordinates)
            guard coords.count == 2 else {
                throw DecodingError.dataCorruptedError(
                    forKey: .coordinates,
                    in: c,
                    debugDescription: "Point coordinates must contain [lon, lat]"
                )
            }
            if let radiusM = try c.decodeIfPresent(Double.self, forKey: .circleM) {
                self = .circle(lon: coords[0], lat: coords[1], radiusM: radiusM)
            } else {
                self = .point(lon: coords[0], lat: coords[1])
            }
        case "Polygon":
            let rings = try c.decode([[[Double]]].self, forKey: .coordinates)
            self = .polygon(rings: rings)
        case "MultiPolygon":
            let polygons = try c.decode([[[[Double]]]].self, forKey: .coordinates)
            self = .multiPolygon(polygons: polygons)
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .type,
                in: c,
                debugDescription: "Unsupported GeoJSON geometry type \(kind)"
            )
        }
    }
}

/// JSON validity window mirror emitted inside `item.world_notice` before direct `serde` exists on `world-notices`.
public struct NmsValidityWindowMirror: Codable, Equatable, Sendable {
    public let fromUnixS: Int64
    public let untilUnixS: Int64

    public init(fromUnixS: Int64, untilUnixS: Int64) {
        self.fromUnixS = fromUnixS
        self.untilUnixS = untilUnixS
    }

    enum CodingKeys: String, CodingKey {
        case fromUnixS = "from_unix_s"
        case untilUnixS = "until_unix_s"
    }
}

/// Mirrors `world_notices::NoticeAltitude`.
public enum NmsNoticeAltitudeMirror: Codable, Equatable, Sendable {
    case surface
    case geometricMsl(Double)
    case flightLevel(Int)

    enum CodingKeys: String, CodingKey {
        case geometricMsl = "geometric_msl"
        case flightLevel = "flight_level"
    }

    public init(from decoder: Decoder) throws {
        if let single = try? decoder.singleValueContainer(),
           let label = try? single.decode(String.self),
           label.lowercased() == "surface" {
            self = .surface
            return
        }
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let m = try c.decodeIfPresent(Double.self, forKey: .geometricMsl) {
            self = .geometricMsl(m)
        } else if let fl = try c.decodeIfPresent(Int.self, forKey: .flightLevel) {
            self = .flightLevel(fl)
        } else {
            throw DecodingError.dataCorrupted(
                DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Invalid NoticeAltitude mirror")
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        switch self {
        case .surface:
            var c = encoder.singleValueContainer()
            try c.encode("surface")
        case let .geometricMsl(m):
            var c = encoder.container(keyedBy: CodingKeys.self)
            try c.encode(m, forKey: .geometricMsl)
        case let .flightLevel(fl):
            var c = encoder.container(keyedBy: CodingKeys.self)
            try c.encode(fl, forKey: .flightLevel)
        }
    }
}

/// Mirrors `world_notices::VerticalBand`.
public struct NmsVerticalBandMirror: Codable, Equatable, Sendable {
    public let floor: NmsNoticeAltitudeMirror
    public let ceiling: NmsNoticeAltitudeMirror
}

/// Mirrors `crates/nms-relay/src/notam/projection.rs` `LateralShape` (WGS-84 degrees).
public enum NmsLateralShapeMirror: Decodable, Equatable, Sendable {
    case circle(latitudeDeg: Double, longitudeDeg: Double, radiusM: Double)
    case polygon(vertices: [[Double]])

    enum CodingKeys: String, CodingKey {
        case circle
        case polygon
    }

    struct CirclePayload: Decodable {
        let latitudeDeg: Double
        let longitudeDeg: Double
        let radiusM: Double

        enum CodingKeys: String, CodingKey {
            case latitudeDeg = "latitude_deg"
            case longitudeDeg = "longitude_deg"
            case radiusM = "radius_m"
        }
    }

    struct PolygonPayload: Decodable {
        let vertices: [[Double]]
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let circle = try c.decodeIfPresent(CirclePayload.self, forKey: .circle) {
            self = .circle(
                latitudeDeg: circle.latitudeDeg,
                longitudeDeg: circle.longitudeDeg,
                radiusM: circle.radiusM
            )
        } else if let polygon = try c.decodeIfPresent(PolygonPayload.self, forKey: .polygon) {
            self = .polygon(vertices: polygon.vertices)
        } else {
            throw DecodingError.dataCorrupted(
                DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Invalid LateralShape mirror")
            )
        }
    }
}

/// Mirrors `world_notices::SurfaceElement`.
public enum NmsSurfaceElementMirror: Decodable, Equatable, Sendable {
    case aerodrome
    case runway(String)
    case taxiway
    case apron

    enum CodingKeys: String, CodingKey {
        case runway
    }

    public init(from decoder: Decoder) throws {
        if let single = try? decoder.singleValueContainer(),
           let label = try? single.decode(String.self) {
            switch label.lowercased() {
            case "aerodrome": self = .aerodrome
            case "taxiway": self = .taxiway
            case "apron": self = .apron
            default:
                throw DecodingError.dataCorrupted(
                    DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Unknown surface element \(label)")
                )
            }
            return
        }
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self = .runway(try c.decode(String.self, forKey: .runway))
    }
}

/// Externally tagged JSON mirror of `world_notices` (`SurfaceClosureNotice`, `SuaActivationNotice`, `TfrNotice`)
/// matching `sokoly-cloud` `crates/nms-relay/src/notam/projection.rs`.
public enum NmsWorldNoticeMirror: Decodable, Equatable, Sendable {
    public struct SurfaceClosure: Decodable, Equatable, Sendable {
        public let id: String
        public let facility: String
        public let element: NmsSurfaceElementMirror
        public let status: String
        public let valid: NmsValidityWindowMirror
        public let cancelled: Bool
    }

    public struct SuaActivation: Decodable, Equatable, Sendable {
        public let id: String
        public let airspace: String
        public let kind: String
        public let vertical: NmsVerticalBandMirror
        public let valid: NmsValidityWindowMirror
        public let cancelled: Bool
    }

    public struct Tfr: Decodable, Equatable, Sendable {
        public let id: String
        public let kind: String
        public let lateral: NmsLateralShapeMirror
        public let vertical: NmsVerticalBandMirror
        public let valid: NmsValidityWindowMirror
        public let cancelled: Bool
    }

    case surfaceClosure(SurfaceClosure)
    case suaActivation(SuaActivation)
    case tfr(Tfr)

    enum CodingKeys: String, CodingKey {
        case surfaceClosure = "surface_closure"
        case suaActivation = "sua_activation"
        case tfr
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let v = try c.decodeIfPresent(SurfaceClosure.self, forKey: .surfaceClosure) {
            self = .surfaceClosure(v)
        } else if let v = try c.decodeIfPresent(SuaActivation.self, forKey: .suaActivation) {
            self = .suaActivation(v)
        } else if let v = try c.decodeIfPresent(Tfr.self, forKey: .tfr) {
            self = .tfr(v)
        } else {
            throw DecodingError.dataCorrupted(
                DecodingError.Context(
                    codingPath: decoder.codingPath,
                    debugDescription: "Expected surface_closure, sua_activation, or tfr"
                )
            )
        }
    }
}

/// Single normalized NOTAM returned by `nms-relay` (`crates/nms-relay/src/notam/model.rs`).
public struct NmsNotamItem: Decodable, Equatable, Sendable {
    public let nmsId: String
    public let notamId: String
    public let accountability: String
    public let location: String
    public let icaoLocation: String?
    public let affectedAirspaceKey: String?
    public let classification: NmsClassification
    public let keyword: NmsKeyword
    public let severity: NmsSeverity
    public let effectiveStartUtc: String
    public let effectiveEndUtc: String?
    public let endIsEstimated: Bool
    public let isPermanent: Bool
    public let scheduleText: String
    public let cancelled: Bool
    public let lowerFt: Int?
    public let lowerAltitudeDatum: NmsAltitudeDatum?
    public let upperFt: Int?
    public let altitudeDatum: NmsAltitudeDatum?
    public let text: String
    public let rawText: String
    public let plainText: String
    public let geometry: NmsGeometry?
    public let worldNotice: NmsWorldNoticeMirror?
    public let lastUpdatedUtc: String

    enum CodingKeys: String, CodingKey {
        case nmsId = "nms_id"
        case notamId = "notam_id"
        case accountability
        case location
        case icaoLocation = "icao_location"
        case affectedAirspaceKey = "affected_airspace_key"
        case classification
        case keyword
        case severity
        case effectiveStartUtc = "effective_start_utc"
        case effectiveEndUtc = "effective_end_utc"
        case endIsEstimated = "end_is_estimated"
        case isPermanent = "is_permanent"
        case scheduleText = "schedule_text"
        case cancelled
        case lowerFt = "lower_ft"
        case lowerAltitudeDatum = "lower_altitude_datum"
        case upperFt = "upper_ft"
        case altitudeDatum = "altitude_datum"
        case text
        case rawText = "raw_text"
        case plainText = "plain_text"
        case geometry
        case worldNotice = "world_notice"
        case lastUpdatedUtc = "last_updated_utc"
    }
}

/// Cancellation/replacement tombstone emitted by `nms-relay` so clients drop retired NOTAMs.
public struct NmsTombstone: Decodable, Equatable, Sendable {
    public let notam: NmsNotamItem
    public let cancelledAtUtc: String
    public let replacedBy: String?

    enum CodingKeys: String, CodingKey {
        case notam
        case cancelledAtUtc = "cancelled_at_utc"
        case replacedBy = "replaced_by"
    }
}

/// Envelope returned by JSON NMS endpoints (`/v1/nms/notams/*`).
public struct NmsNotamEnvelope: Decodable, Equatable, Sendable {
    public let asOfUtc: String
    public let stale: Bool
    public let cacheAgeS: Int64
    public let source: String
    public let coverage: NmsCoverage
    public let upstreamStatus: String
    public let items: [NmsNotamItem]
    public let tombstones: [NmsTombstone]

    enum CodingKeys: String, CodingKey {
        case asOfUtc = "as_of_utc"
        case stale
        case cacheAgeS = "cache_age_s"
        case source
        case coverage
        case upstreamStatus = "upstream_status"
        case items
        case tombstones
    }

    /// Drops held NOTAMs whose `notamId` matches a tombstone, then merges updated `items`.
    public func applyingTombstones(to held: [NmsNotamItem]) -> [NmsNotamItem] {
        let retracted = Set(tombstones.map(\.notam.notamId))
        return held.filter { !retracted.contains($0.notamId) }
    }
}

/// Body payload matching `crates/nms-relay/src/http/params.rs` `CorridorBody`
/// (`#[serde(rename_all = "camelCase", deny_unknown_fields)]`).
public struct NmsCorridorRequest: Encodable, Equatable, Sendable {
    /// Ordered `[[lat, lon], ...]` route waypoints.
    public let waypoints: [[Double]]
    public let corridorHalfWidthNm: Double
    public let minAltFt: Int?
    public let maxAltFt: Int?
    public let windowStartUtc: String?
    public let windowEndUtc: String?
    public let format: String?

    public init(
        waypoints: [[Double]],
        corridorHalfWidthNm: Double = 10.0,
        minAltFt: Int? = nil,
        maxAltFt: Int? = nil,
        windowStartUtc: String? = nil,
        windowEndUtc: String? = nil,
        format: NmsResponseFormat? = nil
    ) {
        self.waypoints = waypoints
        self.corridorHalfWidthNm = corridorHalfWidthNm
        self.minAltFt = minAltFt
        self.maxAltFt = maxAltFt
        self.windowStartUtc = windowStartUtc
        self.windowEndUtc = windowEndUtc
        self.format = format?.rawValue
    }
}

/// Errors raised when communicating with `sokoly-cloud` `nms-relay`.
public enum NmsClientError: Error, LocalizedError, Equatable, Sendable {
    case invalidRelayURL(String)
    case invalidFacilityCode(String)
    case unauthorized(message: String)
    case accessDenied(message: String)
    case badRequest(message: String)
    case rateLimited(retryAfterSecs: Int?, message: String)
    /// `503 notams_unavailable`: nothing has been loaded from FAA NMS yet; never treat as an empty NOTAM list.
    case notamsUnavailable(retryAfterSecs: Int?, message: String)
    /// `503 auth_unavailable`: relay could not reach OIDC JWKS keys; retry without signing out.
    case authUnavailable(retryAfterSecs: Int?, message: String)
    case serverError(statusCode: Int, code: String, message: String)
    case transportError(String)
    case invalidResponse(String)

    public var errorDescription: String? {
        switch self {
        case let .invalidRelayURL(raw):
            return "Invalid NMS Relay URL: \(raw)"
        case let .invalidFacilityCode(code):
            return "Invalid facility code for NMS lookup: \(code)"
        case let .unauthorized(message):
            return "NMS relay rejected authorization (401): \(message)"
        case let .accessDenied(message):
            return "NMS relay denied access (403): \(message)"
        case let .badRequest(message):
            return "NMS relay rejected parameters (400): \(message)"
        case let .rateLimited(retryAfter, message):
            let wait = retryAfter.map { " Retry after \($0)s." } ?? ""
            return "NMS relay rate limit exceeded (429): \(message).\(wait)"
        case let .notamsUnavailable(_, message):
            return "NOTAMs are temporarily unavailable (503 · notams_unavailable): \(message)"
        case let .authUnavailable(retryAfter, message):
            let wait = retryAfter.map { " Retry after \($0)s." } ?? ""
            return "Authentication keys are temporarily unavailable (503 · auth_unavailable): \(message).\(wait)"
        case let .serverError(statusCode, code, message):
            return "NMS request failed (\(statusCode) · \(code)): \(message)"
        case let .transportError(detail):
            return "Network error contacting NMS relay: \(detail)"
        case let .invalidResponse(detail):
            return "Invalid response from NMS relay: \(detail)"
        }
    }
}

/// Async client for `sokoly-cloud` `nms-relay` (`/v1/nms/*`).
///
/// Shares the API origin with `leidos-relay`, but uses `/v1/nms/healthz` and
/// `/v1/nms/auth/challenge` (`purpose: "nms-notams"`) because challenges are not
/// interchangeable across services.
public struct NmsNotamClient: Sendable {
    private let session: URLSession

    public init(session: URLSession = .shared) {
        self.session = session
    }

    /// Calls `GET /v1/nms/healthz` (never `/healthz`, which routes to `leidos-relay`).
    public func checkHealth(settings: BriefingRelaySettings) async throws -> NmsRelayHealthStatus {
        let base = try requireBaseURL(settings)
        var req = URLRequest(url: base.appendingPathComponent("v1/nms/healthz"))
        req.httpMethod = "GET"
        req.timeoutInterval = 12
        let (data, http) = try await performRequest(req)
        guard (200...299).contains(http.statusCode) else {
            throw parseErrorEnvelope(response: http, data: data)
        }
        do {
            return try JSONDecoder().decode(NmsRelayHealthStatus.self, from: data)
        } catch {
            throw NmsClientError.invalidResponse(error.localizedDescription)
        }
    }

    /// Calls `GET /v1/nms/notams/facility/{code}` (JSON envelope).
    public func fetchFacilityNotams(
        facility code: String,
        keywords: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
        let url = try facilityURL(
            code: code,
            keywords: keywords,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            format: nil,
            settings: settings
        )
        return try await fetchEnvelope(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `GET /v1/nms/notams/facility/{code}?format=geojson`.
    public func fetchFacilityGeoJson(
        facility code: String,
        keywords: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (data: Data, freshness: NmsHeaderFreshness) {
        let url = try facilityURL(
            code: code,
            keywords: keywords,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            format: .geojson,
            settings: settings
        )
        return try await fetchRaw(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `GET /v1/nms/notams/point` (JSON envelope).
    public func fetchPointNotams(
        lat: Double,
        lon: Double,
        radiusNm: Double = 25.0,
        airspaceKeys: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
        let url = try pointURL(
            lat: lat,
            lon: lon,
            radiusNm: radiusNm,
            airspaceKeys: airspaceKeys,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            format: nil,
            settings: settings
        )
        return try await fetchEnvelope(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `GET /v1/nms/notams/point?format=geojson`.
    public func fetchPointGeoJson(
        lat: Double,
        lon: Double,
        radiusNm: Double = 25.0,
        airspaceKeys: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (data: Data, freshness: NmsHeaderFreshness) {
        let url = try pointURL(
            lat: lat,
            lon: lon,
            radiusNm: radiusNm,
            airspaceKeys: airspaceKeys,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            format: .geojson,
            settings: settings
        )
        return try await fetchRaw(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `GET /v1/nms/notams/bbox` (JSON envelope).
    public func fetchBboxNotams(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        categories: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
        let url = try bboxURL(
            minLat: minLat,
            minLon: minLon,
            maxLat: maxLat,
            maxLon: maxLon,
            categories: categories,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            format: nil,
            settings: settings
        )
        return try await fetchEnvelope(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `GET /v1/nms/notams/bbox?format=geojson`.
    public func fetchBboxGeoJson(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        categories: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (data: Data, freshness: NmsHeaderFreshness) {
        let url = try bboxURL(
            minLat: minLat,
            minLon: minLon,
            maxLat: maxLat,
            maxLon: maxLon,
            categories: categories,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            format: .geojson,
            settings: settings
        )
        return try await fetchRaw(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `POST /v1/nms/notams/corridor` (JSON envelope).
    public func fetchCorridorNotams(
        _ requestPayload: NmsCorridorRequest,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
        let base = try requireBaseURL(settings)
        let url = base.appendingPathComponent("v1/nms/notams/corridor")
        let body = try JSONEncoder().encode(requestPayload)
        return try await fetchEnvelope(url: url, method: "POST", body: body, authorizer: authorizer)
    }

    /// Calls `POST /v1/nms/notams/corridor` with `format: "geojson"`.
    public func fetchCorridorGeoJson(
        _ requestPayload: NmsCorridorRequest,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (data: Data, freshness: NmsHeaderFreshness) {
        let base = try requireBaseURL(settings)
        let url = base.appendingPathComponent("v1/nms/notams/corridor")
        let geoPayload = NmsCorridorRequest(
            waypoints: requestPayload.waypoints,
            corridorHalfWidthNm: requestPayload.corridorHalfWidthNm,
            minAltFt: requestPayload.minAltFt,
            maxAltFt: requestPayload.maxAltFt,
            windowStartUtc: requestPayload.windowStartUtc,
            windowEndUtc: requestPayload.windowEndUtc,
            format: .geojson
        )
        let body = try JSONEncoder().encode(geoPayload)
        return try await fetchRaw(url: url, method: "POST", body: body, authorizer: authorizer)
    }

    private func requireBaseURL(_ settings: BriefingRelaySettings) throws -> URL {
        guard let base = settings.normalizedBaseURL else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return base
    }

    private func facilityURL(
        code: String,
        keywords: [String],
        includeUpcomingHours: Int?,
        includeExpired: Bool?,
        format: NmsResponseFormat?,
        settings: BriefingRelaySettings
    ) throws -> URL {
        let trimmed = code.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        guard !trimmed.isEmpty,
              trimmed.unicodeScalars.allSatisfy({ CharacterSet.alphanumerics.contains($0) })
        else {
            throw NmsClientError.invalidFacilityCode(code)
        }
        let base = try requireBaseURL(settings)
        var comps = URLComponents(
            url: base.appendingPathComponent("v1/nms/notams/facility").appendingPathComponent(trimmed),
            resolvingAgainstBaseURL: false
        )
        var items: [URLQueryItem] = []
        if !keywords.isEmpty {
            items.append(URLQueryItem(name: "keywords", value: keywords.joined(separator: ",")))
        }
        appendCommonQuery(&items, includeUpcomingHours: includeUpcomingHours, includeExpired: includeExpired, format: format)
        comps?.queryItems = items.isEmpty ? nil : items
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return url
    }

    private func pointURL(
        lat: Double,
        lon: Double,
        radiusNm: Double,
        airspaceKeys: [String],
        includeUpcomingHours: Int?,
        includeExpired: Bool?,
        format: NmsResponseFormat?,
        settings: BriefingRelaySettings
    ) throws -> URL {
        let base = try requireBaseURL(settings)
        var comps = URLComponents(
            url: base.appendingPathComponent("v1/nms/notams/point"),
            resolvingAgainstBaseURL: false
        )
        var items = [
            URLQueryItem(name: "lat", value: String(lat)),
            URLQueryItem(name: "lon", value: String(lon)),
            URLQueryItem(name: "radiusNm", value: String(radiusNm)),
        ]
        if !airspaceKeys.isEmpty {
            items.append(URLQueryItem(name: "airspaceKeys", value: airspaceKeys.joined(separator: ",")))
        }
        appendCommonQuery(&items, includeUpcomingHours: includeUpcomingHours, includeExpired: includeExpired, format: format)
        comps?.queryItems = items
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return url
    }

    private func bboxURL(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        categories: [String],
        includeUpcomingHours: Int?,
        includeExpired: Bool?,
        format: NmsResponseFormat?,
        settings: BriefingRelaySettings
    ) throws -> URL {
        let base = try requireBaseURL(settings)
        var comps = URLComponents(
            url: base.appendingPathComponent("v1/nms/notams/bbox"),
            resolvingAgainstBaseURL: false
        )
        var items = [
            URLQueryItem(name: "minLon", value: String(minLon)),
            URLQueryItem(name: "minLat", value: String(minLat)),
            URLQueryItem(name: "maxLon", value: String(maxLon)),
            URLQueryItem(name: "maxLat", value: String(maxLat)),
        ]
        if !categories.isEmpty {
            items.append(URLQueryItem(name: "categories", value: categories.joined(separator: ",")))
        }
        appendCommonQuery(&items, includeUpcomingHours: includeUpcomingHours, includeExpired: includeExpired, format: format)
        comps?.queryItems = items
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return url
    }

    private func appendCommonQuery(
        _ items: inout [URLQueryItem],
        includeUpcomingHours: Int?,
        includeExpired: Bool?,
        format: NmsResponseFormat?
    ) {
        if let includeUpcomingHours {
            items.append(URLQueryItem(name: "includeUpcomingHours", value: String(includeUpcomingHours)))
        }
        if let includeExpired {
            items.append(URLQueryItem(name: "includeExpired", value: includeExpired ? "true" : "false"))
        }
        if let format {
            items.append(URLQueryItem(name: "format", value: format.rawValue))
        }
    }

    private func fetchEnvelope(
        url: URL,
        method: String,
        body: Data?,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
        let (data, _) = try await fetchRaw(url: url, method: method, body: body, authorizer: authorizer)
        do {
            return try JSONDecoder().decode(NmsNotamEnvelope.self, from: data)
        } catch {
            throw NmsClientError.invalidResponse(error.localizedDescription)
        }
    }

    private func fetchRaw(
        url: URL,
        method: String,
        body: Data?,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (Data, NmsHeaderFreshness) {
        var baseReq = URLRequest(url: url)
        baseReq.httpMethod = method
        baseReq.timeoutInterval = 12
        if let body {
            baseReq.setValue("application/json", forHTTPHeaderField: "Content-Type")
            baseReq.httpBody = body
        }
        let (data, http) = try await sendAuthorized(baseReq, authorizer: authorizer)
        guard (200...299).contains(http.statusCode) else {
            throw parseErrorEnvelope(response: http, data: data)
        }
        return (data, NmsHeaderFreshness.parse(from: http))
    }

    /// Authorizes every attempt with its own single-use `/v1/nms/auth/challenge` nonce, retrying once on 401.
    private func sendAuthorized(
        _ base: URLRequest,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (Data, HTTPURLResponse) {
        var retried = false
        while true {
            var req = base
            try await authorizer.authorize(&req)
            let (data, http) = try await performRequest(req)
            if http.statusCode == 401, !retried, authorizer.retriesOnUnauthorized {
                retried = true
                await authorizer.didReceiveUnauthorized()
                continue
            }
            return (data, http)
        }
    }

    private func performRequest(_ req: URLRequest) async throws -> (Data, HTTPURLResponse) {
        let (data, response): (Data, URLResponse)
        do {
            (data, response) = try await session.data(for: req)
        } catch {
            throw NmsClientError.transportError(error.localizedDescription)
        }
        guard let http = response as? HTTPURLResponse else {
            throw NmsClientError.invalidResponse("Non-HTTP response from NMS relay")
        }
        return (data, http)
    }

    private func parseErrorEnvelope(response: HTTPURLResponse, data: Data) -> NmsClientError {
        let retryAfter = response
            .value(forHTTPHeaderField: "Retry-After")
            .flatMap { Int($0.trimmingCharacters(in: .whitespaces)) }
        var code = "http_error"
        var message = String(data: data, encoding: .utf8) ?? "HTTP \(response.statusCode)"
        if let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let err = root["error"] as? [String: Any] {
            code = (err["code"] as? String) ?? code
            message = (err["message"] as? String) ?? message
        }
        switch (response.statusCode, code) {
        case (401, _), (_, "unauthorized"):
            return .unauthorized(message: message)
        case (403, _), (_, "access_denied"):
            return .accessDenied(message: message)
        case (400, _), (_, "bad_request"):
            return .badRequest(message: message)
        case (429, _), (_, "rate_limited"):
            return .rateLimited(retryAfterSecs: retryAfter, message: message)
        case (503, "auth_unavailable"), (_, "auth_unavailable"):
            return .authUnavailable(retryAfterSecs: retryAfter, message: message)
        case (503, _), (_, "notams_unavailable"):
            return .notamsUnavailable(retryAfterSecs: retryAfter, message: message)
        default:
            return .serverError(statusCode: response.statusCode, code: code, message: message)
        }
    }
}
