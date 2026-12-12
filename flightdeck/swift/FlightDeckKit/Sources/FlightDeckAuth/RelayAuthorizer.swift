import Foundation

/// Adds authentication headers to one request to the briefing relay.
/// Called once per request: aerocred nonces are single use.
public protocol RelayAuthorizationProvider: Sendable {
    func authorize(_ request: inout URLRequest) async throws
    /// Whether a 401 is worth one retry with freshly authorized headers. True for
    /// aerocred: the usual cause is a nonce that expired or a relay restart.
    var retriesOnUnauthorized: Bool { get }
}

extension RelayAuthorizationProvider {
    public var retriesOnUnauthorized: Bool { false }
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
    case audienceMismatch(String)

    public var errorDescription: String? {
        switch self {
        case .noCredential:
            return "No credential on this device. Open Credential settings, send the device key to the operator, and paste the credential you receive."
        case let .credentialExpired(date):
            return "The credential on this device expired on \(date.formatted(date: .abbreviated, time: .omitted)). Ask the operator for a new one."
        case .credentialNotForThisDevice:
            return "The stored credential was issued to a different device key."
        case let .serverNotHttps(url):
            return "Briefing server must be https: \(url)"
        case let .challengeFailed(code):
            return "Could not get an authentication challenge from the briefing server (HTTP \(code))."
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
    private let origin: URL
    private let audience: String
    private let credentials: any CredentialSource
    private let signer: any HolderSigner
    private let bridge: any HolderBridge
    private let session: URLSession

    /// - Parameters:
    ///   - serverURL: relay base URL; only its origin is used.
    ///   - audience: defaults to the origin of `serverURL` (`https://host[:port]`).
    public init(
        serverURL: URL,
        audience: String? = nil,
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

        var challengeRequest = URLRequest(url: origin.appendingPathComponent("v1/auth/challenge"))
        challengeRequest.timeoutInterval = 12
        let (body, response) = try await session.data(for: challengeRequest)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard status == 200, let challengeJson = String(data: body, encoding: .utf8) else {
            throw RelayAuthorizationError.challengeFailed(statusCode: status)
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
