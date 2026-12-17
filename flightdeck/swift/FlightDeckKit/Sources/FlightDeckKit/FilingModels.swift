import Foundation

// MARK: - Core Identity & Authentication Gate (H-01, H-03)

/// Pilot-in-Command contact information transmitted in `pilotData` and Item 19 PIC.
public struct PilotContact: Codable, Sendable, Equatable {
    public var fullName: String
    public var phone: String
    public var homeBase: String
    public var homeBasePhone: String?

    public init(
        fullName: String = "",
        phone: String = "",
        homeBase: String = "",
        homeBasePhone: String? = nil
    ) {
        self.fullName = fullName
        self.phone = phone
        self.homeBase = homeBase
        self.homeBasePhone = homeBasePhone
    }

    enum CodingKeys: String, CodingKey {
        case fullName = "full_name"
        case phone
        case homeBase = "home_base"
        case homeBasePhone = "home_base_phone"
    }
}

/// User-bound pilot profile persisted per account in Rust `JsonDirStore`.
public struct PilotProfile: Codable, Sendable, Equatable {
    public var userId: String
    public var contact: PilotContact
    public var providerAccounts: [String: String]
    public var preferredTzOffsetMinutes: Int32
    public var preferredTzLabel: String

    public init(
        userId: String,
        contact: PilotContact = PilotContact(),
        providerAccounts: [String: String] = [:],
        preferredTzOffsetMinutes: Int32 = 0,
        preferredTzLabel: String = "UTC"
    ) {
        self.userId = userId
        self.contact = contact
        self.providerAccounts = providerAccounts
        self.preferredTzOffsetMinutes = preferredTzOffsetMinutes
        self.preferredTzLabel = preferredTzLabel
    }

    enum CodingKeys: String, CodingKey {
        case userId = "user_id"
        case contact
        case providerAccounts = "provider_accounts"
        case preferredTzOffsetMinutes = "preferred_tz_offset_minutes"
        case preferredTzLabel = "preferred_tz_label"
    }
}

/// Authentication state enforced locally before briefings or flight-plan filings (audit H-03).
public enum AuthSessionGate: Codable, Sendable, Equatable {
    case signedOut
    case authenticated(userId: String, expiresAtUnix: Int64?)

    private enum CodingKeys: String, CodingKey {
        case state
        case userId = "user_id"
        case expiresAtUnix = "expires_at_unix"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let state = try c.decode(String.self, forKey: .state)
        switch state {
        case "authenticated":
            let uid = try c.decode(String.self, forKey: .userId)
            let exp = try c.decodeIfPresent(Int64.self, forKey: .expiresAtUnix)
            self = .authenticated(userId: uid, expiresAtUnix: exp)
        default:
            self = .signedOut
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .signedOut:
            try c.encode("signed_out", forKey: .state)
        case let .authenticated(userId, expiresAtUnix):
            try c.encode("authenticated", forKey: .state)
            try c.encode(userId, forKey: .userId)
            try c.encode(expiresAtUnix, forKey: .expiresAtUnix)
        }
    }
}

// MARK: - Validation Diagnostics

public enum ValidationSeverity: String, Codable, Sendable, Equatable {
    case info
    case warning
    case error
}

public enum ValidationField: String, Codable, Sendable, Equatable {
    case aircraftId = "aircraft_id"
    case flightRules = "flight_rules"
    case flightType = "flight_type"
    case aircraftCount = "aircraft_count"
    case aircraftType = "aircraft_type"
    case wakeTurbulence = "wake_turbulence"
    case equipment10a = "equipment_10a"
    case surveillance10b = "surveillance_10b"
    case departure
    case departureTime = "departure_time"
    case cruisingSpeed = "cruising_speed"
    case cruisingLevel = "cruising_level"
    case route
    case destination
    case totalEet = "total_eet"
    case alternate1 = "alternate_1"
    case alternate2 = "alternate_2"
    case field18
    case field18Dep = "field18_dep"
    case field18Dest = "field18_dest"
    case field18Altn = "field18_altn"
    case field18Typ = "field18_typ"
    case field18Reg = "field18_reg"
    case field18Rmk = "field18_rmk"
    case fuelEndurance = "fuel_endurance"
    case personsOnBoard = "persons_on_board"
    case aircraftColor = "aircraft_color"
    case supplementalRemarks = "supplemental_remarks"
    case survivalEquipment = "survival_equipment"
    case pilotData = "pilot_data"
    case pilotName = "pilot_name"
    case pilotPhone = "pilot_phone"
    case pilotHomeBase = "pilot_home_base"
    case arrivalLocation = "arrival_location"
    case authentication
}

public struct ValidationIssue: Codable, Sendable, Equatable, Identifiable {
    public var field: ValidationField
    public var severity: ValidationSeverity
    public var code: String
    public var message: String

    public var id: String { "\(field.rawValue):\(code)" }

    public init(field: ValidationField, severity: ValidationSeverity, code: String, message: String) {
        self.field = field
        self.severity = severity
        self.code = code
        self.message = message
    }
}

// MARK: - Vehicle Profile, Equipment, Performance & SAR (A-02, A-03, A-06, B-03, D-03, H-04)

public struct EquipmentToggle<Code: Codable & Sendable & Equatable & Hashable>: Codable, Sendable, Equatable, Hashable {
    public var code: Code
    public var serviceable: Bool

    public init(code: Code, serviceable: Bool = true) {
        self.code = code
        self.serviceable = serviceable
    }
}

public enum ComNavCode: String, Codable, Sendable, Equatable, Hashable, CaseIterable {
    case N, S, A, B, C, D, E1, E2, E3, F, G, H, I
    case J1, J2, J3, J4, J5, J6, J7, K, L, M1, M2, M3, O, P1, P2, P3, R, T, U, V, W, X, Y, Z
}

public struct ComNavEquipment: Codable, Sendable, Equatable {
    public var entries: [EquipmentToggle<ComNavCode>]

    public init(entries: [EquipmentToggle<ComNavCode>] = [
        EquipmentToggle(code: .S, serviceable: true),
        EquipmentToggle(code: .G, serviceable: true),
    ]) {
        self.entries = entries
    }
}

public enum TransponderCode: String, Codable, Sendable, Equatable, Hashable, CaseIterable {
    case A, C, E, H, I, L, P, S, X
}

public enum Adsb1090Code: String, Codable, Sendable, Equatable, Hashable, CaseIterable {
    case B1, B2
}

public enum AdsbUatCode: String, Codable, Sendable, Equatable, Hashable, CaseIterable {
    case U1, U2
}

public enum AdsbVdl4Code: String, Codable, Sendable, Equatable, Hashable, CaseIterable {
    case V1, V2
}

public struct SurveillanceEquipment: Codable, Sendable, Equatable {
    public var transponder: EquipmentToggle<TransponderCode>?
    public var adsb1090: EquipmentToggle<Adsb1090Code>?
    public var adsbUat: EquipmentToggle<AdsbUatCode>?
    public var adsbVdl4: EquipmentToggle<AdsbVdl4Code>?
    public var adscFansD1: Bool?
    public var adscAtnG1: Bool?

