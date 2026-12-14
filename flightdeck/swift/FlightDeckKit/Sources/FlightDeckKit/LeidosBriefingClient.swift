import Foundation
@_exported import FlightDeckAuth

/// Health check snapshot returned by `GET /healthz` on `sokoly-cloud` `leidos-relay`.
public struct RelayHealthStatus: Decodable, Equatable, Sendable {
    public let status: String
    public let service: String
    public let version: String
    public let authMode: String
    /// Reported by relays older than v0.3.0 (stub token auth).
    public let stubTokenRequired: Bool?
    /// Reported from v0.3.0 (aerocred).
    public let authRequired: Bool?
    /// The relay's aerocred audience, from v0.3.0.
    public let audience: String?
    public let leidosConfigured: Bool
    public let leidosHost: String?
}

/// Errors raised when requesting briefings from `sokoly-cloud` `leidos-relay`.
public enum BriefingClientError: Error, LocalizedError, Equatable, Sendable {
    case invalidRelayURL(String)
    case signInRequired
    case unauthorized
    case pilotVendorNotAuthorized(message: String)
    case leidosNotConfigured
    case serverError(statusCode: Int, code: String, message: String)
    case transportError(String)
    case invalidResponse(String)

    public var errorDescription: String? {
        switch self {
        case let .invalidRelayURL(raw):
            return "Invalid Briefing Relay URL: \(raw)"
        case .signInRequired:
            return "Sign in with your passkey in Account to fetch briefings."
        case .unauthorized:
            return "Your session expired or is unauthorized (401). Sign in again with your passkey."
        case let .pilotVendorNotAuthorized(message):
            return "Leidos pilot authorization required: \(message) Open 1800wxbrief.com → Account → Service Provider Authorization to authorize Sokoly Cloud, or enable non-retained demo mode."
        case .leidosNotConfigured:
            return "Leidos upstream is not configured on the relay server."
        case let .serverError(statusCode, code, message):
            return "Briefing request failed (\(statusCode) · \(code)): \(message)"
        case let .transportError(detail):
            return "Network error contacting briefing relay: \(detail)"
        case let .invalidResponse(detail):
            return "Invalid response from briefing relay: \(detail)"
        }
    }
}

/// Async client talking to `sokoly-cloud` `leidos-relay` for official Leidos PDF + structured NGB hazards.
public struct LeidosBriefingClient: Sendable {
    private let session: URLSession
    private let summarizer: any BriefingSummaryProvider

    public init(
        session: URLSession = .shared,
        summarizer: any BriefingSummaryProvider = RuleBasedBriefingSummarizer()
    ) {
        self.session = session
        self.summarizer = summarizer
    }

