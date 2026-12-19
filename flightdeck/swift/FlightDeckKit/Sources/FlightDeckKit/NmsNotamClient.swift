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

/// Wire output format accepted by `/v1/nms/notams/*` endpoints.
public enum NmsResponseFormat: String, Codable, Equatable, Sendable {
    case json
    case geojson
}

/// Freshness and conditional-GET metadata surfaced via `X-NMS-*` and `ETag` response headers.
public struct NmsHeaderFreshness: Equatable, Sendable {
    public let stale: Bool?
    public let asOfUtc: String?
    public let cursorUtc: String?
    public let etag: String?
    public let cacheAgeSeconds: Int?
    public let upstreamStatus: String?

    public init(
        stale: Bool?,
        asOfUtc: String?,
        cursorUtc: String? = nil,
        etag: String? = nil,
        cacheAgeSeconds: Int?,
        upstreamStatus: String?
    ) {
        self.stale = stale
        self.asOfUtc = asOfUtc
        self.cursorUtc = cursorUtc
        self.etag = etag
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
        let cursor = response.value(forHTTPHeaderField: "X-NMS-Cursor")
        let etag = response.value(forHTTPHeaderField: "ETag")
        let age = response.value(forHTTPHeaderField: "X-NMS-Cache-Age").flatMap { Int($0.trimmingCharacters(in: .whitespaces)) }
        let upstream = response.value(forHTTPHeaderField: "X-NMS-Upstream-Status")
        return NmsHeaderFreshness(
            stale: stale,
            asOfUtc: asOf,
            cursorUtc: cursor,
            etag: etag,
            cacheAgeSeconds: age,
            upstreamStatus: upstream
        )
    }
}

/// Raw HTTP response payload returned by `NmsNotamClient` for direct ingestion by Rust `NotamCoordinator`.
public enum NmsRawFetchResult: Equatable, Sendable {
    case ok(body: Data, freshness: NmsHeaderFreshness)
    case notModified(freshness: NmsHeaderFreshness)
}

/// Body payload matching `crates/nms-relay/src/http/params.rs` `CorridorBody`.
public struct NmsCorridorRequest: Encodable, Equatable, Sendable {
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
    case notamsUnavailable(retryAfterSecs: Int?, message: String)
    case authUnavailable(retryAfterSecs: Int?, message: String)
    case serverError(statusCode: Int, code: String, message: String)
    case transportError(String)
    case invalidResponse(String)

    public var httpStatusCode: UInt16 {
        switch self {
        case .unauthorized: 401
        case .accessDenied: 403
        case .badRequest: 400
        case .rateLimited: 429
        case .notamsUnavailable, .authUnavailable: 503
        case let .serverError(statusCode, _, _): UInt16(max(0, min(statusCode, 599)))
        case .invalidRelayURL, .invalidFacilityCode, .transportError, .invalidResponse: 0
        }
    }

    public var retryAfterSeconds: Int? {
        switch self {
        case let .rateLimited(retry, _),
             let .notamsUnavailable(retry, _),
             let .authUnavailable(retry, _):
            retry
        default:
            nil
        }
    }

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

/// Thin async HTTP transport for `sokoly-cloud` `nms-relay` (`/v1/nms/*`).
///
/// Decodes zero NOTAM schemas in Swift — raw JSON/headers flow straight into Rust `NotamCoordinator`.
public struct NmsNotamClient: Sendable {
    private let session: URLSession
    private let environment: FlightDeckEnvironment

    public init(
        session: URLSession = .shared,
        environment: FlightDeckEnvironment? = nil
    ) {
        self.session = session
        self.environment = environment ?? FlightDeckBuildGate.resolveEnvironment()
    }

    /// Calls `GET /v1/nms/healthz`.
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