    public init(
        transponder: EquipmentToggle<TransponderCode>? = EquipmentToggle(code: .C, serviceable: true),
        adsb1090: EquipmentToggle<Adsb1090Code>? = nil,
        adsbUat: EquipmentToggle<AdsbUatCode>? = nil,
        adsbVdl4: EquipmentToggle<AdsbVdl4Code>? = nil,
        adscFansD1: Bool? = nil,
        adscAtnG1: Bool? = nil
    ) {
        self.transponder = transponder
        self.adsb1090 = adsb1090
        self.adsbUat = adsbUat
        self.adsbVdl4 = adsbVdl4
        self.adscFansD1 = adscFansD1
        self.adscAtnG1 = adscAtnG1
    }

    enum CodingKeys: String, CodingKey {
        case transponder
        case adsb1090 = "adsb_1090"
        case adsbUat = "adsb_uat"
        case adsbVdl4 = "adsb_vdl4"
        case adscFansD1 = "adsc_fans_d1"
        case adscAtnG1 = "adsc_atn_g1"
    }
}

public struct AvionicsEquipment: Codable, Sendable, Equatable {
    public var comNav: ComNavEquipment
    public var surveillance: SurveillanceEquipment

    public init(comNav: ComNavEquipment = ComNavEquipment(), surveillance: SurveillanceEquipment = SurveillanceEquipment()) {
        self.comNav = comNav
        self.surveillance = surveillance
    }

    enum CodingKeys: String, CodingKey {
        case comNav = "com_nav"
        case surveillance
    }
}

public enum WakeTurbulenceCategory: String, Codable, Sendable, Equatable, CaseIterable {
    case light = "L"
    case medium = "M"
    case heavy = "H"
}

public enum AircraftTypeDesignator: Codable, Sendable, Equatable {
    case icao(String)
    case zzzz(description: String)

    private struct ZzzzValue: Codable {
        var description: String
    }

    private enum CodingKeys: String, CodingKey {
        case kind
        case value
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "zzzz":
            let v = try c.decode(ZzzzValue.self, forKey: .value)
            self = .zzzz(description: v.description)
        default:
            let v = try c.decode(String.self, forKey: .value)
            self = .icao(v)
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .icao(code):
            try c.encode("icao", forKey: .kind)
            try c.encode(code, forKey: .value)
        case let .zzzz(description):
            try c.encode("zzzz", forKey: .kind)
            try c.encode(ZzzzValue(description: description), forKey: .value)
        }
    }

    public var displayCode: String {
        switch self {
        case let .icao(c): return c
        case .zzzz: return "ZZZZ"
        }
    }

    public var typDescription: String? {
        switch self {
        case .icao: return nil
        case let .zzzz(d): return d
        }
    }
}

public struct VehicleIdentity: Codable, Sendable, Equatable {
    public var registration: String
    public var defaultCallsign: String?
    public var aircraftType: AircraftTypeDesignator
    public var wakeTurbulence: WakeTurbulenceCategory
    public var icao24Hex: String?
    public var homeBase: String?

    public init(
        registration: String,
        defaultCallsign: String? = nil,
        aircraftType: AircraftTypeDesignator = .icao("C172"),
        wakeTurbulence: WakeTurbulenceCategory = .light,
        icao24Hex: String? = nil,
        homeBase: String? = nil
    ) {
        self.registration = registration
        self.defaultCallsign = defaultCallsign
        self.aircraftType = aircraftType
        self.wakeTurbulence = wakeTurbulence
        self.icao24Hex = icao24Hex
        self.homeBase = homeBase
    }

    enum CodingKeys: String, CodingKey {
        case registration
        case defaultCallsign = "default_callsign"
        case aircraftType = "aircraft_type"
        case wakeTurbulence = "wake_turbulence"
        case icao24Hex = "icao24_hex"
        case homeBase = "home_base"
    }
}

public struct Field18Defaults: Codable, Sendable, Equatable {
    public var pbn: [String]
    public var nav: String?
    public var com: String?
    public var dat: String?
    public var sur: String?
    public var sel: String?
    public var opr: String?
    public var orgn: String?
    public var per: String?

    public init(
        pbn: [String] = [],
        nav: String? = nil,
        com: String? = nil,
        dat: String? = nil,
        sur: String? = nil,
        sel: String? = nil,
        opr: String? = nil,
        orgn: String? = nil,
        per: String? = nil
    ) {
        self.pbn = pbn
        self.nav = nav
        self.com = com
        self.dat = dat
        self.sur = sur
        self.sel = sel
        self.opr = opr
        self.orgn = orgn
        self.per = per
    }
}

public struct EmergencyRadios: Codable, Sendable, Equatable {
    public var vhf: Bool
    public var uhf: Bool
    public var elba: Bool

    public init(vhf: Bool = false, uhf: Bool = false, elba: Bool = false) {
        self.vhf = vhf
        self.uhf = uhf
        self.elba = elba
    }
}

public struct SurvivalEquipment: Codable, Sendable, Equatable {
    public var polar: Bool
    public var desert: Bool
    public var maritime: Bool
    public var jungle: Bool

    public init(polar: Bool = false, desert: Bool = false, maritime: Bool = false, jungle: Bool = false) {
        self.polar = polar
        self.desert = desert
        self.maritime = maritime
        self.jungle = jungle
    }
}

public struct LifeJackets: Codable, Sendable, Equatable {
    public var light: Bool
    public var fluorescent: Bool
    public var uhf: Bool
    public var vhf: Bool

    public init(light: Bool = false, fluorescent: Bool = false, uhf: Bool = false, vhf: Bool = false) {
        self.light = light
        self.fluorescent = fluorescent
        self.uhf = uhf
        self.vhf = vhf
    }
}

public struct Dinghies: Codable, Sendable, Equatable {
    public var count: UInt8
    public var capacity: UInt16
    public var covered: Bool
    public var color: String

    public init(count: UInt8 = 1, capacity: UInt16 = 4, covered: Bool = true, color: String = "ORANGE") {
        self.count = count
        self.capacity = capacity
        self.covered = covered
        self.color = color
    }
}

public struct SurvivalAndAppearance: Codable, Sendable, Equatable {
    public var colorAndMarkings: String
    public var emergencyRadios: EmergencyRadios
    public var survivalEquipment: SurvivalEquipment
    public var jackets: LifeJackets
    public var dinghies: Dinghies?

    public init(
        colorAndMarkings: String = "",
        emergencyRadios: EmergencyRadios = EmergencyRadios(),
        survivalEquipment: SurvivalEquipment = SurvivalEquipment(),
        jackets: LifeJackets = LifeJackets(),
        dinghies: Dinghies? = nil
    ) {
        self.colorAndMarkings = colorAndMarkings
        self.emergencyRadios = emergencyRadios
        self.survivalEquipment = survivalEquipment
        self.jackets = jackets
        self.dinghies = dinghies
    }

    enum CodingKeys: String, CodingKey {
        case colorAndMarkings = "color_and_markings"
        case emergencyRadios = "emergency_radios"
        case survivalEquipment = "survival_equipment"
        case jackets
        case dinghies
    }
}

