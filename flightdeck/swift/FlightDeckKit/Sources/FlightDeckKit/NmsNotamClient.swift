import Foundation
@_exported import FlightDeckAuth

/// Health snapshot returned by `GET /v1/nms/healthz` on `sokoly-cloud` `nms-relay`.
public struct NmsRelayHealthStatus: Decodable, Equatable, Sendable {
    public let status: String
    public let service: String?
    public let version: String?
    public let authMode: String?
    public let authRequired: Bool?
    public let audience: String?
    public let purpose: String?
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

/// Provisional JSON mirror of a `world-notices` notice (`SurfaceClosureNotice`, `SuaActivationNotice`, or `TfrNotice`).
///
/// Keys follow `world_notices::*Key::parse` string rules (`id` omits any leading `"!"` from `notam_id`).
public struct NmsWorldNoticeMirror: Decodable, Equatable, Sendable {
    public let id: String?
    public let kind: String?
    public let facility: String?
    public let element: String?
    public let runway: String?
    public let status: String?
    public let airspace: String?
    public let valid: NmsValidityWindowMirror?
    public let cancelled: Bool?
}

/// Single NOTAM item returned by `nms-relay`.
public struct NmsNotamItem: Decodable, Equatable, Sendable {
    public let notamId: String?
    public let facility: String?
    public let text: String?
    public let affectedAirspaceKey: String?
    public let worldNotice: NmsWorldNoticeMirror?

    enum CodingKeys: String, CodingKey {
        case notamId = "notam_id"
        case camelNotamId = "notamId"
        case facility
        case text
        case affectedAirspaceKey = "affected_airspace_key"
        case camelAffectedAirspaceKey = "affectedAirspaceKey"
        case worldNotice = "world_notice"
        case camelWorldNotice = "worldNotice"
    }

    public init(
        notamId: String? = nil,
        facility: String? = nil,
        text: String? = nil,
        affectedAirspaceKey: String? = nil,
        worldNotice: NmsWorldNoticeMirror? = nil
    ) {
        self.notamId = notamId
        self.facility = facility
        self.text = text
        self.affectedAirspaceKey = affectedAirspaceKey
        self.worldNotice = worldNotice
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        notamId = try c.decodeIfPresent(String.self, forKey: .notamId)
            ?? c.decodeIfPresent(String.self, forKey: .camelNotamId)
        facility = try c.decodeIfPresent(String.self, forKey: .facility)
        text = try c.decodeIfPresent(String.self, forKey: .text)
        affectedAirspaceKey = try c.decodeIfPresent(String.self, forKey: .affectedAirspaceKey)
            ?? c.decodeIfPresent(String.self, forKey: .camelAffectedAirspaceKey)
        worldNotice = try c.decodeIfPresent(NmsWorldNoticeMirror.self, forKey: .worldNotice)
            ?? c.decodeIfPresent(NmsWorldNoticeMirror.self, forKey: .camelWorldNotice)
    }
}

/// Collection response returned by NMS data endpoints (`/v1/nms/notams/*`).
public struct NmsNotamEnvelope: Decodable, Equatable, Sendable {
    public let items: [NmsNotamItem]
    public let count: Int?

    enum CodingKeys: String, CodingKey {
        case items
        case notams
        case count
    }

    public init(items: [NmsNotamItem], count: Int? = nil) {
        self.items = items
        self.count = count
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let decoded = try c.decodeIfPresent([NmsNotamItem].self, forKey: .items) {
            items = decoded
        } else {
            items = try c.decodeIfPresent([NmsNotamItem].self, forKey: .notams) ?? []
        }
        count = try c.decodeIfPresent(Int.self, forKey: .count)
    }
}

/// WGS-84 point along a route corridor query for `POST /v1/nms/notams/corridor`.
public struct NmsCorridorPoint: Codable, Equatable, Sendable {
    public let lat: Double
    public let lon: Double

    public init(lat: Double, lon: Double) {
        self.lat = lat
        self.lon = lon
    }
}

/// Body payload for `POST /v1/nms/notams/corridor`.
public struct NmsCorridorRequest: Encodable, Equatable, Sendable {
    public let points: [NmsCorridorPoint]
    public let widthNm: Double
    public let airspaceKeys: [String]?

    public init(points: [NmsCorridorPoint], widthNm: Double = 10.0, airspaceKeys: [String]? = nil) {
        self.points = points
        self.widthNm = widthNm
        self.airspaceKeys = airspaceKeys
    }
}

/// Errors raised when communicating with `sokoly-cloud` `nms-relay`.
public enum NmsClientError: Error, LocalizedError, Equatable, Sendable {
    case invalidRelayURL(String)
    case invalidFacilityCode(String)
    case unauthorized
    case serverError(statusCode: Int, code: String, message: String)
    case transportError(String)
    case invalidResponse(String)

