import Foundation
import Testing
@testable import FlightDeckAuth
@testable import FlightDeckKit

@Suite(.serialized)
struct NmsNotamClientTests {
    @Test("checkHealth calls GET /v1/nms/healthz and decodes live cache status fields")
    func checkHealthUsesNmsHealthz() async throws {
        let host = "nms-health.example.test"
        let seenPaths = LockedStringList()
        NmsMockURLProtocol.register(host: host) { request in
            seenPaths.append(request.url?.path ?? "")
            let body = #"""
            {
              "status": "ok",
              "service": "nms-relay",
              "version": "0.1.0",
              "nmsConfigured": true,
              "authMode": "aerocred",
              "activeNotamCount": 89009,
              "lastSyncUtc": "2026-12-16T08:00:00Z",
              "stale": false,
              "lastUpstreamError": null
            }
            """#
            return (200, [:], body)
        }
        defer { NmsMockURLProtocol.unregister(host: host) }

        let client = NmsNotamClient(session: NmsMockURLProtocol.session())
        let settings = BriefingRelaySettings(baseURLString: "https://\(host)")
        let health = try await client.checkHealth(settings: settings)

        #expect(seenPaths.all == ["/v1/nms/healthz"])
        #expect(health.status == "ok")
        #expect(health.service == "nms-relay")
        #expect(health.nmsConfigured)
        #expect(health.authMode == "aerocred")
        #expect(health.activeNotamCount == 89_009)
        #expect(health.lastSyncUtc == "2026-12-16T08:00:00Z")
        #expect(!health.stale)
        #expect(health.lastUpstreamError == nil)
    }

    @Test("NMS facility, point, bbox, and corridor endpoints match sokoly-cloud wire schemas & externally-tagged world_notice")
    func allDataEndpointsUseFreshNoncesAndDecodeLiveWireFormat() async throws {
        let host = "nms-data.example.test"
        let requests = LockedRequestLog()
        let nonceBox = LockedNonceSequence(["nms-1", "nms-2", "nms-3", "nms-4", "nms-5"])

        NmsMockURLProtocol.register(host: host) { request in
            let url = request.url!
            let bodyText = request.httpBodyData().flatMap { String(data: $0, encoding: .utf8) }
            requests.record(
                method: request.httpMethod ?? "GET",
                path: url.path,
                query: url.query,
                body: bodyText,
                nonceHeader: request.value(forHTTPHeaderField: "x-aerocred-nonce"),
                authHeader: request.value(forHTTPHeaderField: "Authorization")
            )
            if url.path == "/v1/nms/auth/challenge" {
                let n = nonceBox.next()
                return (
                    200,
                    [:],
                    #"{"nonce":"\#(n)","audience":"https://\#(host)","purpose":"nms-notams","expiresInSecs":60}"#
                )
            }
            if url.query?.contains("format=geojson") == true {
                return (
                    200,
                    [
                        "X-NMS-Stale": "true",
                        "X-NMS-As-Of": "2026-12-16T08:05:00Z",
                        "X-NMS-Cache-Age": "45",
                        "X-NMS-Upstream-Status": "http_429",
                    ],
                    #"{"type":"FeatureCollection","stale":true,"coverage":"partial","features":[]}"#
                )
            }
            let payload = #"""
            {
              "as_of_utc": "2026-12-16T08:00:00Z",
              "stale": false,
              "cache_age_s": 12,
              "source": "faa_nms",
              "coverage": "complete",
              "upstream_status": "ok",
              "items": [
                {
                  "nms_id": "NMS_ID_1796000000000001",
                  "notam_id": "!EWR 12/045",
                  "accountability": "EWR",
                  "location": "EWR",
                  "icao_location": "KEWR",
                  "affected_airspace_key": null,
                  "classification": "DOM",
                  "keyword": "RWY",
                  "severity": "warning",
                  "effective_start_utc": "2026-12-16T04:00:00Z",
                  "effective_end_utc": "2026-12-16T22:00:00Z",
                  "end_is_estimated": false,
                  "is_permanent": false,
                  "schedule_text": "",
                  "cancelled": false,
                  "lower_ft": null,
                  "lower_altitude_datum": null,
                  "upper_ft": null,
                  "altitude_datum": null,
                  "text": "RWY 04L/22R CLSD",
                  "raw_text": "!EWR 12/045 EWR RWY 04L/22R CLSD 2612160400-2612162200",
                  "plain_text": "",
                  "geometry": { "type": "Point", "coordinates": [-74.1687, 40.6925], "circle_m": 500.0 },
                  "world_notice": {
                    "surface_closure": {
                      "id": "EWR 12/045",
                      "facility": "KEWR",
                      "element": { "runway": "04L/22R" },
                      "status": "closed",
                      "valid": { "from_unix_s": 1797393600, "until_unix_s": 1797458400 },
                      "cancelled": false
                    }
                  },
                  "last_updated_utc": "2026-12-16T03:00:00Z"
                },
                {
                  "nms_id": "NMS_ID_1796000000000002",
                  "notam_id": "!FDC 6/4321",
                  "accountability": "FDC",
                  "location": "ZOA",
                  "icao_location": "KZOA",
                  "affected_airspace_key": "WALKER LO MOA",
                  "classification": "FDC",
                  "keyword": "TFR",
                  "severity": "warning",
                  "effective_start_utc": "2026-12-16T04:00:00Z",
                  "effective_end_utc": null,
                  "end_is_estimated": false,
                  "is_permanent": true,
                  "schedule_text": "",
                  "cancelled": false,
                  "lower_ft": 0,
                  "lower_altitude_datum": "sfc",
                  "upper_ft": 3000,
                  "altitude_datum": "msl",
                  "text": "VIP TFR",
                  "raw_text": "!FDC 6/4321 ZOA TFR",
                  "plain_text": "",
                  "geometry": { "type": "Point", "coordinates": [-119.5, 38.4], "circle_m": 5556.0 },
                  "world_notice": {
                    "tfr": {
                      "id": "FDC 6/4321",
                      "kind": "vip",
                      "lateral": {
                        "circle": { "latitude_deg": 38.4, "longitude_deg": -119.5, "radius_m": 5556.0 }
                      },
                      "vertical": {
                        "floor": "surface",
                        "ceiling": { "geometric_msl": 914.4 }
                      },
                      "valid": { "from_unix_s": 1797393600, "until_unix_s": 4102444800 },
                      "cancelled": false
                    }
                  },
                  "last_updated_utc": "2026-12-16T03:00:00Z"
                }
              ],
              "tombstones": [
                {
                  "notam": {
                    "nms_id": "NMS_ID_OLD",
                    "notam_id": "!EWR 12/001",
                    "accountability": "EWR",
                    "location": "EWR",
                    "icao_location": "KEWR",
                    "affected_airspace_key": null,
                    "classification": "DOM",
                    "keyword": "RWY",
                    "severity": "warning",
                    "effective_start_utc": "2026-12-15T04:00:00Z",
                    "effective_end_utc": "2026-12-16T22:00:00Z",
                    "end_is_estimated": false,
                    "is_permanent": false,
                    "schedule_text": "",
                    "cancelled": true,
                    "lower_ft": null,
                    "lower_altitude_datum": null,
                    "upper_ft": null,
                    "altitude_datum": null,
                    "text": "OLD NOTAM",
                    "raw_text": "!EWR 12/001 OLD",
                    "plain_text": "",
                    "geometry": null,
                    "world_notice": null,
                    "last_updated_utc": "2026-12-16T02:00:00Z"
                  },
                  "cancelled_at_utc": "2026-12-16T02:30:00Z",
                  "replaced_by": "!EWR 12/045"
                }
              ]
            }
            """#
            return (200, [:], payload)
        }
        defer { NmsMockURLProtocol.unregister(host: host) }

        let session = NmsMockURLProtocol.session()
        let settings = BriefingRelaySettings(baseURLString: "https://\(host)")
        let authorizer = try AerocredRelayAuthorizer(
            serverURL: URL(string: "https://\(host)")!,
            challengePath: AerocredRelayAuthorizer.nmsChallengePath,
            expectedPurpose: AerocredRelayAuthorizer.nmsPurpose,
            credentials: FixedCredential("stub-cred"),
            signer: SoftwareSigner(),
            bridge: MockNmsHolderBridge(),
            session: session
        )
        let client = NmsNotamClient(session: session)

        let facilityResp = try await client.fetchFacilityNotams(
            facility: "kewr",
            keywords: ["RWY", "NAV"],
            includeUpcomingHours: 12,
            settings: settings,
            authorizer: authorizer
        )
        _ = try await client.fetchPointNotams(
            lat: 38.4,
            lon: -119.5,
            radiusNm: 15,
            airspaceKeys: ["MOA_WALKER_LO", "R-4006"],
            settings: settings,
            authorizer: authorizer
        )
        _ = try await client.fetchBboxNotams(
            minLat: 38.0,
            minLon: -120.0,
            maxLat: 39.0,
            maxLon: -119.0,
            categories: ["tfr", "sua"],
            settings: settings,
            authorizer: authorizer
        )
        _ = try await client.fetchCorridorNotams(
            NmsCorridorRequest(
                waypoints: [[40.69, -74.17], [39.87, -75.24]],
                corridorHalfWidthNm: 10,
                minAltFt: 0,
                maxAltFt: 8000
            ),
            settings: settings,
            authorizer: authorizer
        )
        let (geoData, freshness) = try await client.fetchBboxGeoJson(
            minLat: 39.0,
            minLon: -76.0,
            maxLat: 42.0,
            maxLon: -73.0,
            categories: ["tfr", "sua", "closure"],
            settings: settings,
            authorizer: authorizer
        )

        #expect(facilityResp.source == "faa_nms")
        #expect(facilityResp.coverage == .complete)
        #expect(!facilityResp.stale)
        #expect(facilityResp.items.count == 2)
        #expect(facilityResp.tombstones.count == 1)
        #expect(facilityResp.tombstones.first?.replacedBy == "!EWR 12/045")

        let retained = facilityResp.applyingTombstones(to: [facilityResp.tombstones[0].notam, facilityResp.items[0]])
        #expect(retained.map(\.notamId) == ["!EWR 12/045"])

        let ewr = facilityResp.items[0]
        #expect(ewr.geometry == .circle(lon: -74.1687, lat: 40.6925, radiusM: 500.0))
        if case let .surfaceClosure(sc) = ewr.worldNotice {
            #expect(sc.id == "EWR 12/045")
            #expect(sc.facility == "KEWR")
            #expect(sc.element == .runway("04L/22R"))
            #expect(sc.valid == NmsValidityWindowMirror(fromUnixS: 1_797_393_600, untilUnixS: 1_797_458_400))
        } else {
            Issue.record("Expected surfaceClosure mirror")
        }

        let tfrItem = facilityResp.items[1]
        #expect(tfrItem.isPermanent)
        #expect(tfrItem.effectiveEndUtc == nil)
        if case let .tfr(tfr) = tfrItem.worldNotice {
            #expect(tfr.lateral == .circle(latitudeDeg: 38.4, longitudeDeg: -119.5, radiusM: 5556.0))
            #expect(tfr.vertical.floor == .surface)
            #expect(tfr.vertical.ceiling == .geometricMsl(914.4))
        } else {
            Issue.record("Expected tfr mirror")
        }

        #expect(!geoData.isEmpty)
        #expect(freshness == NmsHeaderFreshness(
            stale: true,
            asOfUtc: "2026-12-16T08:05:00Z",
            cacheAgeSeconds: 45,
            upstreamStatus: "http_429"
        ))

        let logged = requests.all
        let challengeCalls = logged.filter { $0.path == "/v1/nms/auth/challenge" }
        let dataCalls = logged.filter { $0.path != "/v1/nms/auth/challenge" }
        #expect(challengeCalls.count == 5)
        #expect(dataCalls.map(\.path) == [
            "/v1/nms/notams/facility/KEWR",
            "/v1/nms/notams/point",
            "/v1/nms/notams/bbox",
            "/v1/nms/notams/corridor",
            "/v1/nms/notams/bbox",
        ])
        #expect(dataCalls[0].query?.contains("keywords=RWY,NAV") == true)
        #expect(dataCalls[0].query?.contains("includeUpcomingHours=12") == true)
        #expect(dataCalls[1].query?.contains("airspaceKeys=MOA_WALKER_LO,R-4006") == true)
        #expect(dataCalls[3].method == "POST")

        let corridorObj = try #require(
            dataCalls[3].body
                .flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any] }
        )
        #expect(corridorObj["corridorHalfWidthNm"] as? Double == 10)
        #expect(corridorObj["waypoints"] != nil)
        #expect(corridorObj["points"] == nil)
        #expect(corridorObj["airspaceKeys"] == nil)
        #expect(dataCalls.compactMap(\.nonceHeader) == ["nms-1", "nms-2", "nms-3", "nms-4", "nms-5"])
    }

    @Test("NMS error codes map 503 notams_unavailable, 429 Retry-After, 403 access_denied, and 401 retry cleanly")
    func mapsErrorsAndRetriesOn401() async throws {
        let retryHost = "nms-retry-v2.example.test"
        let nonceBox = LockedNonceSequence(["wrong-service-nonce", "fresh-nms-2"])
        let seenNonces = LockedStringList()

        NmsMockURLProtocol.register(host: retryHost) { request in
            let url = request.url!
            if url.path == "/v1/nms/auth/challenge" {
                let n = nonceBox.next()
                return (
                    200,
                    [:],
                    #"{"nonce":"\#(n)","audience":"https://\#(retryHost)","purpose":"nms-notams","expiresInSecs":60}"#
                )
            }
            let nonce = request.value(forHTTPHeaderField: "x-aerocred-nonce") ?? ""
            seenNonces.append(nonce)
            if nonce == "wrong-service-nonce" {
                return (401, [:], #"{"error":{"code":"unauthorized","message":"wrong service nonce"}}"#)
            }
            return (
                503,
                ["Retry-After": "30"],
                #"{"error":{"code":"notams_unavailable","message":"no NOTAM data has been loaded yet; this is not an empty result"}}"#
            )
        }
        defer { NmsMockURLProtocol.unregister(host: retryHost) }

        let retrySession = NmsMockURLProtocol.session()
        let authorizer = try AerocredRelayAuthorizer(
            serverURL: URL(string: "https://\(retryHost)")!,
            challengePath: AerocredRelayAuthorizer.nmsChallengePath,
            expectedPurpose: AerocredRelayAuthorizer.nmsPurpose,
            credentials: FixedCredential("stub-cred"),
            signer: SoftwareSigner(),
            bridge: MockNmsHolderBridge(),
            session: retrySession
        )
        let client = NmsNotamClient(session: retrySession)

        await #expect(throws: NmsClientError.notamsUnavailable(
            retryAfterSecs: 30,
            message: "no NOTAM data has been loaded yet; this is not an empty result"
        )) {
            _ = try await client.fetchFacilityNotams(
                facility: "KJFK",
                settings: BriefingRelaySettings(baseURLString: "https://\(retryHost)"),
                authorizer: authorizer
            )
        }
        #expect(seenNonces.all == ["wrong-service-nonce", "fresh-nms-2"])

        let errHost = "nms-errs.example.test"
        let modeBox = LockedStringBox("429")
        NmsMockURLProtocol.register(host: errHost) { request in
            let url = request.url!
            if url.path == "/v1/nms/auth/challenge" {
                return (200, [:], #"{"nonce":"n-err","audience":"https://\#(errHost)","purpose":"nms-notams","expiresInSecs":60}"#)
            }
            if modeBox.value == "429" {
                return (429, ["Retry-After": "12"], #"{"error":{"code":"rate_limited","message":"too many requests"}}"#)
            }
            if modeBox.value == "503_auth" {
                return (503, ["Retry-After": "15"], #"{"error":{"code":"auth_unavailable","message":"jwks fetch failed"}}"#)
            }
            return (403, [:], #"{"error":{"code":"access_denied","message":"issuer not allowed"}}"#)
        }
        defer { NmsMockURLProtocol.unregister(host: errHost) }

        let errSession = NmsMockURLProtocol.session()
        let errAuth = try AerocredRelayAuthorizer(
            serverURL: URL(string: "https://\(errHost)")!,
            challengePath: AerocredRelayAuthorizer.nmsChallengePath,
            expectedPurpose: AerocredRelayAuthorizer.nmsPurpose,
            credentials: FixedCredential("stub-cred"),
            signer: SoftwareSigner(),
            bridge: MockNmsHolderBridge(),
            session: errSession
        )
        let errClient = NmsNotamClient(session: errSession)
        let errSettings = BriefingRelaySettings(baseURLString: "https://\(errHost)")

        await #expect(throws: NmsClientError.rateLimited(retryAfterSecs: 12, message: "too many requests")) {
            _ = try await errClient.fetchFacilityNotams(facility: "KEWR", settings: errSettings, authorizer: errAuth)
        }
        modeBox.value = "403"
        await #expect(throws: NmsClientError.accessDenied(message: "issuer not allowed")) {
            _ = try await errClient.fetchFacilityNotams(facility: "KEWR", settings: errSettings, authorizer: errAuth)
        }
        modeBox.value = "503_auth"
        await #expect(throws: NmsClientError.authUnavailable(retryAfterSecs: 15, message: "jwks fetch failed")) {
            _ = try await errClient.fetchFacilityNotams(facility: "KEWR", settings: errSettings, authorizer: errAuth)
        }
    }
}

private struct MockNmsHolderBridge: HolderBridge {
    func inspect(credential: String, deviceJwkJson: String?) throws -> CredentialInfo {
        CredentialInfo(
            issuer: "https://issuer.example.test",
            vct: "aerocred",
            validFrom: nil,
            expiresAt: nil,
            holderThumbprint: "thumb",
            boundToDevice: true
        )
    }

    func prepare(credential: String, expectedAudience: String, challengeJson: String, now: Date) throws
        -> PreparedPresentation
    {
        let obj = try JSONSerialization.jsonObject(with: Data(challengeJson.utf8)) as? [String: Any]
        let nonce = (obj?["nonce"] as? String) ?? "unknown"
        return PreparedPresentation(nonce: nonce, pending: nonce, signingInput: "header.\(nonce)")
    }

    func finish(pending: String, signature: Data) throws -> String {
        "pres-\(pending)"
    }
}

private extension URLRequest {
    func httpBodyData() -> Data? {
        if let httpBody { return httpBody }
        guard let stream = httpBodyStream else { return nil }
        stream.open()
        defer { stream.close() }
        var data = Data()
        var buffer = [UInt8](repeating: 0, count: 4096)
        while stream.hasBytesAvailable {
            let count = stream.read(&buffer, maxLength: buffer.count)
            if count > 0 { data.append(buffer, count: count) } else { break }
        }
        return data
    }
}

private final class LockedStringList: @unchecked Sendable {
    private let lock = NSLock()
    private var items: [String] = []

    func append(_ value: String) {
        lock.withLock { items.append(value) }
    }

    var all: [String] {
        lock.withLock { items }
    }
}

private final class LockedStringBox: @unchecked Sendable {
    private let lock = NSLock()
    private var storage: String

    init(_ value: String) {
        storage = value
    }

    var value: String {
        get { lock.withLock { storage } }
        set { lock.withLock { storage = newValue } }
    }
}

private struct RecordedNmsRequest: Sendable {
    let method: String
    let path: String
    let query: String?
    let body: String?
    let nonceHeader: String?
    let authHeader: String?
}

private final class LockedRequestLog: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [RecordedNmsRequest] = []

    func record(
        method: String,
        path: String,
        query: String?,
        body: String?,
        nonceHeader: String?,
        authHeader: String?
    ) {
        lock.withLock {
            entries.append(RecordedNmsRequest(
                method: method,
                path: path,
                query: query,
                body: body,
                nonceHeader: nonceHeader,
                authHeader: authHeader
            ))
        }
    }

    var all: [RecordedNmsRequest] {
        lock.withLock { entries }
    }
}

private final class LockedNonceSequence: @unchecked Sendable {
    private let lock = NSLock()
    private let values: [String]
    private var idx = 0

    init(_ values: [String]) {
        self.values = values
    }

    func next() -> String {
        lock.withLock {
            let value = idx < values.count ? values[idx] : "nonce-\(idx)"
            idx += 1
            return value
        }
    }
}

private final class NmsMockURLProtocol: URLProtocol, @unchecked Sendable {
    typealias Handler = @Sendable (URLRequest) -> (Int, [String: String], String)

    private final class Registry: @unchecked Sendable {
        let lock = NSLock()
        var handlers: [String: Handler] = [:]
    }

    private static let registry = Registry()

    static func register(host: String, handler: @escaping Handler) {
        registry.lock.withLock { registry.handlers[host] = handler }
    }

    static func unregister(host: String) {
        _ = registry.lock.withLock { registry.handlers.removeValue(forKey: host) }
    }

    static func session() -> URLSession {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [NmsMockURLProtocol.self]
        return URLSession(configuration: config)
    }

    override class func canInit(with request: URLRequest) -> Bool {
        guard let host = request.url?.host else { return false }
        return registry.lock.withLock { registry.handlers[host] != nil }
    }

    override class func canonicalRequest(for request: URLRequest) -> URLRequest {
        request
    }

    override func startLoading() {
        guard let url = request.url, let host = url.host else {
            client?.urlProtocol(self, didFailWithError: URLError(.badURL))
            return
        }
        let handler = Self.registry.lock.withLock { Self.registry.handlers[host] }
        guard let handler else {
            client?.urlProtocol(self, didFailWithError: URLError(.unsupportedURL))
            return
        }
        let (status, extraHeaders, body) = handler(request)
        var headers = ["Content-Type": "application/json"]
        for (k, v) in extraHeaders { headers[k] = v }
        let response = HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: headers)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }

    override func stopLoading() {}
}
