import FlightDeckAuth
import Foundation
import Security

/// Connection and protocol defaults for the `sokoly-cloud` `leidos-relay` service.
public struct BriefingRelaySettings: Codable, Equatable, Sendable {
    public var baseURLString: String
    public var webUserName: String
    public var notABriefing: Bool
    public var planType: BriefingPlanType
    public var corridorWidthNm: Int
    public var areaRadiusNm: Int
    public var departureLeadMinutes: Int

    public init(
        baseURLString: String = "https://api-test.sokoly.systems",
        webUserName: String = "",
        notABriefing: Bool = true,
        planType: BriefingPlanType = .icao,
        corridorWidthNm: Int = 25,
        areaRadiusNm: Int = 25,
        departureLeadMinutes: Int = 30
    ) {
        self.baseURLString = baseURLString.trimmingCharacters(in: .whitespacesAndNewlines)
        self.webUserName = webUserName.trimmingCharacters(in: .whitespacesAndNewlines)
        self.notABriefing = notABriefing
        self.planType = planType
        self.corridorWidthNm = min(max(corridorWidthNm, 25), 100)
        self.areaRadiusNm = min(max(areaRadiusNm, 2), 100)
        self.departureLeadMinutes = min(max(departureLeadMinutes, 5), 180)
    }

    public var normalizedBaseURL: URL? {
        let trimmed = baseURLString
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard !trimmed.isEmpty,
              let url = URL(string: trimmed),
              let scheme = url.scheme?.lowercased(),
              scheme == "http" || scheme == "https",
              url.host != nil else {
            return nil
        }
        return url
    }
}

/// Current client-to-Sokoly-Cloud authentication state (Step-1 Dev Stub -> Step-2 Passkey / Sign in with Apple).
public enum BriefingAuthState: Equatable, Sendable {
    case signedOut
    case devStubToken(source: String)
    case cloudSession(provider: String, subject: String)
    /// An aerocred credential bound to this device's Secure Enclave key.
    case deviceCredential(expiresAt: Date?)

    public var badgeText: String {
        switch self {
        case .signedOut:
            return "Signed Out"
        case let .devStubToken(source):
            return "Dev Stub Token (\(source))"
        case let .cloudSession(provider, subject):
            return "\(provider) · \(subject)"
        case let .deviceCredential(expiresAt):
            if let expiresAt {
                return "Device Credential · until \(expiresAt.formatted(date: .abbreviated, time: .omitted))"
            }
            return "Device Credential"
        }
    }

    public var isAuthenticated: Bool {
        switch self {
        case .signedOut: false
        case .devStubToken, .cloudSession, .deviceCredential: true
        }
    }
}

/// Strict OIDC authentication status required for ICAO flight plan filing (fail-closed; never uses aerocred or stub tokens).
public enum FilingAuthStatus: Equatable, Sendable {
    case authenticated(userId: String, displayName: String, provider: String, expiresAtUnix: Int64?)
    case signInRequired(reason: String)
    case oidcNotConfigured(reason: String)

    public var isAuthenticated: Bool {
        if case .authenticated = self { return true }
        return false
    }
}

/// Token provider boundary so Step-2 Passkey / Sign in with Apple session tokens drop in without altering callers.
public protocol BriefingAuthProvider: Sendable {
    func currentAuthState() -> BriefingAuthState
    func resolveAuthorizationToken() -> String
    /// How to authenticate requests to the relay in `settings`: the device's aerocred
    /// credential when one is installed, otherwise a stub token if configured
    /// (transitional; only old stub relays accept it).
    func makeAuthorizer(for settings: BriefingRelaySettings) throws -> any RelayAuthorizationProvider
}

/// Persistent store for relay settings (`UserDefaults`) and `STUB_BEARER_TOKEN` (`Keychain` + optional `Info.plist` dev config).
public final class BriefingSettingsStore: BriefingAuthProvider, @unchecked Sendable {
    private let defaults: UserDefaults
    private let settingsKey: String
    private let fallbackTokenKey: String
    private let useKeychain: Bool
    private let bundle: Bundle?
    private let identityStore: OidcAccountIdentityStore
    private let keychainService = "com.sokolysystems.sokolyefb.briefing-relay"
    private let keychainAccount = "stub-bearer-token"

    public init(
        defaults: UserDefaults = .standard,
        settingsKey: String = "sokoly.efb.briefingSettings.v1",
        useKeychain: Bool = true,
        bundle: Bundle? = nil
    ) {
        self.defaults = defaults
        self.settingsKey = settingsKey
        self.fallbackTokenKey = "\(settingsKey).token"
        self.useKeychain = useKeychain
        self.bundle = bundle ?? (useKeychain ? .main : nil)
        self.identityStore = OidcAccountIdentityStore(
            defaults: defaults,
            defaultsPrefix: "\(settingsKey).oidcIdentity",
            useKeychain: useKeychain
        )
    }

