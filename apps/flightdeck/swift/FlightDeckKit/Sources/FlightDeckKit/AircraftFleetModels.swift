import Foundation

/// Flight rules supported for Leidos route briefings (`ICAO` vs `DOMESTIC`).
public enum BriefingFlightRules: String, Codable, CaseIterable, Identifiable, Sendable {
    case vfr = "VFR"
    case ifr = "IFR"

    public var id: String { rawValue }
}

/// Flight plan format sent to Leidos `leidos-relay` (`/FP/routeBriefing`).
public enum BriefingPlanType: String, Codable, CaseIterable, Identifiable, Sendable {
    case icao = "ICAO"
    case domestic = "DOMESTIC"

    public var id: String { rawValue }
}

/// Pilot-managed aircraft profile storing tail number, ICAO type, and default cruise/briefing metrics.
public struct UserAircraftProfile: Codable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public var tailNumber: String
    public var icaoType: String
    public var displayName: String
    public var cruiseKtas: Double
    public var fuelFlowGph: Double
    public var defaultCruiseAltitudeFt: Int
    public var defaultFlightRules: BriefingFlightRules
    public var isDefault: Bool

    public init(
        id: UUID = UUID(),
        tailNumber: String,
        icaoType: String = "C172",
        displayName: String = "",
        cruiseKtas: Double = 115.0,
        fuelFlowGph: Double = 9.0,
        defaultCruiseAltitudeFt: Int = 5500,
        defaultFlightRules: BriefingFlightRules = .vfr,
        isDefault: Bool = false
    ) {
        self.id = id
        self.tailNumber = Self.normalizeTailNumber(tailNumber)
        self.icaoType = Self.normalizeIcaoType(icaoType)
        self.displayName = displayName.trimmingCharacters(in: .whitespacesAndNewlines)
        self.cruiseKtas = min(max(cruiseKtas, 45.0), 480.0)
        self.fuelFlowGph = min(max(fuelFlowGph, 2.0), 180.0)
        self.defaultCruiseAltitudeFt = min(max(defaultCruiseAltitudeFt, 500), 45_000)
        self.defaultFlightRules = defaultFlightRules
        self.isDefault = isDefault
    }

    /// Normalizes a tail number or callsign to Leidos `[A-Z0-9]{2,7}`.
    public static func normalizeTailNumber(_ raw: String) -> String {
        let filtered = raw
            .uppercased()
            .unicodeScalars
            .filter { ($0.value >= 65 && $0.value <= 90) || ($0.value >= 48 && $0.value <= 57) }
        return String(String.UnicodeScalarView(filtered).prefix(7))
    }

    /// Normalizes an ICAO aircraft type designator (`C172`, `SR22`, `PA28`).
    public static func normalizeIcaoType(_ raw: String) -> String {
        let filtered = raw
            .uppercased()
            .unicodeScalars
            .filter { ($0.value >= 65 && $0.value <= 90) || ($0.value >= 48 && $0.value <= 57) }
        let str = String(String.UnicodeScalarView(filtered).prefix(4))
        return str.isEmpty ? "C172" : str
    }

    public var isValidTailNumber: Bool {
        let count = tailNumber.count
        return count >= 2 && count <= 7
    }

    public var shortLabel: String {
        "\(tailNumber) · \(icaoType)"
    }

    /// Starter fleet seeded on first launch so pilots can brief immediately or customize their own tails.
    public static let starterFleet: [UserAircraftProfile] = [
        UserAircraftProfile(
            tailNumber: "N172SP",
            icaoType: "C172",
            displayName: "Skyhawk 172SP",
            cruiseKtas: 118.0,
            fuelFlowGph: 9.2,
            defaultCruiseAltitudeFt: 5500,
            defaultFlightRules: .vfr,
            isDefault: true
        ),
        UserAircraftProfile(
            tailNumber: "N22SR",
            icaoType: "SR22",
            displayName: "Cirrus SR22",
            cruiseKtas: 175.0,
            fuelFlowGph: 14.5,
            defaultCruiseAltitudeFt: 9500,
            defaultFlightRules: .ifr,
            isDefault: false
        ),
    ]
}

/// Persistent `UserDefaults`-backed fleet store shared by the EFB UI and Siri App Intents.
public final class AircraftFleetStore: @unchecked Sendable {
    private let defaults: UserDefaults
    private let storageKey: String

    public init(
        defaults: UserDefaults = .standard,
        storageKey: String = "sokoly.efb.aircraftFleet.v1"
    ) {
        self.defaults = defaults
        self.storageKey = storageKey
    }

    public func load() -> [UserAircraftProfile] {
        guard let data = defaults.data(forKey: storageKey),
              let decoded = try? JSONDecoder().decode([UserAircraftProfile].self, from: data),
              !decoded.isEmpty else {
            let seed = UserAircraftProfile.starterFleet
            save(seed)
            return seed
        }
        return normalizeDefaultInvariant(decoded)
    }

    public func save(_ fleet: [UserAircraftProfile]) {
        let normalized = normalizeDefaultInvariant(fleet)
        guard let data = try? JSONEncoder().encode(normalized) else { return }
        defaults.set(data, forKey: storageKey)
    }

    public func defaultAircraft() -> UserAircraftProfile {
        let fleet = load()
        return fleet.first(where: { $0.isDefault }) ?? fleet[0]
    }

    public func upsert(_ profile: UserAircraftProfile) -> [UserAircraftProfile] {
        var sanitized = profile
        sanitized.tailNumber = UserAircraftProfile.normalizeTailNumber(profile.tailNumber)
        sanitized.icaoType = UserAircraftProfile.normalizeIcaoType(profile.icaoType)
        guard sanitized.isValidTailNumber else {
            return load()
        }

        var fleet = load()
        if sanitized.isDefault {
            for idx in fleet.indices {
                fleet[idx].isDefault = false
            }
        }
        if let existingIdx = fleet.firstIndex(where: { $0.id == sanitized.id }) {
            fleet[existingIdx] = sanitized
        } else {
            fleet.append(sanitized)
        }
        let normalized = normalizeDefaultInvariant(fleet)
        save(normalized)
        return normalized
    }

    public func delete(id: UUID) -> [UserAircraftProfile] {
        var fleet = load()
        guard fleet.count > 1 else {
            return fleet
        }
        fleet.removeAll { $0.id == id }
        let normalized = normalizeDefaultInvariant(fleet)
        save(normalized)
        return normalized
    }

    public func setDefault(id: UUID) -> [UserAircraftProfile] {
        var fleet = load()
        guard fleet.contains(where: { $0.id == id }) else {
            return fleet
        }
        for idx in fleet.indices {
            fleet[idx].isDefault = (fleet[idx].id == id)
        }
        save(fleet)
        return fleet
    }

    private func normalizeDefaultInvariant(_ fleet: [UserAircraftProfile]) -> [UserAircraftProfile] {
        guard !fleet.isEmpty else { return UserAircraftProfile.starterFleet }
        var out = fleet
        if !out.contains(where: { $0.isDefault }) {
            out[0].isDefault = true
        } else {
            var seenDefault = false
            for idx in out.indices {
                if out[idx].isDefault {
                    if seenDefault {
                        out[idx].isDefault = false
                    } else {
                        seenDefault = true
                    }
                }
            }
        }
        return out
    }
}
