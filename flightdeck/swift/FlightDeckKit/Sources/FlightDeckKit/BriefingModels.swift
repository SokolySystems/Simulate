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

    public func currentAuthState() -> BriefingAuthState {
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

    public func resolveAuthorizationToken() -> String {
        loadBearerToken()
    }

    public func makeAuthorizer(for settings: BriefingRelaySettings) throws -> any RelayAuthorizationProvider {
        let stub = loadBearerToken().trimmingCharacters(in: .whitespacesAndNewlines)
        let hasCredential = useKeychain && CredentialStore().load() != nil
        if !hasCredential, !stub.isEmpty {
            return StaticBearerAuthorizer(token: stub)
        }
        guard let url = settings.normalizedBaseURL else {
            throw BriefingClientError.invalidRelayURL(settings.baseURLString)
        }
        return try AerocredRelayAuthorizer(serverURL: url, signer: DeviceSigningKey.loadOrCreate())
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
    public let updatedAt: Date

    public init(
        departure: String,
        destination: String,
        intermediateIdents: [String],
        routeString: String,
        updatedAt: Date = Date()
    ) {
        self.departure = departure
        self.destination = destination
        self.intermediateIdents = intermediateIdents
        self.routeString = routeString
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
        }
    }

    public var filterGroup: BriefingFilterGroup {
        switch self {
        case .tfr: .tfr
        case .closedUnsafeNotam, .notam: .notam
        case .weatherAdvisory, .pirep: .weather
        case .metar, .taf: .metar
        }
    }
}

/// High-level filter chips shown in the EFB Attention tab and map overlay.
public enum BriefingFilterGroup: String, CaseIterable, Identifiable, Sendable {
    case tfr = "TFR"
    case notam = "NOTAM"
    case weather = "WX"
    case metar = "METAR"

    public var id: String { rawValue }
}

/// Operational severity of an extracted briefing attention item.
public enum BriefingSeverity: String, Codable, Comparable, Sendable {
    case warning
    case caution
    case advisory

    private var sortRank: Int {
        switch self {
        case .warning: 0
        case .caution: 1
        case .advisory: 2
        }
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
        altitudeLabel: String? = nil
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
    }

    public var hasLocation: Bool {
        latitudeDeg != nil && longitudeDeg != nil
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
        let notamCount = items.filter { $0.category == .notam }.count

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
}

/// Draft briefing parameters derived from the current EFB flight plan and active aircraft profile.
public struct CurrentRouteBriefingDraft: Equatable, Sendable {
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