    public func loadSettings() -> BriefingRelaySettings {
        if let data = defaults.data(forKey: settingsKey),
           let decoded = try? JSONDecoder().decode(BriefingRelaySettings.self, from: data) {
            return decoded
        }
        let bundledUrl = Self.nonEmptyPlistString("SokolyBriefingRelayURL", in: bundle)
        return BriefingRelaySettings(baseURLString: bundledUrl ?? "https://api-test.sokoly.systems")
    }

    public func saveSettings(_ settings: BriefingRelaySettings) {
        var sanitized = settings
        sanitized.corridorWidthNm = min(max(settings.corridorWidthNm, 25), 100)
        sanitized.areaRadiusNm = min(max(settings.areaRadiusNm, 2), 100)
        sanitized.departureLeadMinutes = min(max(settings.departureLeadMinutes, 5), 180)
        guard let data = try? JSONEncoder().encode(sanitized) else { return }
        defaults.set(data, forKey: settingsKey)
    }

    public func loadUserOverrideToken() -> String {
        if useKeychain, let token = readKeychainToken(), !token.isEmpty {
            return token
        }
        return defaults.string(forKey: fallbackTokenKey) ?? ""
    }

    public func hasBundledDevToken() -> Bool {
        Self.nonEmptyPlistString("SokolyBriefingStubToken", in: bundle) != nil
    }

    public func loadBearerToken() -> String {
        let userToken = loadUserOverrideToken().trimmingCharacters(in: .whitespacesAndNewlines)
        if !userToken.isEmpty {
            return userToken
        }
        return Self.nonEmptyPlistString("SokolyBriefingStubToken", in: bundle) ?? ""
    }

    public func cachedOidcIdentity() -> OidcIdentityClaims? {
        guard let settings = oidcSettings() else { return nil }
        return identityStore.load(for: settings)
    }

    public func currentAuthState() -> BriefingAuthState {
        // Same order as `makeAuthorizer`: a passkey sign-in wins over everything else.
        if let session = oidcSession, session.isSignedIn, let settings = oidcSettings() {
            let claims = identityStore.load(for: settings)
            let subject = claims?.email ?? claims?.subject ?? (settings.issuer.host ?? settings.issuer.absoluteString)
            return .cloudSession(provider: "Passkey", subject: subject)
        }
        if useKeychain, let info = DeviceCredentialManager().status() {
            return .deviceCredential(expiresAt: info.expiresAt)
        }
        let userToken = loadUserOverrideToken().trimmingCharacters(in: .whitespacesAndNewlines)
        if !userToken.isEmpty {
            return .devStubToken(source: useKeychain ? "Keychain" : "Test Defaults")
        }
        if Self.nonEmptyPlistString("SokolyBriefingStubToken", in: bundle) != nil {
            return .devStubToken(source: "Local Dev Build Config")
        }
        return .signedOut
    }

    /// Strict fail-closed OIDC filing gate: device credentials (`aerocred`) and dev stub tokens never unlock filing.
    public func filingAuthStatus() -> FilingAuthStatus {
        guard let settings = oidcSettings(), let session = oidcSession else {
            return .oidcNotConfigured(
                reason: "OIDC sign-in is not configured in this build. Configure FLIGHTDECK_OIDC_ISSUER to enable flight plan filing."
            )
        }
        guard session.isSignedIn else {
            return .signInRequired(
                reason: "Sign in with your OIDC account to file, amend, activate, cancel, or close flight plans."
            )
        }
        let issuerHost = settings.issuer.host ?? settings.issuer.absoluteString
        if let claims = identityStore.load(for: settings) {
            let userId = "oidc:\(issuerHost):\(claims.subject)"
            let displayName = claims.email ?? claims.subject
            return .authenticated(
                userId: userId,
                displayName: displayName,
                provider: "OIDC",
                expiresAtUnix: claims.expiresAtUnix
            )
        }
        return .authenticated(
            userId: "oidc:\(issuerHost):session",
            displayName: issuerHost,
            provider: "OIDC",
            expiresAtUnix: nil
        )
    }

    /// Converts strict OIDC `filingAuthStatus()` into the `icao-fpl` `AuthSessionGate` DTO.
    public func authSessionGate() -> AuthSessionGate {
        switch filingAuthStatus() {
        case let .authenticated(userId, _, _, expiresAtUnix):
            return .authenticated(userId: userId, expiresAtUnix: expiresAtUnix)
        case .signInRequired, .oidcNotConfigured:
            return .signedOut
        }
    }

    /// Strict OIDC authorizer for flight plan filing (never falls back to aerocred or stub tokens).
    public func makeOidcFilingAuthorizer() throws -> OidcRelayAuthorizer {
        guard let session = oidcSession, session.isSignedIn else {
            throw BriefingClientError.signInRequired
        }
        return OidcRelayAuthorizer(session: session)
    }