public enum FlightRules: String, Codable, Sendable, Equatable, CaseIterable {
    case vfr = "VFR"
    case ifr = "IFR"
}

public enum FlightType: String, Codable, Sendable, Equatable, CaseIterable {
    case S, N, G, M, D, X
}

public enum CruisingSpeed: Codable, Sendable, Equatable {
    case knots(UInt16)
    case mach(UInt16)

    private enum CodingKeys: String, CodingKey { case kind, value }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "mach": self = .mach(try c.decode(UInt16.self, forKey: .value))
        default: self = .knots(try c.decode(UInt16.self, forKey: .value))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .knots(v):
            try c.encode("knots", forKey: .kind)
            try c.encode(v, forKey: .value)
        case let .mach(v):
            try c.encode("mach", forKey: .kind)
            try c.encode(v, forKey: .value)
        }
    }

    public var icaoString: String {
        switch self {
        case let .knots(v): return String(format: "N%04d", v)
        case let .mach(v): return String(format: "M%03d", v)
        }
    }
}

public enum CruisingLevel: Codable, Sendable, Equatable {
    case altitudeHundredsFt(UInt16)
    case flightLevel(UInt16)
    case metricTens(UInt16)
    case standardMetricTens(UInt16)
    case vfr
    case vfrAltitudeHundredsFt(UInt16)

    private enum CodingKeys: String, CodingKey { case kind, value }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "flight_level": self = .flightLevel(try c.decode(UInt16.self, forKey: .value))
        case "metric_tens": self = .metricTens(try c.decode(UInt16.self, forKey: .value))
        case "standard_metric_tens": self = .standardMetricTens(try c.decode(UInt16.self, forKey: .value))
        case "vfr": self = .vfr
        case "vfr_altitude_hundreds_ft": self = .vfrAltitudeHundredsFt(try c.decode(UInt16.self, forKey: .value))
        default: self = .altitudeHundredsFt(try c.decode(UInt16.self, forKey: .value))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .altitudeHundredsFt(v):
            try c.encode("altitude_hundreds_ft", forKey: .kind)
            try c.encode(v, forKey: .value)
        case let .flightLevel(v):
            try c.encode("flight_level", forKey: .kind)
            try c.encode(v, forKey: .value)
        case let .metricTens(v):
            try c.encode("metric_tens", forKey: .kind)
            try c.encode(v, forKey: .value)
        case let .standardMetricTens(v):
            try c.encode("standard_metric_tens", forKey: .kind)
            try c.encode(v, forKey: .value)
        case .vfr:
            try c.encode("vfr", forKey: .kind)
        case let .vfrAltitudeHundredsFt(v):
            try c.encode("vfr_altitude_hundreds_ft", forKey: .kind)
            try c.encode(v, forKey: .value)
        }
    }

    public var icaoString: String {
        switch self {
        case let .altitudeHundredsFt(v): return String(format: "A%03d", v)
        case let .flightLevel(v): return String(format: "F%03d", v)
        case let .metricTens(v): return String(format: "M%04d", v)
        case let .standardMetricTens(v): return String(format: "S%04d", v)
        case .vfr: return "VFR"
        case let .vfrAltitudeHundredsFt(v): return String(format: "VFR/%03d", v)
        }
    }
}

public struct VehiclePerformance: Codable, Sendable, Equatable {
    public var cruiseSpeed: CruisingSpeed
    public var defaultLevel: CruisingLevel
    public var defaultFlightRules: FlightRules
    public var fuelFlowLph: Double
    public var usableFuelL: Double?

    public init(
        cruiseSpeed: CruisingSpeed = .knots(115),
        defaultLevel: CruisingLevel = .altitudeHundredsFt(55),
        defaultFlightRules: FlightRules = .vfr,
        fuelFlowLph: Double = 34.0,
        usableFuelL: Double? = 200.0
    ) {
        self.cruiseSpeed = cruiseSpeed
        self.defaultLevel = defaultLevel
        self.defaultFlightRules = defaultFlightRules
        self.fuelFlowLph = fuelFlowLph
        self.usableFuelL = usableFuelL
    }

    enum CodingKeys: String, CodingKey {
        case cruiseSpeed = "cruise_speed"
        case defaultLevel = "default_level"
        case defaultFlightRules = "default_flight_rules"
        case fuelFlowLph = "fuel_flow_lph"
        case usableFuelL = "usable_fuel_l"
    }
}

public struct UserVehicle: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var ownerUserId: String
    public var displayName: String
    public var isDefault: Bool
    public var identity: VehicleIdentity
    public var avionics: AvionicsEquipment
    public var field18Defaults: Field18Defaults
    public var sar: SurvivalAndAppearance
    public var performance: VehiclePerformance

    public init(
        id: String,
        ownerUserId: String,
        displayName: String,
        isDefault: Bool = false,
        identity: VehicleIdentity,
        avionics: AvionicsEquipment = AvionicsEquipment(),
        field18Defaults: Field18Defaults = Field18Defaults(),
        sar: SurvivalAndAppearance = SurvivalAndAppearance(),
        performance: VehiclePerformance = VehiclePerformance()
    ) {
        self.id = id
        self.ownerUserId = ownerUserId
        self.displayName = displayName
        self.isDefault = isDefault
        self.identity = identity
        self.avionics = avionics
        self.field18Defaults = field18Defaults
        self.sar = sar
        self.performance = performance
    }

    enum CodingKeys: String, CodingKey {
        case id
        case ownerUserId = "owner_user_id"
        case displayName = "display_name"
        case isDefault = "is_default"
        case identity
        case avionics
        case field18Defaults = "field18_defaults"
        case sar
        case performance
    }
}

// MARK: - ICAO Flight Plan & Lifecycle (Items 7-19, Groups A-I)

public enum Item7AircraftId: Codable, Sendable, Equatable {
    case registration(String)
    case callsign(callsign: String, registration: String?)

    private struct CallsignValue: Codable {
        var callsign: String
        var registration: String?
    }

    private enum CodingKeys: String, CodingKey { case kind, value }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "callsign":
            let v = try c.decode(CallsignValue.self, forKey: .value)
            self = .callsign(callsign: v.callsign, registration: v.registration)
        default:
            self = .registration(try c.decode(String.self, forKey: .value))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .registration(reg):
            try c.encode("registration", forKey: .kind)
            try c.encode(reg, forKey: .value)
        case let .callsign(cs, reg):
            try c.encode("callsign", forKey: .kind)
            try c.encode(CallsignValue(callsign: cs, registration: reg), forKey: .value)
        }
    }

    public var item7Code: String {
        switch self {
        case let .registration(r): return r
        case let .callsign(cs, _): return cs
        }
    }

    public var isCallsign: Bool {
        if case .callsign = self { return true }
        return false
    }
}

public enum AerodromeLocation: Codable, Sendable, Equatable {
    case airportIdentifier(String)
    case significantPoint(String)
    case afil
    case zzzz
    case latLon(String)
    case frd(String)

