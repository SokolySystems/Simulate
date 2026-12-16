import AuthgateKit
import Foundation
import Security

/// Identity claims extracted from an OIDC access or ID token JWT.
public struct OidcIdentityClaims: Codable, Equatable, Sendable {
    public let subject: String
    /// Verified email only (`email_verified == true`), matching `sokoly-cloud` `oidc-verifier`.
    public let email: String?
    public let emailVerified: Bool?
    public let preferredUsername: String?
    public let issuer: String
    public let expiresAtUnix: Int64?

    /// Display label preference: verified email, then `preferred_username`, then `subject`.
    public var displayLabel: String {
        email ?? preferredUsername ?? subject
    }

    public init(
        subject: String,
        email: String? = nil,
        emailVerified: Bool? = nil,
        preferredUsername: String? = nil,
        issuer: String,
        expiresAtUnix: Int64? = nil
    ) {
        self.subject = subject
        self.email = email
        self.emailVerified = emailVerified
        self.preferredUsername = preferredUsername
        self.issuer = issuer
        self.expiresAtUnix = expiresAtUnix
    }
}

/// Decodes unencrypted JWT payload claims locally after the OIDC token exchange/refresh.
/// Cryptographic signature verification happens server-side in `authgate` `oidc-verifier`;
/// this extracts display identity and per-user partition keys (`sub` / verified `email` / `exp`).
public enum OidcJwtDecoder {
    public static func decodeClaims(from jwt: String, fallbackIssuer: String) -> OidcIdentityClaims? {
        let parts = jwt.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3, let payloadData = base64UrlDecode(String(parts[1])) else {
            return nil
        }
        guard let obj = (try? JSONSerialization.jsonObject(with: payloadData)) as? [String: Any] else {
            return nil
        }
        let rawSubject = (obj["sub"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard !rawSubject.isEmpty else {
            return nil
        }
        let emailVerified: Bool? = if let num = obj["email_verified"] as? NSNumber,
                                        CFGetTypeID(num) == CFBooleanGetTypeID() {
            num.boolValue
        } else {
            nil
        }
        let rawEmail = (obj["email"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let verifiedEmail = (emailVerified == true && rawEmail?.isEmpty == false) ? rawEmail : nil
        let rawPreferred = (obj["preferred_username"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let preferredUsername = (rawPreferred?.isEmpty == false) ? rawPreferred : nil
        let issuer = ((obj["iss"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines))
            .flatMap { $0.isEmpty ? nil : $0 } ?? fallbackIssuer
        let exp: Int64? = if let n = obj["exp"] as? NSNumber {
            n.int64Value
        } else {
            nil
        }
        return OidcIdentityClaims(
            subject: rawSubject,
            email: verifiedEmail,
            emailVerified: emailVerified,
            preferredUsername: preferredUsername,
            issuer: issuer,
            expiresAtUnix: exp
        )
    }

    private static func base64UrlDecode(_ segment: String) -> Data? {
        var padded = segment
            .replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/")
        let remainder = padded.count % 4
        if remainder > 0 {
            padded += String(repeating: "=", count: 4 - remainder)
        }
        return Data(base64Encoded: padded)
    }
}

/// Persists cached OIDC user claims scoped by BOTH `issuer` and `clientId`, avoiding
/// `AuthgateKit`'s single-clientId Keychain collision across staging/prod issuers.
public final class OidcAccountIdentityStore: @unchecked Sendable {
    private static let service = "com.sokolysystems.flightdeck.oidc-identity"
    private let defaults: UserDefaults
    private let defaultsPrefix: String
    private let useKeychain: Bool

    public init(
        defaults: UserDefaults = .standard,
        defaultsPrefix: String = "sokoly.efb.oidcIdentity.v1",
        useKeychain: Bool = true
    ) {
        self.defaults = defaults
        self.defaultsPrefix = defaultsPrefix
        self.useKeychain = useKeychain
    }

    public func load(for settings: OidcSettings) -> OidcIdentityClaims? {
        let key = Self.accountKey(for: settings)
        let data: Data? = if useKeychain {
            readKeychain(account: key)
        } else {
            defaults.data(forKey: "\(defaultsPrefix).\(key)")
        }
        guard let data else { return nil }
        return try? JSONDecoder().decode(OidcIdentityClaims.self, from: data)
    }

    public func save(_ claims: OidcIdentityClaims, for settings: OidcSettings) {
        guard let data = try? JSONEncoder().encode(claims) else { return }
        let key = Self.accountKey(for: settings)
        if useKeychain {
            writeKeychain(data, account: key)
        } else {
            defaults.set(data, forKey: "\(defaultsPrefix).\(key)")
        }
    }

    public func clear(for settings: OidcSettings) {
        let key = Self.accountKey(for: settings)
        if useKeychain {
            deleteKeychain(account: key)
        } else {
            defaults.removeObject(forKey: "\(defaultsPrefix).\(key)")
        }
    }

    /// Validates/refreshes the active OIDC session live and caches the caller's `sub`/`email`.
    @discardableResult
    public static func refreshAndCacheIdentity(
        session: OidcSession,
        settings: OidcSettings,
        store: OidcAccountIdentityStore = OidcAccountIdentityStore()
    ) async throws -> OidcIdentityClaims {
        do {
            let token = try await session.accessToken()
            let issuerStr = settings.issuer.absoluteString
            let claims = OidcJwtDecoder.decodeClaims(from: token, fallbackIssuer: issuerStr)
                ?? OidcIdentityClaims(
                    subject: settings.issuer.host ?? issuerStr,
                    email: nil,
                    issuer: issuerStr,
                    expiresAtUnix: nil
                )
            store.save(claims, for: settings)
            return claims
        } catch OidcError.notSignedIn {
            store.clear(for: settings)
            throw OidcError.notSignedIn
        }
    }

    /// Signs out of the OIDC session and clears cached user claims.
    public static func signOutAndClearIdentity(
        session: OidcSession,
        settings: OidcSettings,
        store: OidcAccountIdentityStore = OidcAccountIdentityStore()
    ) async {
        store.clear(for: settings)
        await session.signOut()
    }

    static func accountKey(for settings: OidcSettings) -> String {
        "\(settings.issuer.absoluteString)|\(settings.clientId)"
    }

    private func readKeychain(account: String) -> Data? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess else {
            return nil
        }
        return result as? Data
    }

    private func writeKeychain(_ data: Data, account: String) {
        deleteKeychain(account: account)
        let item: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData as String: data,
        ]
        SecItemAdd(item as CFDictionary, nil)
    }

    private func deleteKeychain(account: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
    }
}