    /// Refreshes/validates the active OIDC filing session live before a filing network action.
    @discardableResult
    public func ensureFreshOidcFilingSession() async throws -> OidcIdentityClaims {
        guard let settings = oidcSettings(), let session = oidcSession else {
            throw BriefingClientError.signInRequired
        }
        do {
            return try await OidcAccountIdentityStore.refreshAndCacheIdentity(
                session: session,
                settings: settings,
                store: identityStore
            )
        } catch OidcError.notSignedIn {
            identityStore.clear(for: settings)
            throw BriefingClientError.signInRequired
        }
    }

    /// Signs out of the OIDC session and clears cached identity claims.
    public func signOutOidc() async {
        guard let settings = oidcSettings(), let session = oidcSession else { return }
        await OidcAccountIdentityStore.signOutAndClearIdentity(
            session: session,
            settings: settings,
            store: identityStore
        )
    }

    public func resolveAuthorizationToken() -> String {
        loadBearerToken()
    }

    /// OIDC sign-in settings from the app bundle (`FlightDeckOidcIssuer`, `FlightDeckOidcClientId`),
    /// nil when the build has no identity service configured.
    public func oidcSettings() -> OidcSettings? {
        guard let issuer = Self.nonEmptyPlistString("FlightDeckOidcIssuer", in: bundle).flatMap(URL.init(string:)),
              let clientId = Self.nonEmptyPlistString("FlightDeckOidcClientId", in: bundle) else { return nil }
        return OidcSettings(issuer: issuer, clientId: clientId, redirectUri: URL(string: "flightdeck://oauth/callback")!)
    }

    /// Whether per-device aerocred credentials may be used (`FLIGHTDECK_DEVICE_CREDENTIALS`).
    /// Off only when passkey sign-in is configured: then the passkey is the only way in.
    public var deviceCredentialsEnabled: Bool {
        guard oidcSettings() != nil else { return true }
        let raw = Self.nonEmptyPlistString("FlightDeckDeviceCredentials", in: bundle)?.uppercased()
        return raw.map { ["YES", "1", "TRUE"].contains($0) } ?? true
    }

    /// Passkey sign-in is configured and the user has not signed in (Brief should sign in first).
    public var needsSignIn: Bool {
        guard let session = oidcSession else { return false }
        return !session.isSignedIn && !deviceCredentialsEnabled
    }

    /// The app's one OIDC session (refresh token in the Keychain), nil without OIDC settings.
    public var oidcSession: OidcSession? {
        guard useKeychain, let settings = oidcSettings() else { return nil }
        return OidcSessionRegistry.shared.session(for: settings)
    }

    public func makeAuthorizer(for settings: BriefingRelaySettings) throws -> any RelayAuthorizationProvider {
        try makeAuthorizer(
            for: settings,
            challengePath: AerocredRelayAuthorizer.defaultChallengePath,
            expectedPurpose: nil
        )
    }

    /// Authorizer targeting `sokoly-cloud` `nms-relay` (`/v1/nms/auth/challenge`, purpose `nms-notams`).
    ///
    /// A challenge nonce issued by `leidos-relay` (`/v1/auth/challenge`) is rejected by `nms-relay`
    /// with 401 (and vice versa), so NMS requests must never share a Leidos authorizer.
    public func makeNmsAuthorizer(for settings: BriefingRelaySettings) throws -> any RelayAuthorizationProvider {
        try makeAuthorizer(
            for: settings,
            challengePath: AerocredRelayAuthorizer.nmsChallengePath,
            expectedPurpose: AerocredRelayAuthorizer.nmsPurpose
        )
    }

    private func makeAuthorizer(
        for settings: BriefingRelaySettings,
        challengePath: String,
        expectedPurpose: String?
    ) throws -> any RelayAuthorizationProvider {
        // Signed in with the identity service: OIDC (design-auth-rauthy §6). Otherwise the
        // aerocred device credential, which stays until every device has moved over.
        if let session = oidcSession, session.isSignedIn {
            return OidcRelayAuthorizer(session: session)
        }
        guard deviceCredentialsEnabled else { throw BriefingClientError.signInRequired }
        let stub = loadBearerToken().trimmingCharacters(in: .whitespacesAndNewlines)
        let hasCredential = useKeychain && CredentialStore().load() != nil
        if !hasCredential, !stub.isEmpty {
            return StaticBearerAuthorizer(token: stub)
        }
        guard let url = settings.normalizedBaseURL else {
            throw BriefingClientError.invalidRelayURL(settings.baseURLString)
        }
        return try AerocredRelayAuthorizer(
            serverURL: url,
            challengePath: challengePath,
            expectedPurpose: expectedPurpose,
            signer: DeviceSigningKey.loadOrCreate()
        )
    }

    public func saveBearerToken(_ rawToken: String) {
        let trimmed = rawToken.trimmingCharacters(in: .whitespacesAndNewlines)
        if useKeychain {
            writeKeychainToken(trimmed)
        } else {
            if trimmed.isEmpty {
                defaults.removeObject(forKey: fallbackTokenKey)
            } else {
                defaults.set(trimmed, forKey: fallbackTokenKey)
            }
        }
    }