    /// Calls `GET /v1/nms/notams/layers` with optional incremental `since` cursor and `If-None-Match` (`304`).
    public func fetchLayersRaw(
        sinceUtc: String? = nil,
        ifNoneMatch: String? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsRawFetchResult {
        let base = try requireBaseURL(settings)
        var comps = URLComponents(
            url: base.appendingPathComponent("v1/nms/notams/layers"),
            resolvingAgainstBaseURL: false
        )
        var items: [URLQueryItem] = []
        if let sinceUtc, !sinceUtc.isEmpty {
            items.append(URLQueryItem(name: "since", value: sinceUtc))
        }
        comps?.queryItems = items.isEmpty ? nil : items
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return try await fetchRawConditional(
            url: url,
            method: "GET",
            body: nil,
            ifNoneMatch: ifNoneMatch,
            timeoutInterval: 30,
            authorizer: authorizer
        )
    }

    /// Calls `GET /v1/nms/notams/facility/{code}` returning raw envelope bytes or `304 Not Modified`.
    public func fetchFacilityRaw(
        facility code: String,
        keywords: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        sinceUtc: String? = nil,
        ifNoneMatch: String? = nil,
        format: NmsResponseFormat? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsRawFetchResult {
        let url = try facilityURL(
            code: code,
            keywords: keywords,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            sinceUtc: sinceUtc,
            format: format,
            settings: settings
        )
        return try await fetchRawConditional(
            url: url,
            method: "GET",
            body: nil,
            ifNoneMatch: ifNoneMatch,
            authorizer: authorizer
        )
    }

    /// Calls `GET /v1/nms/notams/point` returning raw envelope bytes or `304 Not Modified`.
    public func fetchPointRaw(
        lat: Double,
        lon: Double,
        radiusNm: Double = 25.0,
        airspaceKeys: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        sinceUtc: String? = nil,
        ifNoneMatch: String? = nil,
        format: NmsResponseFormat? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsRawFetchResult {
        let url = try pointURL(
            lat: lat,
            lon: lon,
            radiusNm: radiusNm,
            airspaceKeys: airspaceKeys,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            sinceUtc: sinceUtc,
            format: format,
            settings: settings
        )
        return try await fetchRawConditional(
            url: url,
            method: "GET",
            body: nil,
            ifNoneMatch: ifNoneMatch,
            authorizer: authorizer
        )
    }

    /// Calls `GET /v1/nms/notams/bbox` returning raw envelope bytes or `304 Not Modified`.
    public func fetchBboxRaw(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        categories: [String] = [],
        includeUpcomingHours: Int? = nil,
        includeExpired: Bool? = nil,
        sinceUtc: String? = nil,
        ifNoneMatch: String? = nil,
        format: NmsResponseFormat? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsRawFetchResult {
        let url = try bboxURL(
            minLat: minLat,
            minLon: minLon,
            maxLat: maxLat,
            maxLon: maxLon,
            categories: categories,
            includeUpcomingHours: includeUpcomingHours,
            includeExpired: includeExpired,
            sinceUtc: sinceUtc,
            format: format,
            settings: settings
        )
        return try await fetchRawConditional(
            url: url,
            method: "GET",
            body: nil,
            ifNoneMatch: ifNoneMatch,
            authorizer: authorizer
        )
    }

    /// Calls `POST /v1/nms/notams/corridor` returning raw envelope bytes or `304 Not Modified`.
    public func fetchCorridorRaw(
        _ requestPayload: NmsCorridorRequest,
        sinceUtc: String? = nil,
        ifNoneMatch: String? = nil,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsRawFetchResult {
        let base = try requireBaseURL(settings)
        var comps = URLComponents(
            url: base.appendingPathComponent("v1/nms/notams/corridor"),
            resolvingAgainstBaseURL: false
        )
        if let sinceUtc, !sinceUtc.isEmpty {
            comps?.queryItems = [URLQueryItem(name: "since", value: sinceUtc)]
        }
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        let body = try JSONEncoder().encode(requestPayload)
        return try await fetchRawConditional(
            url: url,
            method: "POST",
            body: body,
            ifNoneMatch: ifNoneMatch,
            authorizer: authorizer
        )
    }

    private func requireBaseURL(_ settings: BriefingRelaySettings) throws -> URL {
        guard let base = settings.normalizedBaseURL,
              (try? FlightDeckBuildGate.validateRelayURL(base, for: environment)) != nil else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return base
    }

    private func facilityURL(
        code: String,
        keywords: [String],
        includeUpcomingHours: Int?,
        includeExpired: Bool?,
        sinceUtc: String?,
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
        appendCommonQuery(&items, includeUpcomingHours: includeUpcomingHours, includeExpired: includeExpired, sinceUtc: sinceUtc, format: format)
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
        sinceUtc: String?,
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
        appendCommonQuery(&items, includeUpcomingHours: includeUpcomingHours, includeExpired: includeExpired, sinceUtc: sinceUtc, format: format)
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
        sinceUtc: String?,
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
        appendCommonQuery(&items, includeUpcomingHours: includeUpcomingHours, includeExpired: includeExpired, sinceUtc: sinceUtc, format: format)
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
        sinceUtc: String?,
        format: NmsResponseFormat?
    ) {
        if let includeUpcomingHours {
            items.append(URLQueryItem(name: "includeUpcomingHours", value: String(includeUpcomingHours)))
        }
        if let includeExpired {
            items.append(URLQueryItem(name: "includeExpired", value: includeExpired ? "true" : "false"))
        }
        if let sinceUtc, !sinceUtc.isEmpty {
            items.append(URLQueryItem(name: "since", value: sinceUtc))
        }
        if let format {
            items.append(URLQueryItem(name: "format", value: format.rawValue))
        }
    }

    private func fetchRawConditional(
        url: URL,
        method: String,
        body: Data?,
        ifNoneMatch: String?,
        timeoutInterval: TimeInterval = 12,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsRawFetchResult {
        var baseReq = URLRequest(url: url)
        baseReq.httpMethod = method
        baseReq.timeoutInterval = timeoutInterval
        if let ifNoneMatch, !ifNoneMatch.isEmpty {
            baseReq.setValue(ifNoneMatch, forHTTPHeaderField: "If-None-Match")
        }
        if let body {
            baseReq.setValue("application/json", forHTTPHeaderField: "Content-Type")
            baseReq.httpBody = body
        }
        let (data, http) = try await sendAuthorized(baseReq, authorizer: authorizer)
        let freshness = NmsHeaderFreshness.parse(from: http)
        if http.statusCode == 304 {
            return .notModified(freshness: freshness)
        }
        guard (200...299).contains(http.statusCode) else {
            throw parseErrorEnvelope(response: http, data: data)
        }
        return .ok(body: data, freshness: freshness)
    }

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