    public var errorDescription: String? {
        switch self {
        case let .invalidRelayURL(raw):
            return "Invalid NMS Relay URL: \(raw)"
        case let .invalidFacilityCode(code):
            return "Invalid facility code for NMS lookup: \(code)"
        case .unauthorized:
            return "NMS relay rejected authorization (401). Ensure challenges come from /v1/nms/auth/challenge."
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
        let (data, response) = try await performRequest(req)
        let code = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200...299).contains(code) else {
            throw parseErrorEnvelope(statusCode: code, data: data)
        }
        do {
            return try JSONDecoder().decode(NmsRelayHealthStatus.self, from: data)
        } catch {
            throw NmsClientError.invalidResponse(error.localizedDescription)
        }
    }

    /// Calls `GET /v1/nms/notams/facility/{code}`.
    public func fetchFacilityNotams(
        facility code: String,
        airspaceKeys: [String] = [],
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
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
        appendAirspaceKeys(airspaceKeys, to: &comps)
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return try await fetchEnvelope(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `GET /v1/nms/notams/point`.
    public func fetchPointNotams(
        lat: Double,
        lon: Double,
        radiusNm: Double = 25.0,
        airspaceKeys: [String] = [],
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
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
        comps?.queryItems = items
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return try await fetchEnvelope(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `GET /v1/nms/notams/bbox`.
    public func fetchBboxNotams(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        airspaceKeys: [String] = [],
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
        let base = try requireBaseURL(settings)
        var comps = URLComponents(
            url: base.appendingPathComponent("v1/nms/notams/bbox"),
            resolvingAgainstBaseURL: false
        )
        var items = [
            URLQueryItem(name: "minLat", value: String(minLat)),
            URLQueryItem(name: "minLon", value: String(minLon)),
            URLQueryItem(name: "maxLat", value: String(maxLat)),
            URLQueryItem(name: "maxLon", value: String(maxLon)),
        ]
        if !airspaceKeys.isEmpty {
            items.append(URLQueryItem(name: "airspaceKeys", value: airspaceKeys.joined(separator: ",")))
        }
        comps?.queryItems = items
        guard let url = comps?.url else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return try await fetchEnvelope(url: url, method: "GET", body: nil, authorizer: authorizer)
    }

    /// Calls `POST /v1/nms/notams/corridor`.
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

    private func requireBaseURL(_ settings: BriefingRelaySettings) throws -> URL {
        guard let base = settings.normalizedBaseURL else {
            throw NmsClientError.invalidRelayURL(settings.baseURLString)
        }
        return base
    }

    private func appendAirspaceKeys(_ keys: [String], to comps: inout URLComponents?) {
        guard !keys.isEmpty else { return }
        comps?.queryItems = [URLQueryItem(name: "airspaceKeys", value: keys.joined(separator: ","))]
    }

    private func fetchEnvelope(
        url: URL,
        method: String,
        body: Data?,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> NmsNotamEnvelope {
        var baseReq = URLRequest(url: url)
        baseReq.httpMethod = method
        baseReq.timeoutInterval = 12
        if let body {
            baseReq.setValue("application/json", forHTTPHeaderField: "Content-Type")
            baseReq.httpBody = body
        }
        let (data, statusCode) = try await sendAuthorized(baseReq, authorizer: authorizer)
        guard (200...299).contains(statusCode) else {
            throw parseErrorEnvelope(statusCode: statusCode, data: data)
        }
        do {
            return try JSONDecoder().decode(NmsNotamEnvelope.self, from: data)
        } catch {
            throw NmsClientError.invalidResponse(error.localizedDescription)
        }
    }

    /// Authorizes every attempt with its own single-use `/v1/nms/auth/challenge` nonce, retrying once on 401.
    private func sendAuthorized(
        _ base: URLRequest,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (Data, Int) {
        var retried = false
        while true {
            var req = base
            try await authorizer.authorize(&req)
            let (data, response) = try await performRequest(req)
            let statusCode = (response as? HTTPURLResponse)?.statusCode ?? 0
            if statusCode == 401, !retried, authorizer.retriesOnUnauthorized {
                retried = true
                await authorizer.didReceiveUnauthorized()
                continue
            }
            return (data, statusCode)
        }
    }

    private func performRequest(_ req: URLRequest) async throws -> (Data, URLResponse) {
        do {
            return try await session.data(for: req)
        } catch {
            throw NmsClientError.transportError(error.localizedDescription)
        }
    }

    private func parseErrorEnvelope(statusCode: Int, data: Data) -> NmsClientError {
        if statusCode == 401 {
            return .unauthorized
        }
        if let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let err = root["error"] as? [String: Any] {
            let code = (err["code"] as? String) ?? "error"
            let msg = (err["message"] as? String) ?? "HTTP \(statusCode)"
            return .serverError(statusCode: statusCode, code: code, message: msg)
        }
        let raw = String(data: data, encoding: .utf8) ?? "HTTP \(statusCode)"
        return .serverError(statusCode: statusCode, code: "http_error", message: raw)
    }
}