    private static func nonEmptyPlistString(_ key: String, in bundle: Bundle?) -> String? {
        guard let raw = bundle?.object(forInfoDictionaryKey: key) as? String else {
            return nil
        }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !trimmed.hasPrefix("$(") else {
            return nil
        }
        return trimmed
    }

    private func readKeychainToken() -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: keychainAccount,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard status == errSecSuccess,
              let data = result as? Data,
              let token = String(data: data, encoding: .utf8) else {
            return nil
        }
        return token
    }

    private func writeKeychainToken(_ token: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: keychainAccount,
        ]
        SecItemDelete(query as CFDictionary)
        guard !token.isEmpty, let data = token.data(using: .utf8) else {
            return
        }
        var add = query
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(add as CFDictionary, nil)
    }
}

/// Persisted active route snapshot used by Siri `CurrentRouteBriefingIntent` when the UI isn't foregrounded.
public struct PersistedRouteSnapshot: Codable, Equatable, Sendable {
    public let departure: String
    public let destination: String
    public let intermediateIdents: [String]
    public let routeString: String
    /// Planned route length; nil in snapshots saved before it was recorded.
    public let distanceNm: Double?
    public let updatedAt: Date

    public init(
        departure: String,
        destination: String,
        intermediateIdents: [String],
        routeString: String,
        distanceNm: Double? = nil,
        updatedAt: Date = Date()
    ) {
        self.departure = departure
        self.destination = destination
        self.intermediateIdents = intermediateIdents
        self.routeString = routeString
        self.distanceNm = distanceNm
        self.updatedAt = updatedAt
    }

    public var displayTitle: String {
        "\(departure) → \(destination)"
    }
}

/// Persistent store for the active route snapshot shared with AppIntents.
public final class RouteSnapshotStore: @unchecked Sendable {
    private let defaults: UserDefaults
    private let storageKey: String

    public init(
        defaults: UserDefaults = .standard,
        storageKey: String = "sokoly.efb.activeRouteSnapshot.v1"
    ) {
        self.defaults = defaults
        self.storageKey = storageKey
    }

    public func load() -> PersistedRouteSnapshot? {
        guard let data = defaults.data(forKey: storageKey),
              let decoded = try? JSONDecoder().decode(PersistedRouteSnapshot.self, from: data) else {
            return nil
        }
        return decoded
    }

    public func save(_ snapshot: PersistedRouteSnapshot?) {
        guard let snapshot else {
            defaults.removeObject(forKey: storageKey)
            return
        }
        guard let data = try? JSONEncoder().encode(snapshot) else { return }
        defaults.set(data, forKey: storageKey)
    }
}

/// Kind of briefing requested from Leidos.
public enum BriefingKind: Equatable, Sendable {
    case route(departure: String, destination: String, routeString: String, corridorWidthNm: Int)
    case area(fixName: String, radiusNm: Int)

    /// Airports whose runway/fuel/procedure NOTAMs are graded up (design-briefing-map §5.7).
    public var keyAirports: [String] {
        switch self {
        case let .route(departure, destination, _, _): [departure, destination]
        case let .area(fixName, _): [fixName]
        }
    }

    public var displayTitle: String {
        switch self {
        case let .route(departure, destination, _, _):
            return "\(departure) → \(destination)"
        case let .area(fixName, radiusNm):
            return "\(fixName) (\(radiusNm) NM Area)"
        }
    }
}

/// Category of an actionable item extracted from Leidos `NGBWeatherBriefing`.
public enum BriefingHazardCategory: String, Codable, CaseIterable, Identifiable, Sendable {
    case tfr
    case closedUnsafeNotam
    case notam
    case weatherAdvisory
    case metar
    case taf
    case pirep
    /// A non-empty NGB section this app does not recognise (design-briefing-map §5.7 fallback).
    case unclassified

    public var id: String { rawValue }

    public var shortLabel: String {
        switch self {
        case .tfr: "TFR"
        case .closedUnsafeNotam: "CLOSED/UNSAFE"
        case .notam: "NOTAM"
        case .weatherAdvisory: "WX ADV"
        case .metar: "METAR"
        case .taf: "TAF"
        case .pirep: "PIREP"
        case .unclassified: "UNCLASSIFIED"
        }
    }

    public var filterGroup: BriefingFilterGroup {
        switch self {
        case .tfr: .tfr
        case .closedUnsafeNotam, .notam: .notam
        case .weatherAdvisory, .pirep: .weather
        case .metar, .taf: .metar
        case .unclassified: .notam
        }
    }
}

/// High-level filter chips shown in the EFB Attention tab and map overlay.
public enum BriefingFilterGroup: String, Codable, CaseIterable, Identifiable, Sendable {
    case tfr = "TFR"
    case notam = "NOTAM"
    case weather = "WX"
    case metar = "METAR"

