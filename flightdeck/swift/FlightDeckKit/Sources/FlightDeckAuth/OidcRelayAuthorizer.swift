@_exported import AuthgateKit
import Foundation

/// Briefing relay authorization with an OIDC access token (pilot design-auth-rauthy §6).
/// The sign-in and token handling are AuthgateKit's; this only adapts it to the relay client.
public struct OidcRelayAuthorizer: RelayAuthorizationProvider {
    private let session: OidcSession

    public init(session: OidcSession) {
        self.session = session
    }

    public var retriesOnUnauthorized: Bool { true }

    public func authorize(_ request: inout URLRequest) async throws {
        let token = try await session.accessToken()
        request.setValue(nil, forHTTPHeaderField: "x-aerocred-nonce")
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
    }

    /// After a 401, drop the access token so the retry refreshes it.
    public func didReceiveUnauthorized() async {
        await session.invalidateAccessToken()
    }
}
