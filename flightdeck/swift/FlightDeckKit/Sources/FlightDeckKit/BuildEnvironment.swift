import Foundation
import flightdeck_ffiFFI

/// Compile-time and runtime environment partition for Sokoly EFB.
public enum FlightDeckEnvironment: String, Sendable, Equatable {
    case production
    case staging
}

/// Reason a relay URL, OIDC issuer, or relying party ID failed environment policy validation.
public enum EnvironmentPolicyViolation: Error, Equatable, LocalizedError, Sendable {
    case emptyEndpoint
    case insecureScheme(String)
    case loopbackOrLocalHost(String)
    case stagingHostInProduction(String)
    case malformedURL(String)

    public var errorDescription: String? {
        switch self {
        case .emptyEndpoint:
            return "Endpoint URL is not configured for this build."
        case let .insecureScheme(url):
            return "Endpoint URL must use https:// (\(url))."
        case let .loopbackOrLocalHost(host):
            return "Loopback or local host '\(host)' is not permitted in this build."
        case let .stagingHostInProduction(host):
            return "Staging or test host '\(host)' is rejected in a production build."
        case let .malformedURL(value):
            return "Endpoint URL or host '\(value)' is malformed."
        }
    }
}

/// Fail-closed gate ensuring production builds can never connect to staging/test infrastructure.
public enum FlightDeckBuildGate {
    private static let stagingExactHosts: Set<String> = [
        "api-test.sokoly.systems",
        "auth-staging.sokoly.systems",
        "ffspelabs.leidos.com",
        "api-staging.cgifederal-aim.com",
    ]

    /// Resolves the active environment using a fail-closed AND across Rust, Info.plist, and bundle ID.
    ///
    /// Returns `.staging` **only** when:
    /// 1. Rust was compiled with `--features staging-env` (`rustIsStaging == true`), AND
    /// 2. `FlightDeckBuildEnvironment` in `Info.plist` equals `"staging"` (case-insensitive), AND
    /// 3. If a bundle identifier is present, it ends with `".staging"`.
    public static func resolveEnvironment(
        bundle: Bundle? = .main,
        rustIsStaging: Bool = flightdeck_build_is_staging()
    ) -> FlightDeckEnvironment {
        guard rustIsStaging else { return .production }
        guard let rawEnv = bundle?.object(forInfoDictionaryKey: "FlightDeckBuildEnvironment") as? String else {
            return .production
        }
        let normalizedEnv = rawEnv.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard normalizedEnv == FlightDeckEnvironment.staging.rawValue else {
            return .production
        }
        if let bundleId = bundle?.bundleIdentifier?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(),
           !bundleId.isEmpty {
            guard bundleId.hasSuffix(".staging") else {
                return .production
            }
        }
        return .staging
    }

    /// Validates a briefing/NMS/FPL relay base URL against `environment`.
    public static func validateRelayURL(_ url: URL, for environment: FlightDeckEnvironment) throws {
        try validateHTTPSURL(url, for: environment)
    }

    /// Validates an OIDC issuer URL against `environment`.
    public static func validateOidcIssuer(_ url: URL, for environment: FlightDeckEnvironment) throws {
        try validateHTTPSURL(url, for: environment)
    }

    /// Validates a WebAuthn relying party ID against `environment`.
    public static func validateRelyingPartyId(_ rpId: String, for environment: FlightDeckEnvironment) throws {
        let trimmed = rpId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            throw EnvironmentPolicyViolation.emptyEndpoint
        }
        if trimmed.contains("://") || trimmed.contains("/") || trimmed.contains(":") {
            throw EnvironmentPolicyViolation.malformedURL(trimmed)
        }
        let host = normalizedHost(trimmed)
        guard !host.isEmpty, !host.contains(where: \.isWhitespace) else {
            throw EnvironmentPolicyViolation.malformedURL(trimmed)
        }
        if environment == .production {
            if isLoopbackOrLocalHost(host) {
                throw EnvironmentPolicyViolation.loopbackOrLocalHost(host)
            }
            if isStagingOrTestHost(host) {
                throw EnvironmentPolicyViolation.stagingHostInProduction(host)
            }
        }
    }

    private static func validateHTTPSURL(_ url: URL, for environment: FlightDeckEnvironment) throws {
        guard let scheme = url.scheme?.lowercased() else {
            throw EnvironmentPolicyViolation.malformedURL(url.absoluteString)
        }
        guard let rawHost = url.host, !rawHost.isEmpty else {
            throw EnvironmentPolicyViolation.malformedURL(url.absoluteString)
        }
        let host = normalizedHost(rawHost)
        switch environment {
        case .production:
            guard scheme == "https" else {
                throw EnvironmentPolicyViolation.insecureScheme(url.absoluteString)
            }
            if isLoopbackOrLocalHost(host) {
                throw EnvironmentPolicyViolation.loopbackOrLocalHost(host)
            }
            if isStagingOrTestHost(host) {
                throw EnvironmentPolicyViolation.stagingHostInProduction(host)
            }
        case .staging:
            if scheme == "https" {
                return
            }
            if scheme == "http", ["localhost", "127.0.0.1", "::1"].contains(host) {
                return
            }
            throw EnvironmentPolicyViolation.insecureScheme(url.absoluteString)
        }
    }

    private static func normalizedHost(_ raw: String) -> String {
        raw.trimmingCharacters(in: CharacterSet(charactersIn: "."))
            .lowercased()
    }

    private static func isLoopbackOrLocalHost(_ host: String) -> Bool {
        host == "localhost" || host == "127.0.0.1" || host == "::1" || host.hasSuffix(".local")
    }

    private static func isStagingOrTestHost(_ host: String) -> Bool {
        if stagingExactHosts.contains(host) {
            return true
        }
        return host.split(separator: ".").contains { rawLabel in
            let label = String(rawLabel)
            return label == "staging"
                || label == "test"
                || label.hasSuffix("-staging")
                || label.hasSuffix("-test")
        }
    }
}