    public var id: String { rawValue }
}

/// Briefing panel filter chips (design-briefing-map §5.3). Every item belongs to exactly one,
/// and the same selection filters the panel and the map.
public enum BriefingItemFilter: String, Codable, CaseIterable, Identifiable, Sendable {
    case closed = "Closed"
    case tfr = "TFR"
    case areas = "Areas"
    case airport = "Airport"
    case obstacles = "Obstacles"
    case weather = "Weather"

    public var id: String { rawValue }

    public static func of(_ item: BriefingAttentionItem) -> BriefingItemFilter {
        switch item.category {
        case .closedUnsafeNotam: return .closed
        case .tfr: return .tfr
        case .weatherAdvisory, .metar, .taf, .pirep: return .weather
        case .notam, .unclassified:
            if item.notamKeyword == "OBST" { return .obstacles }
            if item.notamKeyword == "AIRSPACE" || item.sections.contains("uoa")
                || item.geometry?.closedPolygonRingLonLat() != nil {
                return .areas
            }
            return .airport
        }
    }
}

/// Operational severity of an extracted briefing attention item.
public enum BriefingSeverity: String, Codable, Comparable, Sendable {
    case warning
    case caution
    case advisory
    /// Informational only: never drawn on the map, listed in the panel's "other" group.
    case info

    private var sortRank: Int {
        switch self {
        case .warning: 0
        case .caution: 1
        case .advisory: 2
        case .info: 3
        }
    }

    /// Design invariant (design-briefing-map §5.7): warning and caution items are always shown
    /// one by one; only advisory and info may be collapsed or folded into an airport badge.
    public var mustShowIndividually: Bool {
        self == .warning || self == .caution
    }

    public static func < (lhs: BriefingSeverity, rhs: BriefingSeverity) -> Bool {
        lhs.sortRank < rhs.sortRank
    }
}

/// Spatial footprint parsed from Leidos `GeodeticGeometryWS`.
public enum BriefingGeometry: Codable, Equatable, Sendable {
    case point(latitudeDeg: Double, longitudeDeg: Double)
    case polygon(ringLonLat: [[Double]])
    case circle(centerLatitudeDeg: Double, centerLongitudeDeg: Double, radiusNm: Double)

    /// Expands circle or returns polygon ring as `[[lon, lat], ...]` closed GeoJSON coordinates.
    public func closedPolygonRingLonLat(segments: Int = 36) -> [[Double]]? {
        switch self {
        case .point:
            return nil
        case let .polygon(ring):
            guard ring.count >= 3 else { return nil }
            var out = ring
            if let first = ring.first, let last = ring.last, first != last {
                out.append(first)
            }
            return out
        case let .circle(latDeg, lonDeg, radiusNm):
            let clampedSteps = max(segments, 12)
            let earthRadiusNm = 3440.065
            let angDist = max(radiusNm, 0.25) / earthRadiusNm
            let lat1 = latDeg * .pi / 180.0
            let lon1 = lonDeg * .pi / 180.0
            var ring: [[Double]] = []
            ring.reserveCapacity(clampedSteps + 1)
            for idx in 0...clampedSteps {
                let brg = 2.0 * .pi * Double(idx % clampedSteps) / Double(clampedSteps)
                let sinLat2 = sin(lat1) * cos(angDist) + cos(lat1) * sin(angDist) * cos(brg)
                let lat2 = asin(min(max(sinLat2, -1.0), 1.0))
                let lon2 = lon1 + atan2(
                    sin(brg) * sin(angDist) * cos(lat1),
                    cos(angDist) - sin(lat1) * sin(lat2)
                )
                ring.append([lon2 * 180.0 / .pi, lat2 * 180.0 / .pi])
            }
            return ring
        }
    }
}

/// Vertical extent of a briefing item, in feet. Either bound may be open (nil).
public struct BriefingAltitudeRange: Codable, Equatable, Sendable {
    public enum Datum: String, Codable, Sendable {
        case agl, msl
    }

    /// Lower bound; 0 means the surface.
    public let lowerFt: Int?
    public let upperFt: Int?
    public let datum: Datum
    /// When the lower bound is itself a range (a G-AIRMET icing base "FRZLVL 050-090"), its top.
    public let lowerUpperFt: Int?

    public init(lowerFt: Int?, upperFt: Int?, datum: Datum, lowerUpperFt: Int? = nil) {
        self.lowerFt = lowerFt
        self.upperFt = upperFt
        self.datum = datum
        self.lowerUpperFt = lowerUpperFt
    }