    /// Calls `GET /healthz` to confirm relay connectivity and upstream Leidos readiness.
    public func checkHealth(settings: BriefingRelaySettings) async throws -> RelayHealthStatus {
        guard let base = settings.normalizedBaseURL else {
            throw BriefingClientError.invalidRelayURL(settings.baseURLString)
        }
        let url = base.appendingPathComponent("healthz")
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.timeoutInterval = 12
        let (data, response) = try await performRequest(req)
        guard let http = response as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
            let code = (response as? HTTPURLResponse)?.statusCode ?? 0
            throw parseErrorEnvelope(statusCode: code, data: data)
        }
        do {
            return try JSONDecoder().decode(RelayHealthStatus.self, from: data)
        } catch {
            throw BriefingClientError.invalidResponse(error.localizedDescription)
        }
    }

    /// The two relay requests behind one briefing. Both share one departure instant so the
    /// structured `NGB` result and the official `NGBV2` PDF describe the same briefing.
    public struct BriefingRequestPlan: Sendable {
        public let kind: BriefingKind
        public let tailNumber: String
        public let aircraftType: String
        public let flightRules: BriefingFlightRules
        public let departureUtc: String
        let ngbUrl: URL
        let ngbBody: Data
        let ngbWebUserName: String
        let pdfUrl: URL
        let pdfBody: Data
        let pdfWebUserName: String
    }

    /// Plans a route briefing for the active flight plan (no network access).
    public func planRouteBriefing(
        draft: CurrentRouteBriefingDraft,
        settings: BriefingRelaySettings
    ) throws -> BriefingRequestPlan {
        guard let base = settings.normalizedBaseURL else {
            throw BriefingClientError.invalidRelayURL(settings.baseURLString)
        }
        let depUtc = Self.leidosDepartureUtc(leadMinutes: settings.departureLeadMinutes)
        let ngbSpec = Self.routePayload(draft: draft, settings: settings, departureUtc: depUtc, includeNgbType: true)
        let pdfSpec = Self.routePayload(draft: draft, settings: settings, departureUtc: depUtc, includeNgbType: false)
        return BriefingRequestPlan(
            kind: .route(
                departure: draft.departure,
                destination: draft.destination,
                routeString: draft.routeString,
                corridorWidthNm: settings.corridorWidthNm
            ),
            tailNumber: draft.aircraftTailNumber,
            aircraftType: draft.aircraftType,
            flightRules: draft.flightRules,
            departureUtc: depUtc,
            ngbUrl: base.appendingPathComponent("v1/leidos/briefings/route"),
            ngbBody: try JSONSerialization.data(withJSONObject: ngbSpec.body),
            ngbWebUserName: ngbSpec.headerWebUserName,
            pdfUrl: base.appendingPathComponent("v1/leidos/briefings/route/pdf"),
            pdfBody: try JSONSerialization.data(withJSONObject: pdfSpec.body),
            pdfWebUserName: pdfSpec.headerWebUserName
        )
    }

    /// Plans an area briefing for a fix (`N51`, `KDOV`) (no network access).
    public func planAreaBriefing(
        fixName: String,
        radiusNm: Int? = nil,
        aircraft: UserAircraftProfile,
        settings: BriefingRelaySettings
    ) throws -> BriefingRequestPlan {
        guard let base = settings.normalizedBaseURL else {
            throw BriefingClientError.invalidRelayURL(settings.baseURLString)
        }
        let normalizedFix = AviationPhoneticParser.normalizeIdentifier(fixName)
        guard !normalizedFix.isEmpty else {
            throw BriefingClientError.serverError(
                statusCode: 400,
                code: "bad_request",
                message: "Location identifier must not be empty"
            )
        }
        let effectiveRadius = min(max(radiusNm ?? settings.areaRadiusNm, 2), 100)
        let depUtc = Self.leidosDepartureUtc(leadMinutes: settings.departureLeadMinutes)
        let ngbSpec = Self.areaPayload(
            fixName: normalizedFix, radiusNm: effectiveRadius, aircraft: aircraft,
            settings: settings, departureUtc: depUtc, includeNgbType: true
        )
        let pdfSpec = Self.areaPayload(
            fixName: normalizedFix, radiusNm: effectiveRadius, aircraft: aircraft,
            settings: settings, departureUtc: depUtc, includeNgbType: false
        )
        return BriefingRequestPlan(
            kind: .area(fixName: normalizedFix, radiusNm: effectiveRadius),
            tailNumber: aircraft.tailNumber,
            aircraftType: aircraft.icaoType,
            flightRules: aircraft.defaultFlightRules,
            departureUtc: depUtc,
            ngbUrl: base.appendingPathComponent("v1/leidos/briefings/area"),
            ngbBody: try JSONSerialization.data(withJSONObject: ngbSpec.body),
            ngbWebUserName: ngbSpec.headerWebUserName,
            pdfUrl: base.appendingPathComponent("v1/leidos/briefings/area/pdf"),
            pdfBody: try JSONSerialization.data(withJSONObject: pdfSpec.body),
            pdfWebUserName: pdfSpec.headerWebUserName
        )
    }

    /// Fetches the structured `NGB` result only (about 1 s); the bundle has no PDF.
    public func fetchNgb(
        _ plan: BriefingRequestPlan,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> LeidosBriefingBundle {
        let envelope = try await fetchNgbEnvelope(plan, authorizer: authorizer)
        return buildBundle(plan: plan, ngbEnvelope: envelope, pdfData: nil)
    }

    /// Fetches the official `NGBV2` PDF (8-11 s against Leidos).
    public func fetchPdf(
        _ plan: BriefingRequestPlan,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> Data {
        try await postJsonForPdf(
            url: plan.pdfUrl,
            bodyData: plan.pdfBody,
            authorizer: authorizer,
            webUserName: plan.pdfWebUserName
        )
    }

    /// Fetches `NGB` and the PDF concurrently and waits for both (Siri, which speaks once).
    /// A failed PDF leaves `pdfData` nil; a failed `NGB` fails the briefing.
    public func fetchComplete(
        _ plan: BriefingRequestPlan,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> LeidosBriefingBundle {
        async let pdfTask = fetchPdf(plan, authorizer: authorizer)
        let ngbEnvelope = try await fetchNgbEnvelope(plan, authorizer: authorizer)
        let pdfData = try? await pdfTask
        return buildBundle(plan: plan, ngbEnvelope: ngbEnvelope, pdfData: pdfData)
    }

    /// Fetches both `NGB` structured hazards and `NGBV2` official PDF concurrently for the active route.
    public func fetchRouteBriefing(
        draft: CurrentRouteBriefingDraft,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> LeidosBriefingBundle {
        try await fetchComplete(planRouteBriefing(draft: draft, settings: settings), authorizer: authorizer)
    }

    /// Fetches both `NGB` structured hazards and `NGBV2` official PDF concurrently for an area fix (`N51`, `KDOV`).
    public func fetchAreaBriefing(
        fixName: String,
        radiusNm: Int? = nil,
        aircraft: UserAircraftProfile,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> LeidosBriefingBundle {
        let plan = try planAreaBriefing(fixName: fixName, radiusNm: radiusNm, aircraft: aircraft, settings: settings)
        return try await fetchComplete(plan, authorizer: authorizer)
    }

    private func fetchNgbEnvelope(
        _ plan: BriefingRequestPlan,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> [String: Any] {
        let data = try await postJsonForJsonData(
            url: plan.ngbUrl,
            bodyData: plan.ngbBody,
            authorizer: authorizer,
            webUserName: plan.ngbWebUserName
        )
        return try decodeJsonObject(data)
    }

    // MARK: - Internals

    /// Builds the JSON payload and optional `X-Leidos-Web-User` header for route briefings,
    /// omitting `aircraftIdentifier` and `webUserName` when `notABriefing` is `true` per Leidos `WebService.xml`.
    static func routePayload(
        draft: CurrentRouteBriefingDraft,
        settings: BriefingRelaySettings,
        departureUtc: String,
        includeNgbType: Bool
    ) -> (body: [String: Any], headerWebUserName: String) {
        var body: [String: Any] = [
            "type": settings.planType.rawValue,
            "flightRules": draft.flightRules.rawValue,
            "aircraftType": draft.aircraftType,
            "departure": draft.departure,
            "destination": draft.destination,
            "departureInstant": departureUtc,
            "flightDuration": draft.flightDurationIso,
            "route": draft.routeString,
            "altitude": ["kind": "feet", "value": draft.altitudeFt],
            "speed": ["kind": "knots", "value": draft.speedKt],
            "routeCorridorWidth": settings.corridorWidthNm,
            "notABriefing": settings.notABriefing,
            "includeCodedMessages": true,
        ]
        if !settings.notABriefing {
            body["aircraftIdentifier"] = draft.aircraftTailNumber
            if !settings.webUserName.isEmpty {
                body["webUserName"] = settings.webUserName
            }
        }
        if includeNgbType {
            body["briefingType"] = "NGB"
        }
        let headerUser = (!settings.notABriefing && !settings.webUserName.isEmpty) ? settings.webUserName : ""
        return (body, headerUser)
    }

    /// Builds the JSON payload and optional `X-Leidos-Web-User` header for area briefings,
    /// omitting `aircraftIdentifier` and `webUserName` when `notABriefing` is `true` per Leidos `WebService.xml`.
    static func areaPayload(
        fixName: String,
        radiusNm: Int,
        aircraft: UserAircraftProfile,
        settings: BriefingRelaySettings,
        departureUtc: String,
        includeNgbType: Bool
    ) -> (body: [String: Any], headerWebUserName: String) {
        var body: [String: Any] = [
            "fixName": fixName,
            "departureInstant": departureUtc,
            "briefingRadius": radiusNm,
            "notABriefing": settings.notABriefing,
            "includeCodedMessages": true,
        ]
        if !settings.notABriefing {
            body["aircraftIdentifier"] = aircraft.tailNumber
            if !settings.webUserName.isEmpty {
                body["webUserName"] = settings.webUserName
            }
        }
        if includeNgbType {
            body["briefingType"] = "NGB"
        }
        let headerUser = (!settings.notABriefing && !settings.webUserName.isEmpty) ? settings.webUserName : ""
        return (body, headerUser)
    }

    private func buildBundle(
        plan: BriefingRequestPlan,
        ngbEnvelope: [String: Any],
        pdfData: Data?
    ) -> LeidosBriefingBundle {
        let kind = plan.kind
        let tailNumber = plan.tailNumber
        let aircraftType = plan.aircraftType
        let flightRules = plan.flightRules
        let departureUtc = plan.departureUtc
        let ngbDict = ngbEnvelope["ngb"] as? [String: Any] ?? [:]
        let items = LeidosNgbParser.parseAttentionItems(
            from: ngbDict,
            context: NgbParseContext(keyAirports: kind.keyAirports, flightRules: flightRules)
        )
        let digest = summarizer.summarize(kind: kind, tailNumber: tailNumber, items: items)
        let briefingId = ngbEnvelope["briefingIdentifier"] as? String
        let latencyMs = (ngbEnvelope["upstreamLatencyMs"] as? NSNumber)?.uint64Value ?? 0

        return LeidosBriefingBundle(
            kind: kind,
            aircraftTailNumber: tailNumber,
            aircraftType: aircraftType,
            flightRules: flightRules,
            departureInstantUtc: departureUtc,
            briefingIdentifier: briefingId,
            pdfData: pdfData,
            simpleText: ngbEnvelope["simpleText"] as? String,
            attentionItems: items,
            digest: digest,
            upstreamLatencyMs: latencyMs
        )
    }

    private func postJsonForJsonData(
        url: URL,
        bodyData: Data,
        authorizer: any RelayAuthorizationProvider,
        webUserName: String
    ) async throws -> Data {
        let req = makePostRequest(
            url: url,
            bodyData: bodyData,
            webUserName: webUserName,
            timeout: 55
        )
        let (data, statusCode) = try await sendAuthorized(req, authorizer: authorizer)
        guard (200...299).contains(statusCode) else {
            throw parseErrorEnvelope(statusCode: statusCode, data: data)
        }
        return data
    }

    private func decodeJsonObject(_ data: Data) throws -> [String: Any] {
        guard let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            throw BriefingClientError.invalidResponse("Expected JSON object from briefing relay")
        }
        return obj
    }

    private func postJsonForPdf(
        url: URL,
        bodyData: Data,
        authorizer: any RelayAuthorizationProvider,
        webUserName: String
    ) async throws -> Data {
        let req = makePostRequest(
            url: url,
            bodyData: bodyData,
            webUserName: webUserName,
            timeout: 70
        )
        let (data, statusCode) = try await sendAuthorized(req, authorizer: authorizer)
        guard (200...299).contains(statusCode) else {
            throw parseErrorEnvelope(statusCode: statusCode, data: data)
        }
        guard data.starts(with: Data("%PDF-".utf8)) else {
            throw BriefingClientError.invalidResponse("Relay PDF response did not begin with %PDF-")
        }
        return data
    }

    private func makePostRequest(
        url: URL,
        bodyData: Data,
        webUserName: String,
        timeout: TimeInterval
    ) -> URLRequest {
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.timeoutInterval = timeout
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let trimmedUser = webUserName.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmedUser.isEmpty {
            req.setValue(trimmedUser, forHTTPHeaderField: "X-Leidos-Web-User")
        }
        req.httpBody = bodyData
        return req
    }

    /// Authorizes and sends `base`. aerocred nonces are single use, so every attempt
    /// is authorized afresh; one 401 is retried when the authorizer asks for it.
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
            throw BriefingClientError.transportError(error.localizedDescription)
        }
    }

    private func parseErrorEnvelope(statusCode: Int, data: Data) -> BriefingClientError {
        if statusCode == 401 {
            return .unauthorized
        }
        if statusCode == 503 {
            return .leidosNotConfigured
        }
        if let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let err = root["error"] as? [String: Any] {
            let code = (err["code"] as? String) ?? "error"
            let msg = (err["message"] as? String) ?? "HTTP \(statusCode)"
            if statusCode == 403 || code == "pilot_vendor_not_authorized" {
                return .pilotVendorNotAuthorized(message: msg)
            }
            return .serverError(statusCode: statusCode, code: code, message: msg)
        }
        if statusCode == 403 {
            return .pilotVendorNotAuthorized(message: "Vendor is not authorized on pilot account")
        }
        let raw = String(data: data, encoding: .utf8) ?? "HTTP \(statusCode)"
        return .serverError(statusCode: statusCode, code: "http_error", message: raw)
    }

    private static func leidosDepartureUtc(leadMinutes: Int) -> String {
        let target = Date().addingTimeInterval(TimeInterval(leadMinutes * 60))
        let fmt = ISO8601DateFormatter()
        fmt.formatOptions = [.withInternetDateTime]
        fmt.timeZone = TimeZone(secondsFromGMT: 0)
        return fmt.string(from: target)
    }
}
