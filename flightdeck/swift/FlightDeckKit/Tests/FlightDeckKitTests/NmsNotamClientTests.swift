import Foundation
import Testing
@testable import FlightDeckAuth
@testable import FlightDeckKit

@Suite(.serialized)
struct NmsNotamClientTests {
    @Test("checkHealth calls GET /v1/nms/healthz rather than /healthz")
    func checkHealthUsesNmsHealthz() async throws {
        let host = "nms-health.example.test"
        let seenPaths = LockedStringList()
        NmsMockURLProtocol.register(host: host) { request in
            seenPaths.append(request.url?.path ?? "")
            let body = #"{"status":"ok","service":"nms-relay","version":"0.1.0","authMode":"aerocred","authRequired":true,"audience":"https://\#(host)","purpose":"nms-notams"}"#
            return (200, body)
        }
        defer { NmsMockURLProtocol.unregister(host: host) }

        let client = NmsNotamClient(session: NmsMockURLProtocol.session())
        let settings = BriefingRelaySettings(baseURLString: "https://\(host)")
        let health = try await client.checkHealth(settings: settings)

        #expect(seenPaths.all == ["/v1/nms/healthz"])
        #expect(health.status == "ok")
        #expect(health.service == "nms-relay")
        #expect(health.purpose == "nms-notams")
    }

    @Test("NMS facility, point, bbox, and corridor endpoints rotate fresh nonces and decode world_notice")
    func allDataEndpointsUseFreshNoncesAndDecodeWorldNotice() async throws {
        let host = "nms-data.example.test"
        let requests = LockedRequestLog()
        let nonceBox = LockedNonceSequence(["nms-1", "nms-2", "nms-3", "nms-4"])

        NmsMockURLProtocol.register(host: host) { request in
            let url = request.url!
            let nonceHeader = request.value(forHTTPHeaderField: "x-aerocred-nonce")
            let authHeader = request.value(forHTTPHeaderField: "Authorization")
            requests.record(
                method: request.httpMethod ?? "GET",
                path: url.path,
                query: url.query,
                nonceHeader: nonceHeader,
                authHeader: authHeader
            )
            if url.path == "/v1/nms/auth/challenge" {
                let n = nonceBox.next()
                return (
                    200,
                    #"{"nonce":"\#(n)","audience":"https://\#(host)","purpose":"nms-notams","expiresInSecs":60}"#
                )
            }
            let payload = #"""
            {
              "items": [
                {
                  "notam_id": "!FDC 4/1234",
                  "facility": "KEWR",
                  "affected_airspace_key": "WALKER LO MOA",
                  "world_notice": {
                    "id": "FDC 4/1234",
                    "airspace": "WALKER LO MOA",
                    "kind": "moa",
                    "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700003600 },
                    "cancelled": false
                  }
                }
              ],
              "count": 1
            }
            """#
            return (200, payload)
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
            settings: settings,
            authorizer: authorizer
        )
        _ = try await client.fetchCorridorNotams(
            NmsCorridorRequest(points: [NmsCorridorPoint(lat: 40.69, lon: -74.17)], widthNm: 8),
            settings: settings,
            authorizer: authorizer
        )

        #expect(facilityResp.items.count == 1)
        let item = try #require(facilityResp.items.first)
        #expect(item.notamId == "!FDC 4/1234")
        #expect(item.affectedAirspaceKey == "WALKER LO MOA")
        #expect(item.worldNotice?.id == "FDC 4/1234")
        #expect(item.worldNotice?.valid == NmsValidityWindowMirror(fromUnixS: 1_700_000_000, untilUnixS: 1_700_003_600))

        let logged = requests.all
        let challengeCalls = logged.filter { $0.path == "/v1/nms/auth/challenge" }
        let dataCalls = logged.filter { $0.path != "/v1/nms/auth/challenge" }
        #expect(challengeCalls.count == 4)
        #expect(dataCalls.map(\.path) == [
            "/v1/nms/notams/facility/KEWR",
            "/v1/nms/notams/point",
            "/v1/nms/notams/bbox",
            "/v1/nms/notams/corridor",
        ])
        #expect(dataCalls[3].method == "POST")
        #expect(dataCalls[1].query?.contains("airspaceKeys=MOA_WALKER_LO,R-4006") == true)
        #expect(dataCalls.compactMap(\.nonceHeader) == ["nms-1", "nms-2", "nms-3", "nms-4"])
        #expect(dataCalls.compactMap(\.authHeader) == [
            "Bearer pres-nms-1",
            "Bearer pres-nms-2",
            "Bearer pres-nms-3",
            "Bearer pres-nms-4",
        ])
    }

    @Test("NMS data request retries once with a fresh /v1/nms/auth/challenge nonce on 401")
    func retriesOnceOn401WithFreshNmsNonce() async throws {
        let host = "nms-retry.example.test"
        let nonceBox = LockedNonceSequence(["stale-or-wrong", "fresh-nms-2"])
        let seenDataNonces = LockedStringList()

        NmsMockURLProtocol.register(host: host) { request in
            let url = request.url!
            if url.path == "/v1/nms/auth/challenge" {
                let n = nonceBox.next()
                return (
                    200,
                    #"{"nonce":"\#(n)","audience":"https://\#(host)","purpose":"nms-notams","expiresInSecs":60}"#
                )
            }
            let nonce = request.value(forHTTPHeaderField: "x-aerocred-nonce") ?? ""
            seenDataNonces.append(nonce)
            if nonce == "stale-or-wrong" {
                return (401, #"{"error":{"code":"invalid_nonce","message":"wrong service nonce"}}"#)
            }
            return (200, #"{"items":[],"count":0}"#)
        }
        defer { NmsMockURLProtocol.unregister(host: host) }

        let session = NmsMockURLProtocol.session()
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
        let envelope = try await client.fetchFacilityNotams(
            facility: "KJFK",
            settings: BriefingRelaySettings(baseURLString: "https://\(host)"),
            authorizer: authorizer
        )

        #expect(envelope.items.isEmpty)
        #expect(seenDataNonces.all == ["stale-or-wrong", "fresh-nms-2"])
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

private struct RecordedNmsRequest: Sendable {
    let method: String
    let path: String
    let query: String?
    let nonceHeader: String?
    let authHeader: String?
}

private final class LockedRequestLog: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [RecordedNmsRequest] = []

    func record(method: String, path: String, query: String?, nonceHeader: String?, authHeader: String?) {
        lock.withLock {
            entries.append(RecordedNmsRequest(
                method: method,
                path: path,
                query: query,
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
    typealias Handler = @Sendable (URLRequest) -> (Int, String)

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
        let (status, body) = handler(request)
        let response = HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: [
            "Content-Type": "application/json",
        ])!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }

    override func stopLoading() {}
}