    /// `SFC–200 ft AGL`, `5,000–9,000 ft–FL190`, `FL300–FL420`.
    public var label: String {
        func ft(_ v: Int) -> String {
            if v == 0 { return "SFC" }
            if datum == .msl, v >= 18_000 { return String(format: "FL%03d", v / 100) }
            return v.formatted(.number.grouping(.automatic)) + " ft"
        }
        var lower = lowerFt.map(ft) ?? "?"
        if let lowerUpperFt, let lowerFt, lowerUpperFt > lowerFt {
            lower = "\(lower)…\(ft(lowerUpperFt))"
        }
        let upper = upperFt.map(ft) ?? "?"
        return "\(lower)–\(upper)" + (datum == .agl ? " AGL" : "")
    }
}

/// When and where the planned flight meets an area item (`ngbSummarizationInformation.passingInformation`).
public struct BriefingPassing: Codable, Equatable, Sendable {
    public let earliest: Date
    public let latest: Date
    public let earliestLatitudeDeg: Double?
    public let earliestLongitudeDeg: Double?
    public let latestLatitudeDeg: Double?
    public let latestLongitudeDeg: Double?
    /// Leidos' sentence, e.g. "UOA active while flight estimated to traverse area (0850Z to 0855Z)."
    public let summary: String?

    public init(
        earliest: Date, latest: Date,
        earliestLatitudeDeg: Double? = nil, earliestLongitudeDeg: Double? = nil,
        latestLatitudeDeg: Double? = nil, latestLongitudeDeg: Double? = nil,
        summary: String? = nil
    ) {
        self.earliest = earliest
        self.latest = latest
        self.earliestLatitudeDeg = earliestLatitudeDeg
        self.earliestLongitudeDeg = earliestLongitudeDeg
        self.latestLatitudeDeg = latestLatitudeDeg
        self.latestLongitudeDeg = latestLongitudeDeg
        self.summary = summary
    }
}

/// When a briefing item is in force; either end may be open.
public struct BriefingEffectiveTime: Codable, Equatable, Sendable {
    public let start: Date?
    public let end: Date?

    public init(start: Date?, end: Date?) {
        self.start = start
        self.end = end
    }

    public func isActive(at date: Date) -> Bool {
        (start.map { $0 <= date } ?? true) && (end.map { date < $0 } ?? true)
    }
}

/// Single parsed TFR, NOTAM, METAR/TAF, PIREP, or weather advisory surfaced in the EFB Attention panel & map.
public struct BriefingAttentionItem: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let category: BriefingHazardCategory
    public let severity: BriefingSeverity
    public let code: String
    public let title: String
    public let summary: String
    public let encodedText: String
    public let plainText: String
    public let flightCategory: String?
    public let latitudeDeg: Double?
    public let longitudeDeg: Double?
    public let geometry: BriefingGeometry?
    public let altitudeLabel: String?
    /// NOTAM keyword without the `_NOTAM_KEYWORD` suffix (`RWY`, `OBST`, …); nil for non-NOTAMs.
    public let notamKeyword: String?
    /// Every NGB section this item was listed in (`ddntm`, `ntmdep`, …).
    public let sections: [String]
    /// Vertical extent in feet (design-briefing-map §7.1); `altitudeLabel` is generated from it.
    public let altitude: BriefingAltitudeRange?
    /// When and where the planned flight meets this item (area items only, from Leidos).
    public let passing: BriefingPassing?
    /// When the item is in force.
    public let effective: BriefingEffectiveTime?

    public init(
        id: String,
        category: BriefingHazardCategory,
        severity: BriefingSeverity,
        code: String,
        title: String,
        summary: String,
        encodedText: String = "",
        plainText: String = "",
        flightCategory: String? = nil,
        latitudeDeg: Double? = nil,
        longitudeDeg: Double? = nil,
        geometry: BriefingGeometry? = nil,
        altitudeLabel: String? = nil,
        notamKeyword: String? = nil,
        sections: [String] = [],
        altitude: BriefingAltitudeRange? = nil,
        passing: BriefingPassing? = nil,
        effective: BriefingEffectiveTime? = nil
    ) {
        self.id = id
        self.category = category
        self.severity = severity
        self.code = code
        self.title = title
        self.summary = summary
        self.encodedText = encodedText
        self.plainText = plainText
        self.flightCategory = flightCategory
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.geometry = geometry
        self.altitudeLabel = altitudeLabel
        self.notamKeyword = notamKeyword
        self.sections = sections
        self.altitude = altitude
        self.passing = passing
        self.effective = effective
    }

    /// The same item with `uoa` data merged in: geometry, altitude, passing and effective time
    /// come from the `uoa` entry; id, text, keyword and severity stay with the NOTAM.
    func mergingUoa(_ uoa: BriefingAttentionItem) -> BriefingAttentionItem {
        BriefingAttentionItem(
            id: id,
            category: category,
            severity: min(severity, uoa.severity),
            code: code,
            title: title,
            summary: summary,
            encodedText: encodedText,
            plainText: plainText,
            flightCategory: flightCategory,
            latitudeDeg: uoa.latitudeDeg ?? latitudeDeg,
            longitudeDeg: uoa.longitudeDeg ?? longitudeDeg,
            geometry: uoa.geometry ?? geometry,
            altitudeLabel: uoa.altitudeLabel ?? altitudeLabel,
            notamKeyword: notamKeyword,
            sections: sections.contains("uoa") ? sections : sections + ["uoa"],
            altitude: uoa.altitude ?? altitude,
            passing: uoa.passing ?? passing,
            effective: effective ?? uoa.effective
        )
    }

    public var hasLocation: Bool {
        latitudeDeg != nil && longitudeDeg != nil
    }
}