    private enum CodingKeys: String, CodingKey { case kind, value }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "significant_point": self = .significantPoint(try c.decode(String.self, forKey: .value))
        case "afil": self = .afil
        case "zzzz": self = .zzzz
        case "lat_lon": self = .latLon(try c.decode(String.self, forKey: .value))
        case "frd": self = .frd(try c.decode(String.self, forKey: .value))
        default: self = .airportIdentifier(try c.decode(String.self, forKey: .value))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .airportIdentifier(v):
            try c.encode("airport_identifier", forKey: .kind); try c.encode(v, forKey: .value)
        case let .significantPoint(v):
            try c.encode("significant_point", forKey: .kind); try c.encode(v, forKey: .value)
        case .afil:
            try c.encode("afil", forKey: .kind)
        case .zzzz:
            try c.encode("zzzz", forKey: .kind)
        case let .latLon(v):
            try c.encode("lat_lon", forKey: .kind); try c.encode(v, forKey: .value)
        case let .frd(v):
            try c.encode("frd", forKey: .kind); try c.encode(v, forKey: .value)
        }
    }

    public var icaoString: String {
        switch self {
        case let .airportIdentifier(s), let .significantPoint(s), let .latLon(s), let .frd(s): return s
        case .afil: return "AFIL"
        case .zzzz: return "ZZZZ"
        }
    }
}

public struct DurationHm: Codable, Sendable, Equatable {
    public var totalMinutes: UInt16

    public init(totalMinutes: UInt16) {
        self.totalMinutes = totalMinutes
    }

    public var hhmmString: String {
        let hours = min(totalMinutes / 60, 99)
        let mins = totalMinutes % 60
        return String(format: "%02d%02d", hours, mins)
    }

    enum CodingKeys: String, CodingKey {
        case totalMinutes = "total_minutes"
    }
}

public struct DepartureSchedule: Codable, Sendable, Equatable {
    public var departureUtcUnix: Int64?
    public var tzOffsetMinutes: Int32
    public var tzLabel: String

    public init(departureUtcUnix: Int64? = nil, tzOffsetMinutes: Int32 = 0, tzLabel: String = "UTC") {
        self.departureUtcUnix = departureUtcUnix
        self.tzOffsetMinutes = tzOffsetMinutes
        self.tzLabel = tzLabel
    }

    enum CodingKeys: String, CodingKey {
        case departureUtcUnix = "departure_utc_unix"
        case tzOffsetMinutes = "tz_offset_minutes"
        case tzLabel = "tz_label"
    }
}

public struct Field18: Codable, Sendable, Equatable {
    public var sts: [String]
    public var pbn: [String]
    public var nav: String?
    public var com: String?
    public var dat: String?
    public var sur: String?
    public var dep: String?
    public var dest: String?
    public var dof: String?
    public var reg: String?
    public var eet: [String]
    public var sel: String?
    public var typ: String?
    public var code: String?
    public var dle: [String]
    public var opr: String?
    public var orgn: String?
    public var per: String?
    public var altn: String?
    public var ralt: String?
    public var talt: String?
    public var rif: String?
    public var rmk: String?

    public init(
        sts: [String] = [], pbn: [String] = [], nav: String? = nil, com: String? = nil,
        dat: String? = nil, sur: String? = nil, dep: String? = nil, dest: String? = nil,
        dof: String? = nil, reg: String? = nil, eet: [String] = [], sel: String? = nil,
        typ: String? = nil, code: String? = nil, dle: [String] = [], opr: String? = nil,
        orgn: String? = nil, per: String? = nil, altn: String? = nil, ralt: String? = nil,
        talt: String? = nil, rif: String? = nil, rmk: String? = nil
    ) {
        self.sts = sts; self.pbn = pbn; self.nav = nav; self.com = com; self.dat = dat
        self.sur = sur; self.dep = dep; self.dest = dest; self.dof = dof; self.reg = reg
        self.eet = eet; self.sel = sel; self.typ = typ; self.code = code; self.dle = dle
        self.opr = opr; self.orgn = orgn; self.per = per; self.altn = altn; self.ralt = ralt
        self.talt = talt; self.rif = rif; self.rmk = rmk
    }
}

public struct SupplementaryInfo: Codable, Sendable, Equatable {
    public var fuelEndurance: DurationHm?
    public var personsOnBoard: String
    public var colorAndMarkings: String
    public var supplementalRemarks: String?
    public var pilotInCommand: String?
    public var sar: SurvivalAndAppearance

    public init(
        fuelEndurance: DurationHm? = nil,
        personsOnBoard: String = "",
        colorAndMarkings: String = "",
        supplementalRemarks: String? = nil,
        pilotInCommand: String? = nil,
        sar: SurvivalAndAppearance = SurvivalAndAppearance()
    ) {
        self.fuelEndurance = fuelEndurance
        self.personsOnBoard = personsOnBoard
        self.colorAndMarkings = colorAndMarkings
        self.supplementalRemarks = supplementalRemarks
        self.pilotInCommand = pilotInCommand
        self.sar = sar
    }

    enum CodingKeys: String, CodingKey {
        case fuelEndurance = "fuel_endurance"
        case personsOnBoard = "persons_on_board"
        case colorAndMarkings = "color_and_markings"
        case supplementalRemarks = "supplemental_remarks"
        case pilotInCommand = "pilot_in_command"
        case sar
    }
}

public struct IcaoFlightPlan: Codable, Sendable, Equatable {
    public var aircraftId: Item7AircraftId
    public var flightRules: FlightRules
    public var flightType: FlightType?
    public var aircraftCount: UInt8
    public var aircraftType: AircraftTypeDesignator
    public var wakeTurbulence: WakeTurbulenceCategory
    public var equipment10a: ComNavEquipment
    public var surveillance10b: SurveillanceEquipment
    public var departure: AerodromeLocation?
    public var departureSchedule: DepartureSchedule
    public var cruisingSpeed: CruisingSpeed
    public var cruisingLevel: CruisingLevel
    public var routeRaw: String
    public var destination: AerodromeLocation?
    public var totalEet: DurationHm?
    public var etaUtcUnix: Int64?
    public var alternate1: AerodromeLocation?
    public var alternate2: AerodromeLocation?
    public var field18: Field18
    public var supplementary: SupplementaryInfo
    public var pilotData: PilotContact

    enum CodingKeys: String, CodingKey {
        case aircraftId = "aircraft_id"
        case flightRules = "flight_rules"
        case flightType = "flight_type"
        case aircraftCount = "aircraft_count"
        case aircraftType = "aircraft_type"
        case wakeTurbulence = "wake_turbulence"
        case equipment10a = "equipment_10a"
        case surveillance10b = "surveillance_10b"
        case departure
        case departureSchedule = "departure_schedule"
        case cruisingSpeed = "cruising_speed"
        case cruisingLevel = "cruising_level"
        case routeRaw = "route_raw"
        case destination
        case totalEet = "total_eet"
        case etaUtcUnix = "eta_utc_unix"
        case alternate1 = "alternate_1"
        case alternate2 = "alternate_2"
        case field18
        case supplementary
        case pilotData = "pilot_data"
    }
}

public enum FilingStatus: String, Codable, Sendable, Equatable {
    case proposed = "PROPOSED"
    case active = "ACTIVE"
    case overdue = "OVERDUE"
    case closed = "CLOSED"
    case cancelled = "CANCELLED"
}

