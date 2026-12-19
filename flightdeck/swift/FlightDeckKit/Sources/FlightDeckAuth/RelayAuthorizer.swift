import Foundation

/// Adds authentication headers to one request to a `sokoly-cloud` relay.
public protocol RelayAuthorizationProvider: Sendable {
    func authorize(_ request: inout URLRequest) async throws
    /// Whether a 401 is worth one retry with freshly authorized headers.
    var retriesOnUnauthorized: Bool { get }
    /// Called after a 401, before the retry: an OIDC authorizer drops its access token so the
    /// retry refreshes it.
    func didReceiveUnauthorized() async
}

extension RelayAuthorizationProvider {
    public var retriesOnUnauthorized: Bool { false }
    public func didReceiveUnauthorized() async {}
}