/// What the parser needs to know about the flight to grade NOTAMs (design-briefing-map §5.7).
public struct NgbParseContext: Codable, Equatable, Sendable {
    /// Departure, destination and filed alternates (ICAO or FAA ids).
    public var keyAirports: [String]
    /// IFR flights grade NAVAID NOTAMs as caution; nil is treated as IFR (the stricter choice).
    public var flightRules: BriefingFlightRules?

    public init(keyAirports: [String] = [], flightRules: BriefingFlightRules? = nil) {
        self.keyAirports = keyAirports
        self.flightRules = flightRules
    }
}

/// Structured summary and Siri/Foundation-Models-ready prompt context for a fetched briefing.
public struct BriefingDigest: Codable, Equatable, Sendable {
    public let headline: String
    public let spokenSummary: String
    public let tfrCount: Int
    public let closedUnsafeNotamCount: Int
    public let weatherHazardCount: Int
    public let notamCount: Int
    public let stationCategories: [String: String]
    public let topAttentionSummaries: [String]
    public let aiPromptContext: String

    public init(
        headline: String,
        spokenSummary: String,
        tfrCount: Int,
        closedUnsafeNotamCount: Int,
        weatherHazardCount: Int,
        notamCount: Int,
        stationCategories: [String: String],
        topAttentionSummaries: [String],
        aiPromptContext: String
    ) {
        self.headline = headline
        self.spokenSummary = spokenSummary
        self.tfrCount = tfrCount
        self.closedUnsafeNotamCount = closedUnsafeNotamCount
        self.weatherHazardCount = weatherHazardCount
        self.notamCount = notamCount
        self.stationCategories = stationCategories
        self.topAttentionSummaries = topAttentionSummaries
        self.aiPromptContext = aiPromptContext
    }
}

/// Abstraction for deterministic and future Apple Foundation Models (`LanguageModelSession`) briefing summaries.
public protocol BriefingSummaryProvider: Sendable {
    func summarize(
        kind: BriefingKind,
        tailNumber: String,
        items: [BriefingAttentionItem]
    ) -> BriefingDigest
}

/// Fast, deterministic on-device summarizer that also prepares `aiPromptContext` for Foundation Models.
public struct RuleBasedBriefingSummarizer: BriefingSummaryProvider {
    public init() {}

    public func summarize(
        kind: BriefingKind,
        tailNumber: String,
        items: [BriefingAttentionItem]
    ) -> BriefingDigest {
        let tfrCount = items.filter { $0.category == .tfr }.count
        let closedCount = items.filter { $0.category == .closedUnsafeNotam }.count
        let wxCount = items.filter {
            $0.category == .weatherAdvisory || $0.category == .pirep
        }.count
        let notamCount = items.filter { $0.category == .notam && $0.severity != .info }.count

        var stationCats: [String: String] = [:]
        for item in items where item.category == .metar {
            if let cat = item.flightCategory, !cat.isEmpty, !item.code.isEmpty {
                stationCats[item.code] = cat
            }
        }

        let sortedAlerts = items
            .filter { $0.category != .metar && $0.category != .taf }
            .sorted { lhs, rhs in
                if lhs.severity != rhs.severity {
                    return lhs.severity < rhs.severity
                }
                return lhs.title < rhs.title
            }
        let topSummaries = Array(sortedAlerts.prefix(5).map { "\($0.title): \($0.summary)" })

        var headlineParts: [String] = []
        if tfrCount > 0 { headlineParts.append("\(tfrCount) TFR") }
        if closedCount > 0 { headlineParts.append("\(closedCount) Closed/Unsafe") }
        if wxCount > 0 { headlineParts.append("\(wxCount) WX Adv") }
        if notamCount > 0 { headlineParts.append("\(notamCount) NOTAM") }
        if !stationCats.isEmpty {
            let catText = stationCats.keys.sorted().prefix(3).compactMap { key in
                stationCats[key].map { "\(key) \($0)" }
            }.joined(separator: ", ")
            if !catText.isEmpty {
                headlineParts.append(catText)
            }
        }

        let headline = headlineParts.isEmpty
            ? "Briefing ready for \(kind.displayTitle)"
            : headlineParts.joined(separator: " · ")

        let metarPhrase: String = {
            guard !stationCats.isEmpty else { return "" }
            let pairs = stationCats.keys.sorted().prefix(3).compactMap { key in
                stationCats[key].map { "\(key) is \($0)" }
            }
            return pairs.isEmpty ? "" : pairs.joined(separator: ", ") + ". "
        }()

        let spokenSummary =
            "Briefing for \(kind.displayTitle), aircraft \(tailNumber). "
            + metarPhrase
            + "\(tfrCount) TFRs, \(closedCount) closed or unsafe NOTAMs, "
            + "\(wxCount) weather advisories, and \(notamCount) general NOTAMs."

        let contextLines = ([spokenSummary] + topSummaries).joined(separator: "\n- ")

        return BriefingDigest(
            headline: headline,
            spokenSummary: spokenSummary,
            tfrCount: tfrCount,
            closedUnsafeNotamCount: closedCount,
            weatherHazardCount: wxCount,
            notamCount: notamCount,
            stationCategories: stationCats,
            topAttentionSummaries: topSummaries,
            aiPromptContext: contextLines
        )
    }
}