public enum ArtccCutoffGroup: String, Codable, Sendable, Equatable {
    case standard
    case anchorage
    case boston
    case indianapolisOrNewYork = "indianapolis_or_new_york"
    case guamOrHonolulu = "guam_or_honolulu"
}

public enum FlightPlanAlertKind: String, Codable, Sendable, Equatable, CaseIterable {
    case tfr = "Tfr"
    case airportRunwayRestriction = "AirportRunwayRestriction"
    case convectiveSigmet = "ConvectiveSigmet"
    case sigmet = "Sigmet"
    case weatherWatch = "WeatherWatch"
    case centerWeatherAdvisory = "CenterWeatherAdvisory"
    case airmet = "Airmet"
    case aviationWeatherWatch = "AviationWeatherWatch"
    case urgentPirep = "UrgentPirep"
    case urgentAirep = "UrgentAirep"
    case urgentPirepAirep = "UrgentPirepAirep"
    case uas = "Uas"
}

public struct FlightPlanAlert: Codable, Sendable, Equatable, Identifiable {
    public var alertId: String
    public var providerPlanId: String
    public var kind: FlightPlanAlertKind
    public var receivedAtUnix: Int64
    public var summary: String
    public var rawText: String?

    public var id: String { alertId }

    enum CodingKeys: String, CodingKey {
        case alertId = "alert_id"
        case providerPlanId = "provider_plan_id"
        case kind
        case receivedAtUnix = "received_at_unix"
        case summary
        case rawText = "raw_text"
    }
}

public struct FiledPlanMeta: Codable, Sendable, Equatable {
    public var providerPlanId: String
    public var status: FilingStatus
    public var filedRules: FlightRules
    public var artccGroup: ArtccCutoffGroup
    public var atcControlled: Bool
    public var beaconCode: String?
    public var actualDepartureUtc: Int64?
    public var closeArrivalLocation: String?
    public var sarActive: Bool
    public var filedAtUnix: Int64
    public var sentToAtcAtUnix: Int64?
    public var serverVersion: UInt64
    /// Flight Service `versionStamp` (17 digits, kept as text); Leidos requires it to amend or activate.
    public var versionStamp: String?
    public var lastSyncedSnapshot: IcaoFlightPlan
    public var activeAlerts: [FlightPlanAlert]

    enum CodingKeys: String, CodingKey {
        case providerPlanId = "provider_plan_id"
        case status
        case filedRules = "filed_rules"
        case artccGroup = "artcc_group"
        case atcControlled = "atc_controlled"
        case beaconCode = "beacon_code"
        case actualDepartureUtc = "actual_departure_utc"
        case closeArrivalLocation = "close_arrival_location"
        case sarActive = "sar_active"
        case filedAtUnix = "filed_at_unix"
        case sentToAtcAtUnix = "sent_to_atc_at_unix"
        case serverVersion = "server_version"
        case versionStamp = "version_stamp"
        case lastSyncedSnapshot = "last_synced_snapshot"
        case activeAlerts = "active_alerts"
    }
}

public enum FilingState: Codable, Sendable, Equatable {
    case draft
    case filed(FiledPlanMeta)

    private enum CodingKeys: String, CodingKey { case kind, meta }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "filed":
            self = .filed(try c.decode(FiledPlanMeta.self, forKey: .meta))
        default:
            self = .draft
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .draft:
            try c.encode("draft", forKey: .kind)
        case let .filed(meta):
            try c.encode("filed", forKey: .kind)
            try c.encode(meta, forKey: .meta)
        }
    }
}

public struct FlightPlanRecord: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var ownerUserId: String
    public var aircraftId: String
    public var linkedNavRouteId: String?
    public var plan: IcaoFlightPlan
    public var filing: FilingState
    public var createdAtUnix: Int64
    public var updatedAtUnix: Int64

    enum CodingKeys: String, CodingKey {
        case id
        case ownerUserId = "owner_user_id"
        case aircraftId = "aircraft_id"
        case linkedNavRouteId = "linked_nav_route_id"
        case plan
        case filing
        case createdAtUnix = "created_at_unix"
        case updatedAtUnix = "updated_at_unix"
    }
}

// MARK: - Lifecycle Actions (snake_case Serde tag = "action")

public enum FilingAction: Encodable, Sendable {
    case file(providerPlanId: String, beaconCode: String?)
    case amend(proposedPlan: IcaoFlightPlan)
    case activate(departureUtcUnix: Int64)
    case cancel
    case close(arrivalLocation: String?)
    case markAtcControlled(activatedByAtc: Bool)
    case applyClockTick

    private enum CodingKeys: String, CodingKey {
        case action
        case providerPlanId = "provider_plan_id"
        case beaconCode = "beacon_code"
        case proposedPlan = "proposed_plan"
        case departureUtcUnix = "departure_utc_unix"
        case arrivalLocation = "arrival_location"
        case activatedByAtc = "activated_by_atc"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .file(providerPlanId, beaconCode):
            try c.encode("file", forKey: .action)
            try c.encode(providerPlanId, forKey: .providerPlanId)
            try c.encode(beaconCode, forKey: .beaconCode)
        case let .amend(proposedPlan):
            try c.encode("amend", forKey: .action)
            try c.encode(proposedPlan, forKey: .proposedPlan)
        case let .activate(departureUtcUnix):
            try c.encode("activate", forKey: .action)
            try c.encode(departureUtcUnix, forKey: .departureUtcUnix)
        case .cancel:
            try c.encode("cancel", forKey: .action)
        case let .close(arrivalLocation):
            try c.encode("close", forKey: .action)
            try c.encode(arrivalLocation, forKey: .arrivalLocation)
        case let .markAtcControlled(activatedByAtc):
            try c.encode("mark_atc_controlled", forKey: .action)
            try c.encode(activatedByAtc, forKey: .activatedByAtc)
        case .applyClockTick:
            try c.encode("apply_clock_tick", forKey: .action)
        }
    }
}

// MARK: - Headless ViewModels (camelCase top-level structs, snake_case action fields)

public struct PilotProfileEditorState: Codable, Sendable, Equatable {
    public var profile: PilotProfile
    public var issues: [ValidationIssue]
    public var canSave: Bool
    public var pilotDataPreview: String
    public var picPreview: String?
}

public enum PilotProfileEditorAction: Encodable, Sendable {
    case load(profile: PilotProfile)
    case setFullName(String)
    case setPhone(String)
    case setHomeBase(String)
    case setHomeBasePhone(String)
    case setTimezone(offsetMinutes: Int32, label: String)
    case setProviderAccount(providerKey: String, username: String)

