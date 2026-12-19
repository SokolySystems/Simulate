import Foundation
import Testing
@testable import FlightDeckAuth

struct FlightDeckAuthTests {
    @Test("OidcRelayAuthorizer throws notSignedIn when signed out and attaches Bearer when signed in")
    func oidcAuthorizerBehavior() async throws {
        let settings = OidcSettings(
            issuer: URL(string: "https://auth.example.test/auth/v1/")!,
            clientId: "flightdeck-ipad",
            redirectUri: URL(string: "flightdeck://oauth/callback")!,
            scopes: ["openid", "email"]
        )
        let signedOutSession = OidcSession(
            client: OidcClient(settings: settings),
            store: InMemoryRefreshTokenStore(snapshot: nil)
        )
        let signedOutAuthorizer = OidcRelayAuthorizer(session: signedOutSession)
        #expect(signedOutAuthorizer.retriesOnUnauthorized)
        var req = URLRequest(url: URL(string: "https://api.example.test/v1/nms/notams/layers")!)
        await #expect(throws: OidcError.notSignedIn) {
            try await signedOutAuthorizer.authorize(&req)
        }

        let snapshot = OidcTokenSnapshot(
            accessToken: "jwt-access-123",
            accessTokenExpiry: Date().addingTimeInterval(3600),
            refreshToken: "refresh-123",
            idToken: nil
        )
        let signedInSession = OidcSession(
            client: OidcClient(settings: settings),
            store: InMemoryRefreshTokenStore(snapshot: snapshot)
        )
        let signedInAuthorizer = OidcRelayAuthorizer(session: signedInSession)
        var authedReq = URLRequest(url: URL(string: "https://api.example.test/v1/nms/notams/layers")!)
        try await signedInAuthorizer.authorize(&authedReq)
        #expect(authedReq.value(forHTTPHeaderField: "Authorization") == "Bearer jwt-access-123")
    }
}

private final class InMemoryRefreshTokenStore: OidcRefreshTokenStore, OidcTokenSnapshotStore, @unchecked Sendable {
    private let lock = NSLock()
    private var token: String?
    private var snapshot: OidcTokenSnapshot?

    init(snapshot: OidcTokenSnapshot?) {
        self.snapshot = snapshot
        self.token = snapshot?.refreshToken
    }

    func load() -> String? {
        lock.withLock { token }
    }

    func save(_ token: String?) {
        lock.withLock { self.token = token }
    }

    func loadSnapshot() -> OidcTokenSnapshot? {
        lock.withLock { snapshot }
    }

    func saveSnapshot(_ snapshot: OidcTokenSnapshot?) {
        lock.withLock { self.snapshot = snapshot }
    }
}
