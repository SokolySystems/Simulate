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
    /// Reported from v0.3.0.
    public let authRequired: Bool?
    /// Legacy optional audience field from pre-OIDC relays.
    public let audience: String?
    public let leidosConfigured: Bool
    public let leidosHost: String?
}

/// Errors raised when requesting briefings from `sokoly-cloud` `leidos-relay`.
public enum BriefingClientError: Error, LocalizedError, Equatable, Sendable {
    case invalidRelayURL(String)
    case unauthorized
    /// Passkey sign-in is the only way in and nobody is signed in.
    case signInRequired
    case authenticationRequired(String)
    case pilotVendorNotAuthorized(message: String)
    case leidosNotConfigured
    /// `503 auth_unavailable`: relay could not reach OIDC JWKS keys; retry without signing out.
    case authUnavailable(retryAfterSecs: Int?, message: String)
    case serverError(statusCode: Int, code: String, message: String)
    case transportError(String)
    case invalidResponse(String)

    public var errorDescription: String? {
        switch self {
        case let .invalidRelayURL(raw):
            return "Invalid Briefing Relay URL: \(raw)"
        case .signInRequired:
            return "Sign in with your passkey to continue."
        case let .authenticationRequired(detail):
            return detail
        case .unauthorized:
            return "The briefing server did not accept this device's credential (401). Check the device credential (Shortcuts: Briefing Credential Status) or ask the operator for a new one."
        case let .pilotVendorNotAuthorized(message):
            return "Flight Service pilot authorization required: \(message) Open your Flight Service Account → Service Provider Authorization to authorize Sokoly Cloud, or enable non-retained demo mode."
        case .leidosNotConfigured:
            return "Flight Service upstream is not configured on the relay server."
        case let .authUnavailable(retryAfter, message):
            let wait = retryAfter.map { " Retry after \($0)s." } ?? ""
            return "Sign-in keys are temporarily unavailable on the relay (503 · auth_unavailable): \(message).\(wait)"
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
    private let environment: FlightDeckEnvironment

    public init(
        session: URLSession = .shared,
        summarizer: any BriefingSummaryProvider = RustBriefingSummarizer(),
        environment: FlightDeckEnvironment? = nil
    ) {
        self.session = session
        self.summarizer = summarizer
        self.environment = environment ?? FlightDeckBuildGate.resolveEnvironment()
    }

    private func requireValidatedBaseURL(_ settings: BriefingRelaySettings) throws -> URL {
        guard let base = settings.normalizedBaseURL,
              (try? FlightDeckBuildGate.validateRelayURL(base, for: environment)) != nil else {
            throw BriefingClientError.invalidRelayURL(settings.baseURLString)
        }
        return base
    }

    /// Calls `GET /healthz` to confirm relay connectivity and upstream Leidos readiness.
    public func checkHealth(settings: BriefingRelaySettings) async throws -> RelayHealthStatus {
        let base = try requireValidatedBaseURL(settings)
        let url = base.appendingPathComponent("healthz")
        var req = URLRequest(url: url)
        req.httpMethod = "GET"
        req.timeoutInterval = 12
        let (data, response) = try await performRequest(req)
        guard let http = response as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
            let http = response as? HTTPURLResponse
            let code = http?.statusCode ?? 0
            let retryAfter = http?.value(forHTTPHeaderField: "Retry-After")
                .flatMap { Int($0.trimmingCharacters(in: .whitespaces)) }
            throw parseErrorEnvelope(statusCode: code, data: data, retryAfterSecs: retryAfter)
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
        let base = try requireValidatedBaseURL(settings)
        let depUnix = Int64(Date().timeIntervalSince1970) + Int64(settings.departureLeadMinutes) * 60
        let ngbSpec = try Self.routePayload(draft: draft, settings: settings, departureUnix: depUnix, includeNgbType: true)
        let pdfSpec = try Self.routePayload(draft: draft, settings: settings, departureUnix: depUnix, includeNgbType: false)
        guard let depUtc = ngbSpec.body["departureInstant"] as? String else {
            throw BriefingClientError.invalidResponse("Rust route briefing payload omitted departureInstant")
        }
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
        let base = try requireValidatedBaseURL(settings)
        let normalizedFix = AviationPhoneticParser.normalizeIdentifier(fixName)
        guard !normalizedFix.isEmpty else {
            throw BriefingClientError.serverError(
                statusCode: 400,
                code: "bad_request",
                message: "Location identifier must not be empty"
            )
        }
        let effectiveRadius = min(max(radiusNm ?? settings.areaRadiusNm, 2), 100)
        let depUnix = Int64(Date().timeIntervalSince1970) + Int64(settings.departureLeadMinutes) * 60
        let ngbSpec = try Self.areaPayload(
            fixName: normalizedFix, radiusNm: effectiveRadius, aircraft: aircraft,
            settings: settings, departureUnix: depUnix, includeNgbType: true
        )
        let pdfSpec = try Self.areaPayload(
            fixName: normalizedFix, radiusNm: effectiveRadius, aircraft: aircraft,
            settings: settings, departureUnix: depUnix, includeNgbType: false
        )
        guard let depUtc = ngbSpec.body["departureInstant"] as? String else {
            throw BriefingClientError.invalidResponse("Rust area briefing payload omitted departureInstant")
        }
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

    /// Builds the JSON payload and optional `X-Leidos-Web-User` header for route briefings via Rust `icao-fpl`.
    static func routePayload(
        draft: CurrentRouteBriefingDraft,
        settings: BriefingRelaySettings,
        departureUnix: Int64,
        includeNgbType: Bool
    ) throws -> (body: [String: Any], headerWebUserName: String) {
        let eetMinutes = parseIsoDurationMinutes(draft.flightDurationIso)
        let depToken = draft.departure.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let destToken = draft.destination.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let tail = draft.aircraftTailNumber.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let acType = draft.aircraftType.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let plan = IcaoFlightPlan(
            aircraftId: .registration(tail.isEmpty ? "N172SP" : tail),
            flightRules: draft.flightRules == .ifr ? .ifr : .vfr,
            flightType: .G,
            aircraftCount: 1,
            aircraftType: .icao(acType.isEmpty ? "C172" : acType),
            wakeTurbulence: .light,
            equipment10a: ComNavEquipment(),
            surveillance10b: SurveillanceEquipment(),
            departure: depToken.isEmpty ? nil : .airportIdentifier(depToken),
            departureSchedule: DepartureSchedule(departureUtcUnix: departureUnix),
            cruisingSpeed: .knots(UInt16(clamping: max(draft.speedKt, 1))),
            cruisingLevel: .altitudeHundredsFt(UInt16(clamping: max(draft.altitudeFt, 0) / 100)),
            routeRaw: draft.routeString.isEmpty ? "DCT" : draft.routeString,
            destination: destToken.isEmpty ? nil : .airportIdentifier(destToken),
            totalEet: DurationHm(totalMinutes: eetMinutes),
            etaUtcUnix: nil,
            alternate1: nil,
            alternate2: nil,
            field18: Field18(),
            supplementary: SupplementaryInfo(),
            pilotData: PilotContact()
        )
        var body = try FplBridge.buildBriefingPayload(.route(
            plan: plan,
            corridorWidthNm: UInt16(clamping: settings.corridorWidthNm),
            notABriefing: settings.notABriefing,
            webUserName: settings.webUserName,
            includeNgbType: includeNgbType,
            nowUnix: departureUnix
        ))
        if settings.planType != .icao {
            body["type"] = settings.planType.rawValue
        }
        let headerUser = (!settings.notABriefing && !settings.webUserName.isEmpty) ? settings.webUserName : ""
        return (body, headerUser)
    }

    private static func parseIsoDurationMinutes(_ iso: String) -> UInt16 {
        let up = iso.uppercased()
        guard up.hasPrefix("PT") else { return 60 }
        var body = up.dropFirst(2)
        var hours = 0
        if let hIdx = body.firstIndex(of: "H") {
            hours = Int(body[..<hIdx]) ?? 0
            body = body[body.index(after: hIdx)...]
        }
        var mins = 0
        if let mIdx = body.firstIndex(of: "M") {
            mins = Int(body[..<mIdx]) ?? 0
        }
        return UInt16(clamping: max(hours * 60 + mins, 1))
    }

    /// Builds the JSON payload and optional `X-Leidos-Web-User` header for area briefings via Rust `icao-fpl`.
    static func areaPayload(
        fixName: String,
        radiusNm: Int,
        aircraft: UserAircraftProfile,
        settings: BriefingRelaySettings,
        departureUnix: Int64,
        includeNgbType: Bool
    ) throws -> (body: [String: Any], headerWebUserName: String) {
        let vehicle = aircraft.toUserVehicle(ownerUserId: settings.webUserName.isEmpty ? "local-draft-user" : settings.webUserName)
        let body = try FplBridge.buildBriefingPayload(.area(
            fixName: fixName,
            radiusNm: UInt16(clamping: radiusNm),
            vehicle: vehicle,
            notABriefing: settings.notABriefing,
            webUserName: settings.webUserName,
            includeNgbType: includeNgbType,
            departureUtcUnix: departureUnix
        ))
        let headerUser = (!settings.notABriefing && !settings.webUserName.isEmpty) ? settings.webUserName : ""
        return (body, headerUser)
    }

    // MARK: - ICAO Flight Plan Filing & Reconciliation (Groups C, D, H-03)

    /// Executes a validated `FilingCommand` through Rust `icao-fpl::protocol` (`prepare_wire_request` -> HTTP -> `apply_wire_response`).
    public func executeFilingCommand(
        _ command: FilingCommand,
        record: FlightPlanRecord,
        authGate: AuthSessionGate,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async throws -> FlightPlanRecord {
        let base = try requireValidatedBaseURL(settings)
        let wireReq: WireRequest
        do {
            wireReq = try FplBridge.prepareWireRequest(
                command: command,
                authGate: authGate,
                nowUnix: nowUnix
            )
        } catch let FplBridgeError.rust(code, message) where code == "AuthError" {
            throw BriefingClientError.authenticationRequired(message)
        }

        let url = wireReq.path.split(separator: "/").reduce(base) { partial, segment in
            partial.appendingPathComponent(String(segment))
        }
        let req = makeWireURLRequest(
            url: url,
            wireRequest: wireReq,
            webUserName: settings.webUserName,
            timeout: 55
        )
        let (resData, statusCode, retryAfter) = try await sendAuthorized(req, authorizer: authorizer)
        guard (200...299).contains(statusCode) else {
            throw parseErrorEnvelope(statusCode: statusCode, data: resData, retryAfterSecs: retryAfter)
        }
        return try FplBridge.applyWireResponse(
            record: record,
            command: command,
            responseData: resData,
            nowUnix: nowUnix
        )
    }

    /// Files a validated `Draft` `FlightPlanRecord` through the relay via Rust `icao_fpl::protocol` (H-03).
    public func fileFlightPlan(
        record: FlightPlanRecord,
        authGate: AuthSessionGate,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async throws -> FlightPlanRecord {
        try await executeFilingCommand(
            .file(record: record),
            record: record,
            authGate: authGate,
            settings: settings,
            authorizer: authorizer,
            nowUnix: nowUnix
        )
    }

    /// Amends, activates, cancels, or closes a filed flight plan via Rust `icao_fpl::protocol`.
    public func transitionFlightPlan(
        record: FlightPlanRecord,
        action: FilingAction,
        authGate: AuthSessionGate,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async throws -> FlightPlanRecord {
        let cmd: FilingCommand
        switch action {
        case .file:
            cmd = .file(record: record)
        case let .amend(proposedPlan):
            cmd = .amend(record: record, proposedPlan: proposedPlan)
        case let .activate(departureUtcUnix):
            cmd = .activate(record: record, departureUtcUnix: departureUtcUnix)
        case .cancel:
            cmd = .cancel(record: record)
        case let .close(arrivalLocation):
            cmd = .close(record: record, arrivalLocation: arrivalLocation)
        case .markAtcControlled, .applyClockTick:
            return try FplBridge.applyLifecycle(record: record, action: action, nowUnix: nowUnix)
        }
        return try await executeFilingCommand(
            cmd,
            record: record,
            authGate: authGate,
            settings: settings,
            authorizer: authorizer,
            nowUnix: nowUnix
        )
    }

    /// Fetches the latest remote snapshot & status from the relay and reconciles external amendments (`D-01..D-03`).
    public func fetchFlightPlan(
        record: FlightPlanRecord,
        authGate: AuthSessionGate,
        settings: BriefingRelaySettings,
        authorizer: any RelayAuthorizationProvider,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async throws -> FlightPlanRecord {
        try await executeFilingCommand(
            .fetch(record: record),
            record: record,
            authGate: authGate,
            settings: settings,
            authorizer: authorizer,
            nowUnix: nowUnix
        )
    }

    /// Reconciles an external FS21/ATC amendment JSON snapshot via Rust 3-way merge (`D-01..D-03`).
    public func reconcileExternalAmendment(
        record: FlightPlanRecord,
        remotePlan: IcaoFlightPlan,
        remoteMeta: FiledPlanMeta? = nil,
        authGate: AuthSessionGate,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) throws -> FlightPlanRecord {
        try enforceAuthGate(authGate, nowUnix: nowUnix)
        return try FplBridge.reconcileExternal(
            record: record,
            remotePlan: remotePlan,
            remoteMeta: remoteMeta,
            nowUnix: nowUnix
        )
    }

    private func enforceAuthGate(_ gate: AuthSessionGate, nowUnix: Int64) throws {
        switch gate {
        case .signedOut:
            throw BriefingClientError.authenticationRequired(
                "Sign in with your OIDC account before filing or managing flight plans."
            )
        case let .authenticated(_, expiresAtUnix):
            if let exp = expiresAtUnix, exp <= nowUnix {
                throw BriefingClientError.authenticationRequired(
                    "Your OIDC session has expired. Sign in again before filing or managing flight plans."
                )
            }
        }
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
        let (data, statusCode, retryAfter) = try await sendAuthorized(req, authorizer: authorizer)
        guard (200...299).contains(statusCode) else {
            throw parseErrorEnvelope(statusCode: statusCode, data: data, retryAfterSecs: retryAfter)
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
        let (data, statusCode, retryAfter) = try await sendAuthorized(req, authorizer: authorizer)
        guard (200...299).contains(statusCode) else {
            throw parseErrorEnvelope(statusCode: statusCode, data: data, retryAfterSecs: retryAfter)
        }
        guard data.starts(with: Data("%PDF-".utf8)) else {
            throw BriefingClientError.invalidResponse("Relay PDF response did not begin with %PDF-")
        }
        return data
    }

    private func makeWireURLRequest(
        url: URL,
        wireRequest: WireRequest,
        webUserName: String,
        timeout: TimeInterval
    ) -> URLRequest {
        var req = URLRequest(url: url)
        req.httpMethod = wireRequest.method.rawValue
        req.timeoutInterval = timeout
        if wireRequest.method == .post {
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = wireRequest.bodyData
        }
        let trimmedUser = webUserName.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmedUser.isEmpty {
            req.setValue(trimmedUser, forHTTPHeaderField: "X-Leidos-Web-User")
        }
        return req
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

    /// Authorizes and sends `base`; one 401 is retried when the authorizer asks for it.
    private func sendAuthorized(
        _ base: URLRequest,
        authorizer: any RelayAuthorizationProvider
    ) async throws -> (Data, Int, Int?) {
        var retried = false
        while true {
            var req = base
            try await authorizer.authorize(&req)
            let (data, response) = try await performRequest(req)
            let http = response as? HTTPURLResponse
            let statusCode = http?.statusCode ?? 0
            if statusCode == 401, !retried, authorizer.retriesOnUnauthorized {
                retried = true
                await authorizer.didReceiveUnauthorized()
                continue
            }
            let retryAfter = http?.value(forHTTPHeaderField: "Retry-After")
                .flatMap { Int($0.trimmingCharacters(in: .whitespaces)) }
            return (data, statusCode, retryAfter)
        }
    }

    private func performRequest(_ req: URLRequest) async throws -> (Data, URLResponse) {
        do {
            return try await session.data(for: req)
        } catch {
            throw BriefingClientError.transportError(error.localizedDescription)
        }
    }

    private func parseErrorEnvelope(
        statusCode: Int,
        data: Data,
        retryAfterSecs: Int? = nil
    ) -> BriefingClientError {
        if statusCode == 401 {
            return .unauthorized
        }
        if let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
           let err = root["error"] as? [String: Any] {
            let code = (err["code"] as? String) ?? "error"
            let msg = (err["message"] as? String) ?? "HTTP \(statusCode)"
            if code == "auth_unavailable" {
                return .authUnavailable(retryAfterSecs: retryAfterSecs, message: msg)
            }
            if statusCode == 503 {
                return .leidosNotConfigured
            }
            if statusCode == 403 || code == "pilot_vendor_not_authorized" {
                return .pilotVendorNotAuthorized(message: msg)
            }
            return .serverError(statusCode: statusCode, code: code, message: msg)
        }
        if statusCode == 503 {
            return .leidosNotConfigured
        }
        if statusCode == 403 {
            return .pilotVendorNotAuthorized(message: "Vendor is not authorized on pilot account")
        }
        let raw = String(data: data, encoding: .utf8) ?? "HTTP \(statusCode)"
        return .serverError(statusCode: statusCode, code: "http_error", message: raw)
    }

}