    private enum CodingKeys: String, CodingKey {
        case action, profile, value, label, username
        case offsetMinutes = "offset_minutes"
        case providerKey = "provider_key"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .load(profile):
            try c.encode("load", forKey: .action); try c.encode(profile, forKey: .profile)
        case let .setFullName(v):
            try c.encode("setFullName", forKey: .action); try c.encode(v, forKey: .value)
        case let .setPhone(v):
            try c.encode("setPhone", forKey: .action); try c.encode(v, forKey: .value)
        case let .setHomeBase(v):
            try c.encode("setHomeBase", forKey: .action); try c.encode(v, forKey: .value)
        case let .setHomeBasePhone(v):
            try c.encode("setHomeBasePhone", forKey: .action); try c.encode(v, forKey: .value)
        case let .setTimezone(offsetMinutes, label):
            try c.encode("setTimezone", forKey: .action)
            try c.encode(offsetMinutes, forKey: .offsetMinutes)
            try c.encode(label, forKey: .label)
        case let .setProviderAccount(providerKey, username):
            try c.encode("setProviderAccount", forKey: .action)
            try c.encode(providerKey, forKey: .providerKey)
            try c.encode(username, forKey: .username)
        }
    }
}

public struct IcaoCodeDoc: Codable, Sendable, Equatable, Identifiable {
    public var code: String
    public var title: String
    public var detail: String
    public var reference: String
    public var common: Bool

    public var id: String { code }

    public init(code: String, title: String, detail: String, reference: String, common: Bool) {
        self.code = code
        self.title = title
        self.detail = detail
        self.reference = reference
        self.common = common
    }
}

public struct IcaoCodeCatalog: Codable, Sendable, Equatable {
    public var wakeTurbulence: [IcaoCodeDoc]
    public var comNav: [IcaoCodeDoc]
    public var transponder: [IcaoCodeDoc]
    public var adsb1090: [IcaoCodeDoc]
    public var adsbUat: [IcaoCodeDoc]
    public var adsbVdl4: [IcaoCodeDoc]
    public var adsc: [IcaoCodeDoc]
    public var surveillanceNil: IcaoCodeDoc
    public var fieldGuides: [IcaoCodeDoc]

    public init(
        wakeTurbulence: [IcaoCodeDoc],
        comNav: [IcaoCodeDoc],
        transponder: [IcaoCodeDoc],
        adsb1090: [IcaoCodeDoc],
        adsbUat: [IcaoCodeDoc],
        adsbVdl4: [IcaoCodeDoc],
        adsc: [IcaoCodeDoc],
        surveillanceNil: IcaoCodeDoc,
        fieldGuides: [IcaoCodeDoc]
    ) {
        self.wakeTurbulence = wakeTurbulence
        self.comNav = comNav
        self.transponder = transponder
        self.adsb1090 = adsb1090
        self.adsbUat = adsbUat
        self.adsbVdl4 = adsbVdl4
        self.adsc = adsc
        self.surveillanceNil = surveillanceNil
        self.fieldGuides = fieldGuides
    }

    public static let empty = IcaoCodeCatalog(
        wakeTurbulence: [],
        comNav: [],
        transponder: [],
        adsb1090: [],
        adsbUat: [],
        adsbVdl4: [],
        adsc: [],
        surveillanceNil: IcaoCodeDoc(
            code: "N",
            title: "NIL",
            detail: "",
            reference: "",
            common: true
        ),
        fieldGuides: []
    )

    public func wakeDoc(for category: WakeTurbulenceCategory) -> IcaoCodeDoc? {
        wakeTurbulence.first { $0.code == category.rawValue }
    }

    public func comNavDoc(for code: ComNavCode) -> IcaoCodeDoc? {
        comNav.first { $0.code == code.rawValue }
    }

    public func transponderDoc(for code: TransponderCode) -> IcaoCodeDoc? {
        transponder.first { $0.code == code.rawValue }
    }

    public func adsb1090Doc(for code: Adsb1090Code) -> IcaoCodeDoc? {
        adsb1090.first { $0.code == code.rawValue }
    }

    public func adsbUatDoc(for code: AdsbUatCode) -> IcaoCodeDoc? {
        adsbUat.first { $0.code == code.rawValue }
    }
}

public struct VehicleEditorState: Codable, Sendable, Equatable {
    public var vehicle: UserVehicle
    public var requiresTypDescription: Bool
    public var encoded10aPreview: String
    public var encoded10bPreview: String
    public var issues: [ValidationIssue]
    public var canSave: Bool
}

public enum VehicleEditorAction: Encodable, Sendable {
    case load(vehicle: UserVehicle)
    case setDisplayName(String)
    case setRegistration(String)
    case setDefaultCallsign(String)
    case setAircraftType(code: String, typDescription: String?, autoWake: Bool)
    case setWakeTurbulence(WakeTurbulenceCategory)
    case setIcao24Hex(String)
    case setHomeBase(String)
    case setComNavCode(code: ComNavCode, installed: Bool, serviceable: Bool)
    case setTransponder(EquipmentToggle<TransponderCode>?)
    case setAdsb1090(EquipmentToggle<Adsb1090Code>?)
    case setAdsbUat(EquipmentToggle<AdsbUatCode>?)
    case setAdsbVdl4(EquipmentToggle<AdsbVdl4Code>?)
    case setAdscFans(Bool?)
    case setAdscAtn(Bool?)
    case setColorAndMarkings(String)
    case setEmergencyRadios(vhf: Bool, uhf: Bool, elba: Bool)
    case setSurvivalEquipment(polar: Bool, desert: Bool, maritime: Bool, jungle: Bool)
    case setJackets(light: Bool, fluorescent: Bool, uhf: Bool, vhf: Bool)
    case setDinghies(Dinghies?)
    case setPerformance(
        speedIcao: String,
        levelIcao: String,
        defaultRules: FlightRules,
        fuelFlowLph: Double,
        usableFuelL: Double?
    )

