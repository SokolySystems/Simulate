import CryptoKit
import Foundation

/// Signs a holder's key-binding input with ES256 and exposes the public key.
public protocol HolderSigner: Sendable {
    /// `{"kty":"EC","crv":"P-256","x":…,"y":…}`, the key a credential is issued to.
    var publicJwkJson: String { get }
    /// 64-byte JOSE `r || s` signature over `message`.
    func sign(_ message: Data) throws -> Data
}

public enum DeviceKeyError: Error, LocalizedError, Equatable, Sendable {
    case secureEnclaveUnavailable

    public var errorDescription: String? {
        "This device has no Secure Enclave; refusing to fall back to a software key."
    }
}

/// The device key: a Secure Enclave P-256 key on hardware, a software key only in
/// the iOS Simulator. The Keychain holds the Secure Enclave's encrypted handle
/// (`dataRepresentation`), which only this device's Secure Enclave can use.
public final class DeviceSigningKey: HolderSigner, @unchecked Sendable {
    private enum Backing {
        case enclave(SecureEnclave.P256.Signing.PrivateKey)
        case software(P256.Signing.PrivateKey)
    }

    private let backing: Backing
    public let publicJwkJson: String

    private init(_ backing: Backing) {
        self.backing = backing
        switch backing {
        case let .enclave(key): publicJwkJson = Self.jwk(key.publicKey)
        case let .software(key): publicJwkJson = Self.jwk(key.publicKey)
        }
    }

    /// Loads the device key, creating it on first use.
    public static func loadOrCreate() throws -> DeviceSigningKey {
        let item = KeychainItem(account: "device-key")
        #if targetEnvironment(simulator)
        if let raw = item.read(), let key = try? P256.Signing.PrivateKey(rawRepresentation: raw) {
            return DeviceSigningKey(.software(key))
        }
        let key = P256.Signing.PrivateKey()
        try item.write(key.rawRepresentation)
        return DeviceSigningKey(.software(key))
        #else
        guard SecureEnclave.isAvailable else { throw DeviceKeyError.secureEnclaveUnavailable }
        if let blob = item.read(), let key = try? SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: blob) {
            return DeviceSigningKey(.enclave(key))
        }
        let key = try SecureEnclave.P256.Signing.PrivateKey()
        try item.write(key.dataRepresentation)
        return DeviceSigningKey(.enclave(key))
        #endif
    }

    public func sign(_ message: Data) throws -> Data {
        switch backing {
        case let .enclave(key): return try key.signature(for: message).rawRepresentation
        case let .software(key): return try key.signature(for: message).rawRepresentation
        }
    }

    /// JWK for a P-256 public key: uncompressed SEC1 is `0x04 || x || y`.
    static func jwk(_ key: P256.Signing.PublicKey) -> String {
        let point = key.x963Representation
        let x = point.subdata(in: 1..<33)
        let y = point.subdata(in: 33..<65)
        return #"{"kty":"EC","crv":"P-256","x":"\#(base64url(x))","y":"\#(base64url(y))"}"#
    }

    static func base64url(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }
}

/// A software signer, for tests.
public struct SoftwareSigner: HolderSigner {
    private let key: P256.Signing.PrivateKey
    public let publicJwkJson: String

    public init(key: P256.Signing.PrivateKey = P256.Signing.PrivateKey()) {
        self.key = key
        publicJwkJson = DeviceSigningKey.jwk(key.publicKey)
    }

    public func sign(_ message: Data) throws -> Data {
        try key.signature(for: message).rawRepresentation
    }
}
