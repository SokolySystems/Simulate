import Foundation
import Security

/// A generic-password Keychain item that never leaves this device
/// (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`: not synced, not in backups).
struct KeychainItem: Sendable {
    static let service = "com.sokolysystems.flightdeck.aerocred"
    let account: String

    func read() -> Data? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess else { return nil }
        return result as? Data
    }

    func write(_ data: Data) throws {
        delete()
        let item: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData as String: data,
        ]
        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else { throw KeychainError.status(status) }
    }

    func delete() {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
    }
}

public enum KeychainError: Error, LocalizedError, Equatable, Sendable {
    case status(OSStatus)

    public var errorDescription: String? {
        switch self {
        case let .status(code): return "Keychain error \(code)"
        }
    }
}

/// The device's aerocred credential string, kept in the Keychain.
public struct CredentialStore: Sendable {
    private let item = KeychainItem(account: "credential")

    public init() {}

    public func load() -> String? {
        item.read().flatMap { String(data: $0, encoding: .utf8) }.flatMap { $0.isEmpty ? nil : $0 }
    }

    public func save(_ credential: String) throws {
        try item.write(Data(credential.trimmingCharacters(in: .whitespacesAndNewlines).utf8))
    }

    public func delete() {
        item.delete()
    }
}