    private enum CodingKeys: String, CodingKey {
        case action, vehicle, value, code, wake, installed, serviceable, transponder, adsb, state
        case vhf, uhf, elba, polar, desert, maritime, jungle, light, fluorescent, dinghies
        case typDescription = "typ_description"
        case autoWake = "auto_wake"
        case speedIcao = "speed_icao"
        case levelIcao = "level_icao"
        case defaultRules = "default_rules"
        case fuelFlowLph = "fuel_flow_lph"
        case usableFuelL = "usable_fuel_l"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .load(vehicle):
            try c.encode("load", forKey: .action); try c.encode(vehicle, forKey: .vehicle)
        case let .setDisplayName(v):
            try c.encode("setDisplayName", forKey: .action); try c.encode(v, forKey: .value)
        case let .setRegistration(v):
            try c.encode("setRegistration", forKey: .action); try c.encode(v, forKey: .value)
        case let .setDefaultCallsign(v):
            try c.encode("setDefaultCallsign", forKey: .action); try c.encode(v, forKey: .value)
        case let .setAircraftType(code, typDescription, autoWake):
            try c.encode("setAircraftType", forKey: .action)
            try c.encode(code, forKey: .code)
            try c.encode(typDescription, forKey: .typDescription)
            try c.encode(autoWake, forKey: .autoWake)
        case let .setWakeTurbulence(wake):
            try c.encode("setWakeTurbulence", forKey: .action); try c.encode(wake, forKey: .wake)
        case let .setIcao24Hex(v):
            try c.encode("setIcao24Hex", forKey: .action); try c.encode(v, forKey: .value)
        case let .setHomeBase(v):
            try c.encode("setHomeBase", forKey: .action); try c.encode(v, forKey: .value)
        case let .setComNavCode(code, installed, serviceable):
            try c.encode("setComNavCode", forKey: .action)
            try c.encode(code, forKey: .code)
            try c.encode(installed, forKey: .installed)
            try c.encode(serviceable, forKey: .serviceable)
        case let .setTransponder(xpdr):
            try c.encode("setTransponder", forKey: .action); try c.encode(xpdr, forKey: .transponder)
        case let .setAdsb1090(adsb):
            try c.encode("setAdsb1090", forKey: .action); try c.encode(adsb, forKey: .adsb)
        case let .setAdsbUat(adsb):
            try c.encode("setAdsbUat", forKey: .action); try c.encode(adsb, forKey: .adsb)
        case let .setAdsbVdl4(adsb):
            try c.encode("setAdsbVdl4", forKey: .action); try c.encode(adsb, forKey: .adsb)
        case let .setAdscFans(state):
            try c.encode("setAdscFans", forKey: .action); try c.encode(state, forKey: .state)
        case let .setAdscAtn(state):
            try c.encode("setAdscAtn", forKey: .action); try c.encode(state, forKey: .state)
        case let .setColorAndMarkings(v):
            try c.encode("setColorAndMarkings", forKey: .action); try c.encode(v, forKey: .value)
        case let .setEmergencyRadios(vhf, uhf, elba):
            try c.encode("setEmergencyRadios", forKey: .action)
            try c.encode(vhf, forKey: .vhf); try c.encode(uhf, forKey: .uhf); try c.encode(elba, forKey: .elba)
        case let .setSurvivalEquipment(polar, desert, maritime, jungle):
            try c.encode("setSurvivalEquipment", forKey: .action)
            try c.encode(polar, forKey: .polar); try c.encode(desert, forKey: .desert)
            try c.encode(maritime, forKey: .maritime); try c.encode(jungle, forKey: .jungle)
        case let .setJackets(light, fluorescent, uhf, vhf):
            try c.encode("setJackets", forKey: .action)
            try c.encode(light, forKey: .light); try c.encode(fluorescent, forKey: .fluorescent)
            try c.encode(uhf, forKey: .uhf); try c.encode(vhf, forKey: .vhf)
        case let .setDinghies(dinghies):
            try c.encode("setDinghies", forKey: .action); try c.encode(dinghies, forKey: .dinghies)
        case let .setPerformance(speedIcao, levelIcao, defaultRules, fuelFlowLph, usableFuelL):
            try c.encode("setPerformance", forKey: .action)
            try c.encode(speedIcao, forKey: .speedIcao)
            try c.encode(levelIcao, forKey: .levelIcao)
            try c.encode(defaultRules, forKey: .defaultRules)
            try c.encode(fuelFlowLph, forKey: .fuelFlowLph)
            try c.encode(usableFuelL, forKey: .usableFuelL)
        }
    }
}

public struct ActionCapability: Codable, Sendable, Equatable, Identifiable {
    public var action: String
    public var label: String
    public var enabled: Bool
    public var disabledReason: String?

    public var id: String { action }
}

public struct FlightPlanFormState: Codable, Sendable, Equatable {
    public var record: FlightPlanRecord
    public var authGate: AuthSessionGate
    public var authBlockedReason: String?
    public var canEditFlightRules: Bool
    public var allowVfrNnnLevel: Bool
    public var requiresDepField18: Bool
    public var requiresDestField18: Bool
    public var requiresAltnField18: Bool
    public var requiresTypField18: Bool
    public var requiresRegField18: Bool
    public var encoded10a: String
    public var encoded10b: String
    public var encodedField18: String
    public var zuluDeparturePreview: String?
    public var localDeparturePreview: String?
    public var field18RmkHint: String
    public var supplementalRmkHint: String
    public var capabilities: [ActionCapability]
    public var issues: [ValidationIssue]
}

public enum FlightPlanFormAction: Encodable, Sendable {
    case setAuthGate(AuthSessionGate)
    case setAircraftId(Item7AircraftId)
    case setFlightRules(FlightRules)
    case setFlightType(FlightType?)
    case setAircraftCount(UInt8)
    case setAircraftType(code: String, typDescription: String?)
    case setWakeTurbulence(WakeTurbulenceCategory)
    case setDeparture(String)
    case setDestination(String)
    case setAlternate1(String)
    case setAlternate2(String)
    case setLocalDeparture(dateMmddyyyy: String, hhmm: String, tzOffsetMinutes: Int32, tzLabel: String)
    case applyMinutesFromNow(minutes: UInt16, tzOffsetMinutes: Int32, tzLabel: String)
    case setCruisingSpeed(String)
    case setCruisingLevel(String)
    case setRoute(String)
    case setTotalEet(String)
    case setField18Subfield(tag: String, value: String)
    case appendField18Rmk(String)
    case setFuelEndurance(String)
    case setPersonsOnBoard(String)
    case setAircraftColor(String)
    case setSupplementalRemarks(String)
    case setDinghies(Dinghies?)
    case setPilotContact(fullName: String, phone: String, homeBase: String, homeBasePhone: String?)

