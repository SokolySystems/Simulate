import CryptoKit
import Foundation
import Testing
@testable import FlightDeckAuth

struct FlightDeckAuthTests {
    @Test("Audience origin: https only, lowercase host, default port dropped, path ignored")
    func originNormalization() throws {
        let cases: [(String, String?)] = [
            ("https://api-test.sokoly.systems", "https://api-test.sokoly.systems"),
            ("https://api-test.sokoly.systems/", "https://api-test.sokoly.systems"),
            ("https://API-Test.Sokoly.Systems/v1/x?y=1", "https://api-test.sokoly.systems"),
            ("https://api-test.sokoly.systems:443", "https://api-test.sokoly.systems"),
            ("https://relay.example:8443/a", "https://relay.example:8443"),
            ("https://user@relay.example", nil),
        ]
        for (raw, want) in cases {
            let url = try #require(URL(string: raw))
            #expect(AerocredRelayAuthorizer.origin(of: url)?.absoluteString == want, "\(raw)")
        }
        #expect(throws: RelayAuthorizationError.self) {
            try AerocredRelayAuthorizer(serverURL: URL(string: "http://api-test.sokoly.systems")!, signer: SoftwareSigner())
        }
    }

    @Test("Device JWK is P-256 with 32-byte coordinates; signatures are 64-byte r||s")
    func jwkAndSignatureShape() throws {
        let signer = SoftwareSigner()
        let jwk = try #require(
            JSONSerialization.jsonObject(with: Data(signer.publicJwkJson.utf8)) as? [String: String]
        )
        #expect(jwk["kty"] == "EC" && jwk["crv"] == "P-256")
        for coord in ["x", "y"] {
            let b64 = try #require(jwk[coord])
            #expect(!b64.contains("=") && !b64.contains("+") && !b64.contains("/"))
            #expect(b64.count == 43, "32 bytes base64url without padding")
        }
        let sig = try signer.sign(Data("header.payload".utf8))
        #expect(sig.count == 64)
    }

    @Test("Static bearer authorizer sets the header only when a token is present")
    func staticBearer() async throws {
        var req = URLRequest(url: URL(string: "https://example.test")!)
        try await StaticBearerAuthorizer(token: "  t0k  ").authorize(&req)
        #expect(req.value(forHTTPHeaderField: "Authorization") == "Bearer t0k")
        var empty = URLRequest(url: URL(string: "https://example.test")!)
        try await StaticBearerAuthorizer(token: "").authorize(&empty)
        #expect(empty.value(forHTTPHeaderField: "Authorization") == nil)
    }

    @Test("Default AerocredRelayAuthorizer uses /v1/auth/challenge without purpose gate")
    func defaultChallengePathHitsLeidosChallenge() async throws {
        let host = "auth-default.example.test"
        let recorder = AuthRequestRecorder()
        AuthMockURLProtocol.register(host: host) { request in
            let url = request.url!
            recorder.record(path: url.path)
            if url.path == "/v1/auth/challenge" {
                return (
                    200,
                    #"{"nonce":"leidos-n1","audience":"https://\#(host)","expiresInSecs":60}"#
                )
            }
            return (404, "{}")
        }
        defer { AuthMockURLProtocol.unregister(host: host) }

        let authorizer = try AerocredRelayAuthorizer(
            serverURL: URL(string: "https://\(host)")!,
            credentials: FixedCredential("stub-cred"),
            signer: SoftwareSigner(),
            bridge: MockAuthHolderBridge(),
            session: AuthMockURLProtocol.session()
        )
        var req = URLRequest(url: URL(string: "https://\(host)/v1/leidos/brief")!)
        try await authorizer.authorize(&req)

        #expect(recorder.paths == ["/v1/auth/challenge"])
        #expect(req.value(forHTTPHeaderField: "x-aerocred-nonce") == "leidos-n1")
        #expect(req.value(forHTTPHeaderField: "Authorization") == "Bearer pres-leidos-n1")
    }

    @Test("NMS AerocredRelayAuthorizer uses /v1/nms/auth/challenge, validates purpose, and rotates single-use nonces")
    func nmsChallengePathAndPurposeValidation() async throws {
        let host = "auth-nms.example.test"
        let recorder = AuthRequestRecorder()
        let nonces = NSLockedCounter(["nms-n1", "nms-n2"])
        AuthMockURLProtocol.register(host: host) { request in
            let url = request.url!
            recorder.record(path: url.path)
            if url.path == "/v1/nms/auth/challenge" {
                let nonce = nonces.next()
                return (
                    200,
                    #"{"nonce":"\#(nonce)","audience":"https://\#(host)","purpose":"nms-notams","expiresInSecs":60}"#
                )
            }
            return (404, "{}")
        }
        defer { AuthMockURLProtocol.unregister(host: host) }

        let authorizer = try AerocredRelayAuthorizer(
            serverURL: URL(string: "https://\(host)")!,
            challengePath: AerocredRelayAuthorizer.nmsChallengePath,
            expectedPurpose: AerocredRelayAuthorizer.nmsPurpose,
            credentials: FixedCredential("stub-cred"),
            signer: SoftwareSigner(),
            bridge: MockAuthHolderBridge(),
            session: AuthMockURLProtocol.session()
        )

        var req1 = URLRequest(url: URL(string: "https://\(host)/v1/nms/notams/facility/KEWR")!)
        try await authorizer.authorize(&req1)
        var req2 = URLRequest(url: URL(string: "https://\(host)/v1/nms/notams/point")!)
        try await authorizer.authorize(&req2)

        #expect(recorder.paths == ["/v1/nms/auth/challenge", "/v1/nms/auth/challenge"])
        #expect(req1.value(forHTTPHeaderField: "x-aerocred-nonce") == "nms-n1")
        #expect(req2.value(forHTTPHeaderField: "x-aerocred-nonce") == "nms-n2")
        #expect(req1.value(forHTTPHeaderField: "Authorization") == "Bearer pres-nms-n1")
        #expect(req2.value(forHTTPHeaderField: "Authorization") == "Bearer pres-nms-n2")
    }

    @Test("NMS AerocredRelayAuthorizer rejects challenge with mismatched or missing purpose")
    func nmsChallengeRejectsWrongPurpose() async throws {
        let host = "auth-mismatch.example.test"
        AuthMockURLProtocol.register(host: host) { _ in
            (
                200,
                #"{"nonce":"leidos-wrong","audience":"https://\#(host)","purpose":"leidos-briefing","expiresInSecs":60}"#
            )
        }
        defer { AuthMockURLProtocol.unregister(host: host) }

        let authorizer = try AerocredRelayAuthorizer(
            serverURL: URL(string: "https://\(host)")!,
            challengePath: AerocredRelayAuthorizer.nmsChallengePath,
            expectedPurpose: AerocredRelayAuthorizer.nmsPurpose,
            credentials: FixedCredential("stub-cred"),
            signer: SoftwareSigner(),
            bridge: MockAuthHolderBridge(),
            session: AuthMockURLProtocol.session()
        )

        var req = URLRequest(url: URL(string: "https://\(host)/v1/nms/notams/facility/KEWR")!)
        await #expect(throws: RelayAuthorizationError.purposeMismatch(expected: "nms-notams", actual: "leidos-briefing")) {
            try await authorizer.authorize(&req)
        }
    }
}

private struct MockAuthHolderBridge: HolderBridge {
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

private final class AuthRequestRecorder: @unchecked Sendable {
    private let lock = NSLock()
    private var storage: [String] = []

    func record(path: String) {
        lock.withLock { storage.append(path) }
    }

    var paths: [String] {
        lock.withLock { storage }
    }
}

private final class NSLockedCounter: @unchecked Sendable {
    private let lock = NSLock()
    private var values: [String]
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

private final class AuthMockURLProtocol: URLProtocol, @unchecked Sendable {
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
        config.protocolClasses = [AuthMockURLProtocol.self]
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
