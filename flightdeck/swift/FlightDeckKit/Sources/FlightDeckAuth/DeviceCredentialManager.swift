import Foundation

public enum CredentialInstallError: Error, LocalizedError, Equatable, Sendable {
    case notForThisDevice
    case expired(Date)

    public var errorDescription: String? {
        switch self {
        case .notForThisDevice:
            return "This credential was issued to a different device key. Send this device's key to the operator and ask for a new one."
        case let .expired(date):
            return "This credential expired on \(date.formatted(date: .abbreviated, time: .omitted))."
        }
    }
}

/// Device-key and credential operations for the registration flow: show the
/// device key, install the credential the operator issued, report status.
public struct DeviceCredentialManager: Sendable {
    private let credentials: CredentialStore
    private let bridge: any HolderBridge

    public init(credentials: CredentialStore = CredentialStore(), bridge: any HolderBridge = CHolderBridge()) {
        self.credentials = credentials
        self.bridge = bridge
    }

    /// This device's public key as a JWK, creating the key on first use.
    public func deviceKeyJwk() throws -> String {
        try DeviceSigningKey.loadOrCreate().publicJwkJson
    }

    /// Checks the credential is bound to this device and not expired, then stores it.
    @discardableResult
    public func install(_ credential: String, now: Date = Date()) throws -> CredentialInfo {
        let trimmed = credential.trimmingCharacters(in: .whitespacesAndNewlines)
        let info = try bridge.inspect(credential: trimmed, deviceJwkJson: deviceKeyJwk())
        guard info.boundToDevice == true else { throw CredentialInstallError.notForThisDevice }
        if let exp = info.expiresAt, exp <= now { throw CredentialInstallError.expired(exp) }
        try credentials.save(trimmed)
        return info
    }

    /// The stored credential's metadata, or `nil` if there is none (or it cannot be read).
    public func status() -> CredentialInfo? {
        guard let credential = credentials.load(),
              let jwk = try? DeviceSigningKey.loadOrCreate().publicJwkJson
        else { return nil }
        return try? bridge.inspect(credential: credential, deviceJwkJson: jwk)
    }

    public func removeCredential() {
        credentials.delete()
    }
}