/// Combined result of a route or area Leidos briefing (official PDF + structured map hazards + digest).
public struct LeidosBriefingBundle: Equatable, Identifiable, Sendable {
    public let id: UUID
    public let fetchedAt: Date
    public let kind: BriefingKind
    public let aircraftTailNumber: String
    public let aircraftType: String
    public let flightRules: BriefingFlightRules
    public let departureInstantUtc: String
    public let briefingIdentifier: String?
    public let pdfData: Data?
    public let simpleText: String?
    public let attentionItems: [BriefingAttentionItem]
    public let digest: BriefingDigest
    public let upstreamLatencyMs: UInt64

    public init(
        id: UUID = UUID(),
        fetchedAt: Date = Date(),
        kind: BriefingKind,
        aircraftTailNumber: String,
        aircraftType: String,
        flightRules: BriefingFlightRules,
        departureInstantUtc: String,
        briefingIdentifier: String?,
        pdfData: Data?,
        simpleText: String? = nil,
        attentionItems: [BriefingAttentionItem],
        digest: BriefingDigest,
        upstreamLatencyMs: UInt64
    ) {
        self.id = id
        self.fetchedAt = fetchedAt
        self.kind = kind
        self.aircraftTailNumber = aircraftTailNumber
        self.aircraftType = aircraftType
        self.flightRules = flightRules
        self.departureInstantUtc = departureInstantUtc
        self.briefingIdentifier = briefingIdentifier
        self.pdfData = pdfData
        self.simpleText = simpleText
        self.attentionItems = attentionItems
        self.digest = digest
        self.upstreamLatencyMs = upstreamLatencyMs
    }

    /// The same briefing (same `id`) with the official PDF attached once it arrives.
    public func withPdfData(_ pdfData: Data) -> LeidosBriefingBundle {
        LeidosBriefingBundle(
            id: id,
            fetchedAt: fetchedAt,
            kind: kind,
            aircraftTailNumber: aircraftTailNumber,
            aircraftType: aircraftType,
            flightRules: flightRules,
            departureInstantUtc: departureInstantUtc,
            briefingIdentifier: briefingIdentifier,
            pdfData: pdfData,
            simpleText: simpleText,
            attentionItems: attentionItems,
            digest: digest,
            upstreamLatencyMs: upstreamLatencyMs
        )
    }
}

/// Draft briefing parameters derived from the current EFB flight plan and active aircraft profile.
public struct CurrentRouteBriefingDraft: Equatable, Sendable {
    /// ISO 8601 duration (`PT1H25M`) for `distanceNm` at `speedKt`; at least 15 minutes, and a
    /// 5 NM minimum distance. Leidos uses it to place each item along the route in time.
    public static func flightDurationIso(distanceNm: Double, speedKt: Int) -> String {
        let speed = max(speedKt, 45)
        let totalMinutes = max(Int((max(distanceNm, 5.0) / Double(speed) * 60.0).rounded()), 15)
        let hours = min(totalMinutes / 60, 99)
        let mins = totalMinutes % 60
        if hours > 0 && mins > 0 { return "PT\(hours)H\(mins)M" }
        return hours > 0 ? "PT\(hours)H" : "PT\(mins)M"
    }

    public let departure: String
    public let destination: String
    public let routeString: String
    public let flightDurationIso: String
    public let altitudeFt: Int
    public let speedKt: Int
    public let aircraftTailNumber: String
    public let aircraftType: String
    public let flightRules: BriefingFlightRules

    public init(
        departure: String,
        destination: String,
        routeString: String,
        flightDurationIso: String,
        altitudeFt: Int,
        speedKt: Int,
        aircraftTailNumber: String,
        aircraftType: String,
        flightRules: BriefingFlightRules
    ) {
        self.departure = departure
        self.destination = destination
        self.routeString = routeString
        self.flightDurationIso = flightDurationIso
        self.altitudeFt = altitudeFt
        self.speedKt = speedKt
        self.aircraftTailNumber = aircraftTailNumber
        self.aircraftType = aircraftType
        self.flightRules = flightRules
    }
}
