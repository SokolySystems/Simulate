import Foundation

/// Adds authentication headers to one request to the briefing relay.
/// Called once per request: aerocred nonces are single use.
public protocol RelayAuthorizationProvider: Sendable {
    func authorize(_ request: inout URLRequest) async throws
    /// Whether a 401 is worth one retry with freshly authorized headers. True for
    /// aerocred: the usual cause is a nonce that expired or a relay restart.
    var retriesOnUnauthorized: Bool { get }
    /// Called after a 401, before the retry: an OIDC authorizer drops its access token so the
    /// retry refreshes it.
    func didReceiveUnauthorized() async
}

extension RelayAuthorizationProvider {
    public var retriesOnUnauthorized: Bool { false }
    public func didReceiveUnauthorized() async {}
}

/// Transitional: sends a fixed `Authorization: Bearer` token (the old stub path).
public struct StaticBearerAuthorizer: RelayAuthorizationProvider {
    private let token: String

    public init(token: String) {
        self.token = token.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    public func authorize(_ request: inout URLRequest) async throws {
        if !token.isEmpty {
            request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
    }
}

public enum RelayAuthorizationError: Error, LocalizedError, Equatable, Sendable {
    case noCredential
    case credentialExpired(Date)
    case credentialNotForThisDevice
    case serverNotHttps(String)
    case challengeFailed(statusCode: Int)
    case purposeMismatch(expected: String, actual: String?)
    case audienceMismatch(String)

    public var errorDescription: String? {
        switch self {
        case .noCredential:
            return "No briefing credential on this iPad. Long-press Brief → Briefing credential…, request one and open the file the operator sends back."
        case let .credentialExpired(date):
            return "The credential on this device expired on \(date.formatted(date: .abbreviated, time: .omitted)). Ask the operator for a new one."
        case .credentialNotForThisDevice:
            return "The stored credential was issued to a different device key."
        case let .serverNotHttps(url):
            return "Briefing server must be https: \(url)"
        case let .challengeFailed(code):
            return "Could not get an authentication challenge from the briefing server (HTTP \(code))."
        case let .purposeMismatch(expected, actual):
            let seen = actual ?? "<missing>"
            return "The challenge purpose (\(seen)) did not match the expected service purpose (\(expected))."
        case let .audienceMismatch(detail):
            return "The briefing server identified itself differently from the configured address; not signing. \(detail)"
        }
    }
}

/// Answers each request with a fresh aerocred presentation signed by the device key.
///
/// The audience signed is always this authorizer's own setting. For leidos-relay
/// that is the server origin it connects to (`https://host`), the same string
/// used for the challenge URL; a challenge reporting anything else is refused
/// in Rust before anything is signed.
public struct AerocredRelayAuthorizer: RelayAuthorizationProvider {
    /// Challenge path for `leidos-relay`.
    public static let defaultChallengePath = "v1/auth/challenge"
    /// Challenge path for `nms-relay` (`/v1/auth/challenge` belongs to `leidos-relay`).
    public static let nmsChallengePath = "v1/nms/auth/challenge"
    /// Challenge `purpose` claim required by `nms-relay`.
    public static let nmsPurpose = "nms-notams"

    private let origin: URL
    private let audience: String
    private let challengePath: String
    private let expectedPurpose: String?
    private let credentials: any CredentialSource
    private let signer: any HolderSigner
    private let bridge: any HolderBridge
    private let session: URLSession

    /// - Parameters:
    ///   - serverURL: relay base URL; only its origin is used.
    ///   - audience: defaults to the origin of `serverURL` (`https://host[:port]`).
    ///   - challengePath: relative path to the challenge endpoint (defaults to `v1/auth/challenge`).
    ///   - expectedPurpose: when non-nil, requires the challenge JSON `purpose` field to match.
    public init(
        serverURL: URL,
        audience: String? = nil,
        challengePath: String = AerocredRelayAuthorizer.defaultChallengePath,
        expectedPurpose: String? = nil,
        credentials: any CredentialSource = CredentialStore(),
        signer: any HolderSigner,
        bridge: any HolderBridge = CHolderBridge(),
        session: URLSession = .shared
    ) throws {
        guard serverURL.scheme?.lowercased() == "https",
              let origin = Self.origin(of: serverURL)
        else { throw RelayAuthorizationError.serverNotHttps(serverURL.absoluteString) }
        self.origin = origin
        self.audience = audience ?? origin.absoluteString
        self.challengePath = challengePath.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        self.expectedPurpose = expectedPurpose
        self.credentials = credentials
        self.signer = signer
        self.bridge = bridge
        self.session = session
    }

    /// `https://host` or `https://host:port`, host lowercased, default port dropped.
    static func origin(of url: URL) -> URL? {
        guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              let host = parts.host?.lowercased(), !host.isEmpty,
              parts.user == nil, parts.password == nil
        else { return nil }
        parts.scheme = parts.scheme?.lowercased()
        parts.host = host
        if parts.port == 443 { parts.port = nil }
        parts.path = ""
        parts.query = nil
        parts.fragment = nil
        return parts.url
    }

    public var retriesOnUnauthorized: Bool { true }

    public func authorize(_ request: inout URLRequest) async throws {
        guard let credential = credentials.load() else { throw RelayAuthorizationError.noCredential }
        let info = try bridge.inspect(credential: credential, deviceJwkJson: signer.publicJwkJson)
        if info.boundToDevice == false { throw RelayAuthorizationError.credentialNotForThisDevice }
        // Local clock check only to fail early; the relay judges validity with its own clock.
        if let exp = info.expiresAt, exp.addingTimeInterval(86_400) < Date() {
            throw RelayAuthorizationError.credentialExpired(exp)
        }

        let challengeURL = challengePath.isEmpty ? origin : origin.appendingPathComponent(challengePath)
        var challengeRequest = URLRequest(url: challengeURL)
        challengeRequest.timeoutInterval = 12
        let (body, response) = try await session.data(for: challengeRequest)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard status == 200, let challengeJson = String(data: body, encoding: .utf8) else {
            throw RelayAuthorizationError.challengeFailed(statusCode: status)
        }
        if let expectedPurpose {
            let parsed = try? JSONSerialization.jsonObject(with: body) as? [String: Any]
            let actual = parsed?["purpose"] as? String
            guard actual == expectedPurpose else {
                throw RelayAuthorizationError.purposeMismatch(expected: expectedPurpose, actual: actual)
            }
        }

        let prepared: PreparedPresentation
        do {
            prepared = try bridge.prepare(
                credential: credential,
                expectedAudience: audience,
                challengeJson: challengeJson,
                now: Date()
            )
        } catch let HolderError.holder(code, message) where code == "AudienceMismatch" {
            throw RelayAuthorizationError.audienceMismatch(message)
        }
        let signature = try signer.sign(Data(prepared.signingInput.utf8))
        let presentation = try bridge.finish(pending: prepared.pending, signature: signature)

        request.setValue("Bearer \(presentation)", forHTTPHeaderField: "Authorization")
        request.setValue(prepared.nonce, forHTTPHeaderField: "x-aerocred-nonce")
    }
}