    private enum CodingKeys: String, CodingKey {
        case action, rules, count, code, wake, value, hhmm, minutes, tag, dinghies, phone
        case authGate = "auth_gate"
        case aircraftId = "aircraft_id"
        case flightType = "flight_type"
        case typDescription = "typ_description"
        case dateMmddyyyy = "date_mmddyyyy"
        case tzOffsetMinutes = "tz_offset_minutes"
        case tzLabel = "tz_label"
        case fullName = "full_name"
        case homeBase = "home_base"
        case homeBasePhone = "home_base_phone"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .setAuthGate(gate):
            try c.encode("setAuthGate", forKey: .action); try c.encode(gate, forKey: .authGate)
        case let .setAircraftId(id):
            try c.encode("setAircraftId", forKey: .action); try c.encode(id, forKey: .aircraftId)
        case let .setFlightRules(rules):
            try c.encode("setFlightRules", forKey: .action); try c.encode(rules, forKey: .rules)
        case let .setFlightType(ft):
            try c.encode("setFlightType", forKey: .action); try c.encode(ft, forKey: .flightType)
        case let .setAircraftCount(count):
            try c.encode("setAircraftCount", forKey: .action); try c.encode(count, forKey: .count)
        case let .setAircraftType(code, typ):
            try c.encode("setAircraftType", forKey: .action)
            try c.encode(code, forKey: .code); try c.encode(typ, forKey: .typDescription)
        case let .setWakeTurbulence(wake):
            try c.encode("setWakeTurbulence", forKey: .action); try c.encode(wake, forKey: .wake)
        case let .setDeparture(v):
            try c.encode("setDeparture", forKey: .action); try c.encode(v, forKey: .value)
        case let .setDestination(v):
            try c.encode("setDestination", forKey: .action); try c.encode(v, forKey: .value)
        case let .setAlternate1(v):
            try c.encode("setAlternate1", forKey: .action); try c.encode(v, forKey: .value)
        case let .setAlternate2(v):
            try c.encode("setAlternate2", forKey: .action); try c.encode(v, forKey: .value)
        case let .setLocalDeparture(date, hhmm, tzOff, tzLabel):
            try c.encode("setLocalDeparture", forKey: .action)
            try c.encode(date, forKey: .dateMmddyyyy); try c.encode(hhmm, forKey: .hhmm)
            try c.encode(tzOff, forKey: .tzOffsetMinutes); try c.encode(tzLabel, forKey: .tzLabel)
        case let .applyMinutesFromNow(mins, tzOff, tzLabel):
            try c.encode("applyMinutesFromNow", forKey: .action)
            try c.encode(mins, forKey: .minutes)
            try c.encode(tzOff, forKey: .tzOffsetMinutes); try c.encode(tzLabel, forKey: .tzLabel)
        case let .setCruisingSpeed(v):
            try c.encode("setCruisingSpeed", forKey: .action); try c.encode(v, forKey: .value)
        case let .setCruisingLevel(v):
            try c.encode("setCruisingLevel", forKey: .action); try c.encode(v, forKey: .value)
        case let .setRoute(v):
            try c.encode("setRoute", forKey: .action); try c.encode(v, forKey: .value)
        case let .setTotalEet(hhmm):
            try c.encode("setTotalEet", forKey: .action); try c.encode(hhmm, forKey: .hhmm)
        case let .setField18Subfield(tag, v):
            try c.encode("setField18Subfield", forKey: .action)
            try c.encode(tag, forKey: .tag); try c.encode(v, forKey: .value)
        case let .appendField18Rmk(v):
            try c.encode("appendField18Rmk", forKey: .action); try c.encode(v, forKey: .value)
        case let .setFuelEndurance(hhmm):
            try c.encode("setFuelEndurance", forKey: .action); try c.encode(hhmm, forKey: .hhmm)
        case let .setPersonsOnBoard(v):
            try c.encode("setPersonsOnBoard", forKey: .action); try c.encode(v, forKey: .value)
        case let .setAircraftColor(v):
            try c.encode("setAircraftColor", forKey: .action); try c.encode(v, forKey: .value)
        case let .setSupplementalRemarks(v):
            try c.encode("setSupplementalRemarks", forKey: .action); try c.encode(v, forKey: .value)
        case let .setDinghies(d):
            try c.encode("setDinghies", forKey: .action); try c.encode(d, forKey: .dinghies)
        case let .setPilotContact(fullName, phone, homeBase, homeBasePhone):
            try c.encode("setPilotContact", forKey: .action)
            try c.encode(fullName, forKey: .fullName)
            try c.encode(phone, forKey: .phone)
            try c.encode(homeBase, forKey: .homeBase)
            try c.encode(homeBasePhone, forKey: .homeBasePhone)
        }
    }
}

public enum PlanListStatusBadge: String, Codable, Sendable, Equatable {
    case draft = "DRAFT"
    case proposed = "PROPOSED"
    case active = "ACTIVE"
    case overdue = "OVERDUE"
    case closed = "CLOSED"
    case cancelled = "CANCELLED"
}

public struct FlightPlanListItemView: Codable, Sendable, Equatable, Identifiable {
    public var planId: String
    public var providerPlanId: String?
    public var aircraftId: String
    public var flightRules: FlightRules
    public var routeTitle: String
    public var statusBadge: PlanListStatusBadge
    public var beaconCode: String?
    public var canRemove: Bool
    public var requiresArrivalLocationOnClose: Bool
    public var alerts: [FlightPlanAlert]
    public var updatedAtUnix: Int64

    public var id: String { planId }
}

public struct FlightPlanListView: Codable, Sendable, Equatable {
    public var items: [FlightPlanListItemView]
}

// MARK: - Phase 2 Exchange & Connext DTOs

public struct ExchangeWaypointDto: Codable, Sendable, Equatable {
    public var identifier: String
    public var garminType: String
    public var countryCode: String
    public var latitudeDeg: Double?
    public var longitudeDeg: Double?
    public var elevationM: Double
    public var comment: String
}

public struct ParsedExchangeRouteDto: Codable, Sendable, Equatable {
    public var formatLabel: String
    public var routeName: String
    public var tokens: [String]
    public var explicitWaypoints: [ExchangeWaypointDto]?
}

public struct ExportWaypointDto: Encodable, Sendable {
    public var ident: String
    public var garminType: String
    public var region: String
    public var name: String
    public var latitudeDeg: Double
    public var longitudeDeg: Double
    public var altitudeDatumM: Double
    public var altitudeLabel: String?
    public var turnBadge: String?

    public init(
        ident: String,
        garminType: String,
        region: String,
        name: String,
        latitudeDeg: Double,
        longitudeDeg: Double,
        altitudeDatumM: Double,
        altitudeLabel: String? = nil,
        turnBadge: String? = nil
    ) {
        self.ident = ident
        self.garminType = garminType
        self.region = region
        self.name = name
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.altitudeDatumM = altitudeDatumM
        self.altitudeLabel = altitudeLabel
        self.turnBadge = turnBadge
    }
}

public struct EncodeFpnWaypointDto: Encodable, Sendable {
    public var ident: String
    public var latitudeDeg: Double
    public var longitudeDeg: Double
    public var isAirport: Bool
    public var isCifp: Bool
    public var airwayOrProcedureTag: String

    public init(
        ident: String,
        latitudeDeg: Double,
        longitudeDeg: Double,
        isAirport: Bool,
        isCifp: Bool,
        airwayOrProcedureTag: String
    ) {
        self.ident = ident
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.isAirport = isAirport
        self.isCifp = isCifp
        self.airwayOrProcedureTag = airwayOrProcedureTag
    }
}

public struct EncodeProcTagDto: Encodable, Sendable {
    public var airportIdent: String
    public var procedureIdent: String
    public var runwayTransitionIdent: String?
    public var enrouteOrFeederTransitionIdent: String?
    public var isPartial: Bool
    public var isVectorsToFinal: Bool

    public init(
        airportIdent: String,
        procedureIdent: String,
        runwayTransitionIdent: String? = nil,
        enrouteOrFeederTransitionIdent: String? = nil,
        isPartial: Bool = false,
        isVectorsToFinal: Bool = false
    ) {
        self.airportIdent = airportIdent
        self.procedureIdent = procedureIdent
        self.runwayTransitionIdent = runwayTransitionIdent
        self.enrouteOrFeederTransitionIdent = enrouteOrFeederTransitionIdent
        self.isPartial = isPartial
        self.isVectorsToFinal = isVectorsToFinal
    }
}

public struct EncodedConnextFpnResult: Decodable, Sendable, Equatable {
    public var fpnBody: String
    public var note: String
}

public struct DecodedConnextWaypointDto: Decodable, Sendable, Equatable {
    public var ident: String
    public var latitudeDeg: Double
    public var longitudeDeg: Double
    public var hasCoords: Bool
    public var altitudeConstraint: String?
}

public struct DecodedConnextFpnResult: Decodable, Sendable, Equatable {
    public var waypoints: [DecodedConnextWaypointDto]
    public var departureTag: String?
    public var arrivalTag: String?
    public var approachTag: String?
}
