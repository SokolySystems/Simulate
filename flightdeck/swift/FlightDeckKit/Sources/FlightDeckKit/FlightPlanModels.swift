import Foundation
import simd

/// Surveyed runway pavement and threshold centerline segment in `WGS-84` coordinates.
public struct SurveyedRunwaySegment: Equatable, Sendable {
    public let endA: String
    public let lonA: Double
    public let latA: Double
    public let endB: String
    public let lonB: Double
    public let latB: Double
    public let thrLonA: Double
    public let thrLatA: Double
    public let thrLonB: Double
    public let thrLatB: Double
    public let lengthM: Double
    public let widthM: Double
    public let displacedAM: Double
    public let displacedBM: Double

    public init(
        endA: String,
        lonA: Double,
        latA: Double,
        endB: String,
        lonB: Double,
        latB: Double,
        thrLonA: Double? = nil,
        thrLatA: Double? = nil,
        thrLonB: Double? = nil,
        thrLatB: Double? = nil,
        lengthM: Double,
        widthM: Double,
        displacedAM: Double = 0.0,
        displacedBM: Double = 0.0
    ) {
        self.endA = endA
        self.lonA = lonA
        self.latA = latA
        self.endB = endB
        self.lonB = lonB
        self.latB = latB
        self.thrLonA = thrLonA ?? lonA
        self.thrLatA = thrLatA ?? latA
        self.thrLonB = thrLonB ?? lonB
        self.thrLatB = thrLatB ?? latB
        self.lengthM = lengthM
        self.widthM = widthM
        self.displacedAM = displacedAM
        self.displacedBM = displacedBM
    }
}

/// Grouping bucket for displaying ATC & airport communication frequencies.
public enum CommFrequencyBucket: String, CaseIterable, Identifiable, Sendable {
    case weather = "Weather"
    case clearance = "Clearance"
    case ground = "Ground"
    case tower = "Tower"
    case common = "Common"
    case approach = "Approach / Departure"
    case enroute = "Center / FSS / Other"

    public var id: String { rawValue }
}

/// Published FAA NASR VHF/UHF communication frequency entry for airports and airspaces.
public struct CommFrequencyItem: Identifiable, Hashable, Codable, Sendable {
    public let role: String
    public let label: String
    public let freqMhz: String
    public let freqKhz: Int
    public let callsign: String
    public let sector: String
    public let hours: String
    public let remark: String

    public var id: String { "\(role)|\(freqKhz)|\(callsign)|\(sector)" }

    enum CodingKeys: String, CodingKey {
        case role
        case label
        case freqMhz = "freq_mhz"
        case freqKhz = "freq_khz"
        case callsign
        case sector
        case hours
        case remark
    }

    public init(
        role: String,
        label: String,
        freqMhz: String,
        freqKhz: Int,
        callsign: String = "",
        sector: String = "",
        hours: String = "",
        remark: String = ""
    ) {
        self.role = role
        self.label = label
        self.freqMhz = freqMhz
        self.freqKhz = freqKhz
        self.callsign = callsign
        self.sector = sector
        self.hours = hours
        self.remark = remark
    }

    public var bucket: CommFrequencyBucket {
        switch role.uppercased() {
        case "ATIS", "AWOS", "ASOS": .weather
        case "CLNC", "CD": .clearance
        case "GND": .ground
        case "TWR": .tower
        case "CTAF", "UNICOM", "MULTICOM": .common
        case "APCH", "DEP": .approach
        default: .enroute
        }
    }

    public var isUhf: Bool {
        freqKhz >= 225_000
    }

    public var isPhoneOnly: Bool {
        freqKhz == 0
    }

    public var isDatis: Bool {
        role.uppercased() == "ATIS"
            && (sector.localizedCaseInsensitiveContains("D-ATIS") || remark.localizedCaseInsensitiveContains("D-ATIS"))
    }

    public var displayFrequency: String {
        freqMhz.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// ForeFlight-style service/facility callsign title (e.g. `Caldwell Clearance Delivery`, `ASOS`, `D-ATIS`).
    public var displayTitle: String {
        let roleCode = role.uppercased()
        let formattedCall = Self.formatTitleCallsign(callsign)
        switch roleCode {
        case "ATIS":
            return isDatis ? "D-ATIS" : "ATIS"
        case "AWOS", "ASOS":
            let upper = callsign.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
            if upper.hasPrefix("ASOS") || upper.hasPrefix("AWOS") {
                return upper
            }
            return label.isEmpty ? "AWOS / ASOS" : label
        case "CTAF", "UNICOM", "MULTICOM":
            return roleCode
        case "CLNC", "CD":
            return Self.appendRoleSuffix(
                to: formattedCall,
                roleWord: "Clearance Delivery",
                skipIfContains: ["CLEARANCE", "CLNC", "APPROACH", "CENTER", "ARTCC", "TRACON", "RAPCON", "CERAP", "FSS"]
            )
        case "GND":
            return Self.appendRoleSuffix(to: formattedCall, roleWord: "Ground", skipIfContains: ["GROUND", "GND"])
        case "TWR":
            return Self.appendRoleSuffix(to: formattedCall, roleWord: "Tower", skipIfContains: ["TOWER", "TWR"])
        case "APCH":
            return Self.appendRoleSuffix(to: formattedCall, roleWord: "Approach", skipIfContains: ["APPROACH", "APCH"])
        case "DEP":
            return Self.appendRoleSuffix(to: formattedCall, roleWord: "Departure", skipIfContains: ["DEPARTURE", "DEP"])
        case "CTR":
            return Self.appendRoleSuffix(to: formattedCall, roleWord: "Center", skipIfContains: ["CENTER", "ARTCC"])
        default:
            return formattedCall.isEmpty ? (label.isEmpty ? roleCode : label) : formattedCall
        }
    }

    /// Formatted US 10-digit telephone numbers found in `remark`, rendered as `(NNN) NNN-NNNN`.
    public var formattedPhones: [String] {
        Self.extractFormattedPhones(from: remark)
    }

    /// Operating hours when published and non-continuous (`nil` for empty or `24`).
    public var formattedHours: String? {
        let trimmed = hours.trimmingCharacters(in: .whitespacesAndNewlines)
        let upper = trimmed.uppercased()
        if trimmed.isEmpty || upper == "24" || upper == "24 HRS" || upper == "24HR" {
            return nil
        }
        return trimmed
    }

    /// Supplemental sector / agency / lighting note with already-rendered `Tel:` phone prefixes removed.
    public var detailSubtitle: String? {
        var parts: [String] = []
        let sec = sector.trimmingCharacters(in: .whitespacesAndNewlines)
        if !sec.isEmpty,
           sec.caseInsensitiveCompare("D-ATIS") != .orderedSame,
           sec.caseInsensitiveCompare("Phone") != .orderedSame {
            parts.append(sec)
        }
        let cleanedRemark = Self.stripPhoneNumbers(from: remark)
        if !cleanedRemark.isEmpty {
            parts.append(cleanedRemark)
        }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    private static func appendRoleSuffix(
        to base: String,
        roleWord: String,
        skipIfContains: [String]
    ) -> String {
        guard !base.isEmpty else { return roleWord }
        let upper = base.uppercased()
        if skipIfContains.contains(where: { upper.contains($0) }) {
            return base
        }
        return "\(base) \(roleWord)"
    }

    private static func formatTitleCallsign(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }
        let keepUpper: Set<String> = [
            "ATIS", "D-ATIS", "ASOS", "AWOS", "AWOS-1", "AWOS-2", "AWOS-3",
            "AWOS-3P", "AWOS-3PT", "CTAF", "UNICOM", "MULTICOM", "FSS", "RCO",
            "VHF", "UHF", "ARTCC", "TRACON", "RAPCON", "CERAP", "USAF", "AFB",
            "AAF", "NAS", "MCAS", "CGAS", "INTL", "GCO", "STAR",
        ]
        return trimmed
            .split(whereSeparator: \.isWhitespace)
            .map { token -> String in
                let word = String(token)
                let up = word.uppercased()
                if keepUpper.contains(up) { return up }
                if word == word.uppercased() || word == word.lowercased() {
                    return word.prefix(1).uppercased() + word.dropFirst().lowercased()
                }
                return word
            }
            .joined(separator: " ")
    }

    private static func extractFormattedPhones(from raw: String) -> [String] {
        guard !raw.isEmpty else { return [] }
        let patterns = [
            #"\((\d{3})\)\s*(\d{3})-(\d{4})"#,
            #"\b(\d{3})-(\d{3})-(\d{4})\b"#,
        ]
        var seen: Set<String> = []
        var ordered: [String] = []
        let ns = raw as NSString
        for pattern in patterns {
            guard let regex = try? NSRegularExpression(pattern: pattern) else { continue }
            let matches = regex.matches(in: raw, range: NSRange(location: 0, length: ns.length))
            for m in matches where m.numberOfRanges == 4 {
                let area = ns.substring(with: m.range(at: 1))
                let prefix = ns.substring(with: m.range(at: 2))
                let line = ns.substring(with: m.range(at: 3))
                let formatted = "(\(area)) \(prefix)-\(line)"
                if seen.insert(formatted).inserted {
                    ordered.append(formatted)
                }
            }
        }
        return ordered
    }

    private static func stripPhoneNumbers(from raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }
        let patterns = [
            #"(?:Tel:\s*)?\(\d{3}\)\s*\d{3}-\d{4}"#,
            #"(?:Tel:\s*)?\b\d{3}-\d{3}-\d{4}\b"#,
        ]
        var text = trimmed
        for pattern in patterns {
            if let regex = try? NSRegularExpression(pattern: pattern, options: .caseInsensitive) {
                text = regex.stringByReplacingMatches(
                    in: text,
                    range: NSRange(location: 0, length: (text as NSString).length),
                    withTemplate: ""
                )
            }
        }
        return text
            .components(separatedBy: "·")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
            .joined(separator: " · ")
    }
}

/// Hemispheric cruising altitude rule band (`14 CFR § 91.159` / `§ 91.179`).
public struct AirspaceCruiseBand: Hashable, Codable, Sendable {
    public let stratum: String
    public let eastbound: String
    public let westbound: String

    public init(stratum: String, eastbound: String, westbound: String) {
        self.stratum = stratum
        self.eastbound = eastbound
        self.westbound = westbound
    }
}

/// Applicable hemispheric cruising altitude table attached to FIR / UIR volumes.
public struct AirspaceCruiseTable: Hashable, Codable, Sendable {
    public let courseBasis: String
    public let bands: [AirspaceCruiseBand]

    enum CodingKeys: String, CodingKey {
        case courseBasis = "course_basis"
        case bands
    }

    public init(courseBasis: String, bands: [AirspaceCruiseBand]) {
        self.courseBasis = courseBasis
        self.bands = bands
    }
}

/// Airspace volume hit returned by offline `airspace.pmtiles` point inspection or catalog search.
public struct InspectedAirspace: Identifiable, Hashable, Codable, Sendable {
    public let airspaceKey: String
    public let ident: String
    public let name: String
    public let classCode: String
    public let localType: String
    public let lowerFt: Int
    public let upperFt: Int
    public let lowerDatum: String
    public let upperDatum: String
    public let lowerExclusive: Bool
    public let upperExclusive: Bool
    public let lowerMinAglFt: Int?
    public let upperMinAglFt: Int?
    public let altitudeSummary: String
    public let agency: String
    public let hours: String
    public let isEnrouteBlanket: Bool
    public let centerLat: Double
    public let centerLon: Double
    public let frequencies: [CommFrequencyItem]
    public let remarks: String
    public let cruiseTable: AirspaceCruiseTable?
    public let outlineGeoJson: String

    /// The NASR special-use code A denotes an alert area. Only controlled types use CLASS.
    public var categoryTitle: String {
        let type = localType.uppercased()
        switch type {
        case "ALERT", "RESTRICTED", "PROHIBITED", "WARNING":
            return type
        default:
            let code = classCode.uppercased()
            return type.hasPrefix("CLASS_") ? "CLASS \(code)" : code
        }
    }

    /// Short chart code for a row where the full category may not fit.
    public var compactCategoryTitle: String {
        localType.uppercased() == "ALERT" ? "ALERT" : classCode
    }

    public var id: String {
        let floor = "\(lowerDatum)\(lowerFt)|\(lowerExclusive)|\(lowerMinAglFt ?? -1)"
        let ceiling = "\(upperDatum)\(upperFt)|\(upperExclusive)|\(upperMinAglFt ?? -1)"
        return "\(airspaceKey)|\(name)|\(floor)|\(ceiling)"
    }

    enum CodingKeys: String, CodingKey {
        case airspaceKey = "airspace_key"
        case ident
        case name
        case classCode = "class_code"
        case localType = "local_type"
        case lowerFt = "lower_ft"
        case upperFt = "upper_ft"
        case lowerDatum = "lower_datum"
        case upperDatum = "upper_datum"
        case lowerExclusive = "lower_exclusive"
        case upperExclusive = "upper_exclusive"
        case lowerMinAglFt = "lower_min_agl_ft"
        case upperMinAglFt = "upper_min_agl_ft"
        case altitudeSummary = "altitude_summary"
        case agency
        case hours
        case isEnrouteBlanket = "is_enroute_blanket"
        case centerLat = "center_lat"
        case centerLon = "center_lon"
        case frequencies
        case remarks
        case cruiseTable = "cruise_table"
        case outlineGeoJson = "outline_geojson"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.airspaceKey = try c.decode(String.self, forKey: .airspaceKey)
        self.ident = try c.decode(String.self, forKey: .ident)
        self.name = try c.decode(String.self, forKey: .name)
        self.classCode = try c.decode(String.self, forKey: .classCode)
        self.localType = try c.decode(String.self, forKey: .localType)
        self.lowerFt = try c.decode(Int.self, forKey: .lowerFt)
        self.upperFt = try c.decode(Int.self, forKey: .upperFt)
        self.lowerDatum = try c.decode(String.self, forKey: .lowerDatum)
        self.upperDatum = try c.decode(String.self, forKey: .upperDatum)
        self.lowerExclusive = try c.decodeIfPresent(Bool.self, forKey: .lowerExclusive) ?? false
        self.upperExclusive = try c.decodeIfPresent(Bool.self, forKey: .upperExclusive) ?? false
        self.lowerMinAglFt = try c.decodeIfPresent(Int.self, forKey: .lowerMinAglFt)
        self.upperMinAglFt = try c.decodeIfPresent(Int.self, forKey: .upperMinAglFt)
        self.altitudeSummary = try c.decode(String.self, forKey: .altitudeSummary)
        self.agency = try c.decode(String.self, forKey: .agency)
        self.hours = try c.decode(String.self, forKey: .hours)
        self.isEnrouteBlanket = try c.decode(Bool.self, forKey: .isEnrouteBlanket)
        self.centerLat = try c.decode(Double.self, forKey: .centerLat)
        self.centerLon = try c.decode(Double.self, forKey: .centerLon)
        self.frequencies = try c.decode([CommFrequencyItem].self, forKey: .frequencies)
        self.remarks = try c.decodeIfPresent(String.self, forKey: .remarks) ?? ""
        self.cruiseTable = try c.decodeIfPresent(AirspaceCruiseTable.self, forKey: .cruiseTable)
        self.outlineGeoJson = try c.decode(String.self, forKey: .outlineGeoJson)
    }

    public init(
        airspaceKey: String,
        ident: String,
        name: String,
        classCode: String,
        localType: String,
        lowerFt: Int,
        upperFt: Int,
        lowerDatum: String,
        upperDatum: String,
        lowerExclusive: Bool = false,
        upperExclusive: Bool = false,
        lowerMinAglFt: Int? = nil,
        upperMinAglFt: Int? = nil,
        altitudeSummary: String,
        agency: String,
        hours: String,
        isEnrouteBlanket: Bool,
        centerLat: Double,
        centerLon: Double,
        frequencies: [CommFrequencyItem],
        remarks: String = "",
        cruiseTable: AirspaceCruiseTable? = nil,
        outlineGeoJson: String
    ) {
        self.airspaceKey = airspaceKey
        self.ident = ident
        self.name = name
        self.classCode = classCode
        self.localType = localType
        self.lowerFt = lowerFt
        self.upperFt = upperFt
        self.lowerDatum = lowerDatum
        self.upperDatum = upperDatum
        self.lowerExclusive = lowerExclusive
        self.upperExclusive = upperExclusive
        self.lowerMinAglFt = lowerMinAglFt
        self.upperMinAglFt = upperMinAglFt
        self.altitudeSummary = altitudeSummary
        self.agency = agency
        self.hours = hours
        self.isEnrouteBlanket = isEnrouteBlanket
        self.centerLat = centerLat
        self.centerLon = centerLon
        self.frequencies = frequencies
        self.remarks = remarks
        self.cruiseTable = cruiseTable
        self.outlineGeoJson = outlineGeoJson
    }

    /// Whom to call before entering: approach for class B and C, the tower for class D, and the
    /// controlling agency for other airspace. `nil` when the data has only other services, such as ATIS.
    public var controlFrequency: CommFrequencyItem? {
        let roles = switch classCode.uppercased() {
        case "B", "C": ["APCH", "DEP"]
        case "D": ["TWR", "APCH"]
        default: ["CTR", "APCH", "DEP", "TWR"]
        }
        let civil = frequencies.filter { !$0.isUhf && !$0.isPhoneOnly }
        return roles.lazy.compactMap { role in civil.first { $0.role.uppercased() == role } }.first
    }
}

/// Surveyed airport metadata resolved from `AirportDatabase` on `WGS-84` Earth.
public struct ResolvedAirport: Equatable, Sendable {
    public let code: String
    public let name: String
    public let municipality: String
    public let latitudeDeg: Double
    public let longitudeDeg: Double
    public let elevationDatumM: Double
    public let towered: Bool
    public let longestRunwayM: Double
    public let runways: [String]
    public let runwaySegments: [SurveyedRunwaySegment]
    public let frequencies: [CommFrequencyItem]

    public init(
        code: String,
        name: String,
        municipality: String,
        latitudeDeg: Double,
        longitudeDeg: Double,
        elevationDatumM: Double,
        towered: Bool,
        longestRunwayM: Double,
        runways: [String],
        runwaySegments: [SurveyedRunwaySegment] = [],
        frequencies: [CommFrequencyItem] = []
    ) {
        self.code = code
        self.name = name
        self.municipality = municipality
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.elevationDatumM = elevationDatumM
        self.towered = towered
        self.longestRunwayM = longestRunwayM
        self.runways = runways
        self.runwaySegments = runwaySegments
        self.frequencies = frequencies
    }
}

/// Structured altitude constraint (`At`, `At or Above`, `At or Below`, `Between`, `None`) for EFB NavLog / GCS.
public enum WaypointAltitudeConstraint: Equatable, Codable, Sendable {
    case none
    case at(feet: Int)
    case atOrAbove(feet: Int)
    case atOrBelow(feet: Int)
    case between(lowerFeet: Int, upperFeet: Int)

    public var isAssigned: Bool {
        self != .none
    }

    public var primaryFeet: Int? {
        switch self {
        case .none: nil
        case .at(let ft), .atOrAbove(let ft), .atOrBelow(let ft): ft
        case .between(let lo, _): lo
        }
    }

    public var conciseLabel: String {
        switch self {
        case .none: ""
        case .at(let ft): "@\(Self.formatDisplayAlt(ft))"
        case .atOrAbove(let ft): "≥\(Self.formatDisplayAlt(ft))"
        case .atOrBelow(let ft): "≤\(Self.formatDisplayAlt(ft))"
        case .between(let lo, let hi): "\(Self.formatDisplayAlt(lo))-\(Self.formatDisplayAlt(hi))"
        }
    }

    /// Inline route-capsule suffix rendered right next to the waypoint ident (e.g. `"@2000'"`, `"@≥2000'"`, `"@≤3000'"`, `"@2000'-4000'"`).
    public var capsuleSuffix: String {
        switch self {
        case .none: ""
        case .at(let ft): "@\(Self.formatDisplayAlt(ft))"
        case .atOrAbove(let ft): "@≥\(Self.formatDisplayAlt(ft))"
        case .atOrBelow(let ft): "@≤\(Self.formatDisplayAlt(ft))"
        case .between(let lo, let hi): "@\(Self.formatDisplayAlt(lo))-\(Self.formatDisplayAlt(hi))"
        }
    }

    /// Parses user-typed or wire/FPL-encoded altitude constraints (`2000`, `2000'`, `≥2000'`, `>=2000`, `2000+`, `2000A`, `≤3000'`, `<=3000`, `3000-`, `3000B`, `2000-4000`, `FL180+`).
    public static func parse(_ raw: String) -> WaypointAltitudeConstraint? {
        FlightPlanRustBridge.parseAltitudeConstraint(raw)
    }

    private static func formatDisplayAlt(_ ft: Int) -> String {
        if ft >= 18_000 && ft % 100 == 0 {
            return "FL\(ft / 100)"
        }
        return "\(ft)'"
    }
}

/// ARINC 424 waypoint sequencing turn geometry (`Fly-By` lead turn vs. `Fly-Over` `◎` station passage).
public enum WaypointTurnType: String, Codable, CaseIterable, Identifiable, Sendable {
    case flyBy = "Fly-By"
    case flyOver = "Fly-Over"

    public var id: String { rawValue }
}

/// Pilot-specified forced turn direction out of a flight-plan fix (`Auto`, `Left`, `Right`).
public enum WaypointTurnDirection: String, Codable, CaseIterable, Identifiable, Sendable {
    case auto = "Auto"
    case left = "Left"
    case right = "Right"

    public var id: String { rawValue }
}

/// Active CIFP terminal procedure loaded into `flightPlanWaypoints` (`SID`, `STAR`, or `Approach`).
public struct LoadedProcedureSelection: Equatable, Identifiable, Sendable {
    public var id: String { "\(kind.rawValue):\(airportIdent):\(procedureIdent)" }
    public let kind: CifpProcedureKind
    public let airportIdent: String
    public let procedureIdent: String
    public let humanTitle: String
    public let shortBadge: String
    public let runwayTransitionIdent: String?
    public let enrouteOrFeederTransitionIdent: String?
    public let isVectorsToFinal: Bool
    public let partialStartFixIdent: String?
    public let partialExitFixIdent: String?
    public let includeMissedApproach: Bool
    public let isPartial: Bool
    public let hasVectorLegs: Bool
    public let vtfFafIdent: String?
    public let vtfFafLatDeg: Double?
    public let vtfFafLonDeg: Double?
    public let vtfInboundCourseTrueDeg: Double?

    public init(
        kind: CifpProcedureKind,
        airportIdent: String,
        procedureIdent: String,
        humanTitle: String,
        shortBadge: String,
        runwayTransitionIdent: String? = nil,
        enrouteOrFeederTransitionIdent: String? = nil,
        isVectorsToFinal: Bool = false,
        partialStartFixIdent: String? = nil,
        partialExitFixIdent: String? = nil,
        includeMissedApproach: Bool = false,
        isPartial: Bool = false,
        hasVectorLegs: Bool = false,
        vtfFafIdent: String? = nil,
        vtfFafLatDeg: Double? = nil,
        vtfFafLonDeg: Double? = nil,
        vtfInboundCourseTrueDeg: Double? = nil
    ) {
        self.kind = kind
        self.airportIdent = airportIdent
        self.procedureIdent = procedureIdent
        self.humanTitle = humanTitle
        self.shortBadge = shortBadge
        self.runwayTransitionIdent = runwayTransitionIdent
        self.enrouteOrFeederTransitionIdent = enrouteOrFeederTransitionIdent
        self.isVectorsToFinal = isVectorsToFinal
        self.partialStartFixIdent = partialStartFixIdent
        self.partialExitFixIdent = partialExitFixIdent
        self.includeMissedApproach = includeMissedApproach
        self.isPartial = isPartial
        self.hasVectorLegs = hasVectorLegs
        self.vtfFafIdent = vtfFafIdent
        self.vtfFafLatDeg = vtfFafLatDeg
        self.vtfFafLonDeg = vtfFafLonDeg
        self.vtfInboundCourseTrueDeg = vtfInboundCourseTrueDeg
    }

    public var summaryLabel: String {
        var tags: [String] = []
        if isVectorsToFinal {
            tags.append("VTF")
        } else if let tr = enrouteOrFeederTransitionIdent, !tr.isEmpty {
            tags.append(tr)
        } else if let rwy = runwayTransitionIdent, !rwy.isEmpty {
            tags.append(rwy)
        }
        if isPartial {
            tags.append("PARTIAL")
        }
        return tags.isEmpty
            ? "\(airportIdent) \(shortBadge)"
            : "\(airportIdent) \(shortBadge) (\(tags.joined(separator: "·")))"
    }
}

/// Wire encoding strategy for Connext `FPN/RI` uploads to a connected Garmin panel.
public enum PanelFlightPlanTransferMode: String, CaseIterable, Identifiable, Sendable {
    /// Lateral coordinates `:F:<IDENT>,<COORD>` only (most reliable on GPS 175 / FS 210 across database cycles).
    case enrouteFixesOnly = "Fixes Only (:F:)"
    /// Full Garmin `190-01007` GFP `:DA:/:D:/:R:/:F:/:AA:/:A:/:AP:` tags when terminal procedures are loaded.
    case garminGfpProcedures = "GFP Procedures (:D:/:A:/:AP:)"

    public var id: String { rawValue }
}

/// Ordered typed waypoint token in the EFB / GCS flight plan (`FPL`).
public struct FlightPlanWaypoint: Equatable, Identifiable, Sendable {
    public let id: UUID
    public var pointKey: String
    public var ident: String
    public var kind: WaypointKind
    public var name: String
    public var region: String
    public var latitudeDeg: Double
    public var longitudeDeg: Double
    public var altitudeDatumM: Double
    public var runways: [String]
    /// Optional airway or CIFP procedure tag (`"V3"`, `"SID PORTT4"`, `"STAR LVZ5"`, `"RNAV 22"`).
    public var airwayOrProcedureTag: String
    /// Optional CIFP / MEA altitude & fix role tag (`"+3000 FT · IAF"`, `"+1800 FT · FAF"`, `"MEA 3000"`).
    public var altitudeConstraintTag: String
    /// Structured altitude constraint edited by the pilot or decoded from CIFP.
    public var altitudeConstraint: WaypointAltitudeConstraint
    /// Fly-By vs. Fly-Over (`◎`) ARINC 424 turn behavior.
    public var turnType: WaypointTurnType
    /// Optional forced left/right turn direction.
    public var turnDirection: WaypointTurnDirection
    /// Concise procedure fix role (`"IAF"`, `"FAF"`, `"MAPt"`, `"VTF"`).
    public var procedureRoleTag: String
    /// Whether this leg belongs to the missed-approach segment (`after` destination airport).
    public var isMissedApproach: Bool
    /// Original canonical ICAO Item 15 definition (`"JFK180020"`, `"JFK180/DPK270"`, `"4030N07415W"`).
    public var icaoDefinition: String?
    /// Optional speed/level change (`"N0120A055"`) or cruise-climb envelope (`"C/M082F290F350"`).
    public var speedLevelChange: String?
    /// Optional preceding route modifier (`"DCT"`, `"VFR"`, `"IFR"`, `"STAY1/0030"`, etc.).
    public var routeModifier: String?
    /// Time to cross this point, in Unix seconds.
    public var totUtcS: Int64?
    /// The route has this point of its own, and a departure or an arrival joins it here. The point
    /// stays when the procedure goes.
    public var joinsProcedure = false
    /// The airway that leads here from the point before.
    public var airwayLeg: AirwayLeg?

    public var effectiveAltitudeDisplayTag: String {
        let label = altitudeConstraint.conciseLabel
        if !label.isEmpty {
            return procedureRoleTag.isEmpty ? label : "\(label) · \(procedureRoleTag)"
        }
        if !altitudeConstraintTag.isEmpty {
            return altitudeConstraintTag
        }
        return procedureRoleTag
    }

    /// Full FPL capsule text combining optional `◎` fly-over symbol, `ident`, and altitude suffix (`47N@2000'`).
    public var capsuleDisplayIdent: String {
        let foPrefix = (turnType == .flyOver) ? "◎" : ""
        return "\(foPrefix)\(ident)\(altitudeConstraint.capsuleSuffix)"
    }

    public var turnBadgeText: String {
        var parts: [String] = []
        if turnType == .flyOver {
            parts.append("◎ FO")
        }
        switch turnDirection {
        case .auto: break
        case .left: parts.append("L")
        case .right: parts.append("R")
        }
        return parts.joined(separator: "·")
    }

    public init(
        id: UUID = UUID(),
        pointKey: String? = nil,
        ident: String,
        kind: WaypointKind = .airport,
        name: String,
        region: String = "",
        latitudeDeg: Double,
        longitudeDeg: Double,
        altitudeDatumM: Double = 0.0,
        runways: [String] = [],
        airwayOrProcedureTag: String = "",
        altitudeConstraintTag: String = "",
        altitudeConstraint: WaypointAltitudeConstraint = .none,
        turnType: WaypointTurnType = .flyBy,
        turnDirection: WaypointTurnDirection = .auto,
        procedureRoleTag: String = "",
        isMissedApproach: Bool = false,
        icaoDefinition: String? = nil,
        speedLevelChange: String? = nil,
        routeModifier: String? = nil,
        totUtcS: Int64? = nil
    ) {
        self.id = id
        self.pointKey = pointKey ?? "\(kind.rawValue):\(ident)"
        self.ident = ident
        self.kind = kind
        self.name = name
        self.region = region
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.altitudeDatumM = altitudeDatumM
        self.runways = runways
        self.airwayOrProcedureTag = airwayOrProcedureTag
        self.altitudeConstraintTag = altitudeConstraintTag
        self.altitudeConstraint = altitudeConstraint
        self.turnType = turnType
        self.turnDirection = turnDirection
        self.procedureRoleTag = procedureRoleTag
        self.isMissedApproach = isMissedApproach
        self.icaoDefinition = icaoDefinition
        self.speedLevelChange = speedLevelChange
        self.routeModifier = routeModifier
        self.totUtcS = totUtcS
    }

    public init(
        id: UUID = UUID(),
        point: NavigationPoint,
        airwayOrProcedureTag: String = "",
        altitudeConstraintTag: String = "",
        altitudeConstraint: WaypointAltitudeConstraint = .none,
        turnType: WaypointTurnType = .flyBy,
        turnDirection: WaypointTurnDirection = .auto,
        procedureRoleTag: String = "",
        isMissedApproach: Bool = false,
        icaoDefinition: String? = nil,
        speedLevelChange: String? = nil,
        routeModifier: String? = nil,
        totUtcS: Int64? = nil
    ) {
        self.id = id
        self.pointKey = point.key
        self.ident = point.identifier
        self.kind = point.kind
        self.name = point.name
        self.region = point.region
        self.latitudeDeg = point.latitudeDeg
        self.longitudeDeg = point.longitudeDeg
        self.altitudeDatumM = point.elevationDatumM
        self.runways = point.runways
        self.airwayOrProcedureTag = airwayOrProcedureTag
        self.altitudeConstraintTag = altitudeConstraintTag
        self.altitudeConstraint = altitudeConstraint
        self.turnType = turnType
        self.turnDirection = turnDirection
        self.procedureRoleTag = procedureRoleTag
        self.isMissedApproach = isMissedApproach
        self.icaoDefinition = icaoDefinition
        self.speedLevelChange = speedLevelChange
        self.routeModifier = routeModifier
        self.totUtcS = totUtcS
    }
}

/// The part of an airway that leads to a waypoint.
public struct AirwayLeg: Codable, Equatable, Sendable {
    public let airway: String
    public let from: String
    public let to: String
}

/// Pure read-only compiled route derived from one `PlanSlotId` inside `FlightPlanRecord`.
public struct CompiledRoute: Equatable, Sendable {
    public let slot: PlanSlotId
    public let waypoints: [FlightPlanWaypoint]
    /// Parts of the route text that no waypoint stands for.
    public let unread: UnreadRouteText
    /// The words among them that the pilot has to look at.
    public let unresolvedTokens: [String]
    public let expandedNote: String?
    /// Which points of its procedures have no position and so are not in `waypoints`, in words.
    public let missingPointsNote: String?
    public let totalDistanceNm: Double
    public let estimatedEteMinutes: Int?
    public let estimatedFuelGal: Double?
    public let departureProcedure: LoadedProcedureSelection?
    public let arrivalProcedure: LoadedProcedureSelection?
    public let approachProcedure: LoadedProcedureSelection?

    public init(
        slot: PlanSlotId,
        waypoints: [FlightPlanWaypoint],
        unread: UnreadRouteText = UnreadRouteText(),
        expandedNote: String? = nil,
        missingPointsNote: String? = nil,
        totalDistanceNm: Double = 0.0,
        estimatedEteMinutes: Int? = nil,
        estimatedFuelGal: Double? = nil,
        departureProcedure: LoadedProcedureSelection? = nil,
        arrivalProcedure: LoadedProcedureSelection? = nil,
        approachProcedure: LoadedProcedureSelection? = nil
    ) {
        self.slot = slot
        self.waypoints = waypoints
        self.unread = unread
        unresolvedTokens = unread.unresolved.map(\.text)
        self.expandedNote = expandedNote
        self.missingPointsNote = missingPointsNote
        self.totalDistanceNm = totalDistanceNm
        self.estimatedEteMinutes = estimatedEteMinutes
        self.estimatedFuelGal = estimatedFuelGal
        self.departureProcedure = departureProcedure
        self.arrivalProcedure = arrivalProcedure
        self.approachProcedure = approachProcedure
    }
}

/// Complete compiled multi-slot projection derived purely from one authoritative `FlightPlanRecord`.
public struct CompiledFlightPlan: Equatable, Sendable {
    public let recordId: String
    public let active: CompiledRoute
    public let standby: CompiledRoute?
    public let alternate1: CompiledRoute?
    public let alternate2: CompiledRoute?

    public init(
        recordId: String,
        active: CompiledRoute,
        standby: CompiledRoute? = nil,
        alternate1: CompiledRoute? = nil,
        alternate2: CompiledRoute? = nil
    ) {
        self.recordId = recordId
        self.active = active
        self.standby = standby
        self.alternate1 = alternate1
        self.alternate2 = alternate2
    }

    public func route(for slot: PlanSlotId) -> CompiledRoute? {
        switch slot {
        case .active: return active
        case .standby: return standby
        case .alternate1: return alternate1
        case .alternate2: return alternate2
        }
    }
}

/// Great-circle leg summary between two planetographic coordinates on `radiusMeters`.
public struct RouteLegMetrics: Equatable, Sendable {
    /// Mean radius of the Earth (IUGG R1).
    public static let earthRadiusMeters = 6_371_008.8

    public let distanceMeters: Double
    public let initialBearingTrueDeg: Double

    public var distanceNauticalMiles: Double {
        distanceMeters / 1_852.0
    }

    public static func between(
        lat1Deg: Double,
        lon1Deg: Double,
        lat2Deg: Double,
        lon2Deg: Double,
        radiusMeters: Double = earthRadiusMeters
    ) -> RouteLegMetrics {
        FlightPlanRustBridge.computeLegMetrics(
            fromLatDeg: lat1Deg,
            fromLonDeg: lon1Deg,
            toLatDeg: lat2Deg,
            toLonDeg: lon2Deg,
            radiusMeters: radiusMeters
        )
    }

    /// Samples intermediate coordinates along the great-circle shortest arc between two waypoints,
    /// preserving the exact start and end coordinates as the first and last entries.
    public static func greatCircleSamples(
        fromLatDeg: Double,
        fromLonDeg: Double,
        toLatDeg: Double,
        toLonDeg: Double,
        radiusMeters: Double,
        stepNauticalMiles: Double = 15.0,
        minSteps: Int = 1,
        maxSteps: Int = 128
    ) -> [(latDeg: Double, lonDeg: Double)] {
        FlightPlanRustBridge.greatCircleSamples(
            fromLatDeg: fromLatDeg,
            fromLonDeg: fromLonDeg,
            toLatDeg: toLatDeg,
            toLonDeg: toLonDeg,
            radiusMeters: radiusMeters,
            stepNm: stepNauticalMiles,
            minSteps: minSteps,
            maxSteps: maxSteps
        ).map { (latDeg: $0.lat, lonDeg: $0.lon) }
    }
}

/// Avionics / ADS-B / GCS receiver hardware & link family (unifying EFB receivers with `Sokoly-App` GCS links).
public enum AvionicsReceiverFamily: String, CaseIterable, Identifiable, Sendable {
    /// Wi-Fi portable ADS-B / AHRS receiver streaming GDL-90 on UDP `:4000` (Sentry, Stratux, Garmin GDL).
    case wifiGdl90 = "Wi-Fi GDL-90"
    /// Direct USB-C dual-band `1090ES` / `978 UAT` SDR or serial receiver (DriverKit / ExternalAccessory stub).
    case usbAdsBStub = "USB ADS-B"
    /// Bidirectional `Sokoly` / `avionics-link` Connext TCP telemetry & GCS command link (`:5760`).
    case sokolyGcsTcp = "Sokoly GCS / panel link"

    public var id: String { rawValue }

    public var badgeLabel: String {
        switch self {
        case .wifiGdl90: "ADS-B :4000"
        case .usbAdsBStub: "USB SDR · STUB"
        case .sokolyGcsTcp: "GCS :5760"
        }
    }

    public var symbolName: String {
        switch self {
        case .wifiGdl90: "wifi.circle.fill"
        case .usbAdsBStub: "cable.connector.horizontal"
        case .sokolyGcsTcp: "antenna.radiowaves.left.and.right.circle.fill"
        }
    }

    /// Whether this link family carries a command uplink capable of holding a `Sokoly` GCS control lease.
    public var supportsControlUplink: Bool {
        switch self {
        case .sokolyGcsTcp: true
        case .wifiGdl90, .usbAdsBStub: false
        }
    }
}

/// Operator authority state matching `Sokoly-App`'s `ControlBarChrome` (`Observing` vs. `Control Lease`, `SAFE` vs. `ARM`).
public struct GcsControlState: Equatable, Sendable {
    public var receiverFamily: AvionicsReceiverFamily
    public var hasControlLease: Bool
    public var armTelegraphArmed: Bool
    public var activeGuidanceMode: String
    public var lastCommandNote: String

    public init(
        receiverFamily: AvionicsReceiverFamily = .wifiGdl90,
        hasControlLease: Bool = false,
        armTelegraphArmed: Bool = false,
        activeGuidanceMode: String = "NAV",
        lastCommandNote: String = "Observing telemetry (EFB passive)"
    ) {
        self.receiverFamily = receiverFamily
        self.hasControlLease = hasControlLease
        self.armTelegraphArmed = armTelegraphArmed
        self.activeGuidanceMode = activeGuidanceMode
        self.lastCommandNote = lastCommandNote
    }

    /// Honest command gating (`Sokoly-App` `rules::can_do` pattern): passive ADS-B / KML replay never fakes actuation.
    public func canActuate(isKmlPreview: Bool) -> Bool {
        guard !isKmlPreview else { return false }
        return receiverFamily.supportsControlUplink && hasControlLease
    }

    public func gatingReason(isKmlPreview: Bool) -> String? {
        if isKmlPreview {
            return "Read-only KML track preview — close preview to issue GCS commands."
        }
        if !receiverFamily.supportsControlUplink {
            return "\(receiverFamily.rawValue) is a receive-only surveillance link — switch to Sokoly GCS TCP or Simulation."
        }
        if !hasControlLease {
            return "Observing only — acquire Control Lease before issuing vehicle commands."
        }
        return nil
    }
}

/// Pilot-focused compact navigation & performance summary displayed in the minimized bottom `FPL` bar.
public struct CompactFlightPlanSummary: Equatable, Sendable {
    public let hasRoute: Bool
    /// Departure / first waypoint identifier when distinct from `currentIdent` (`"KEWR"`).
    public let originIdent: String?
    /// Whether `originIdent` and `currentIdent` are separated by already-sequenced intermediate waypoints.
    public let hasSequencedGapAfterOrigin: Bool
    /// Active `TO` waypoint currently being navigated toward (`"PIYIN"`, `"SBJ"`, `"N51"`).
    public let currentIdent: String?
    /// Immediate next waypoint after `currentIdent` (`"DODLY"`, `"N51"`), or `nil` on the final leg.
    public let nextIdent: String?
    /// Final destination identifier when distinct from both `currentIdent` and `nextIdent` (`"N51"`).
    public let destinationIdent: String?
    /// Selected destination runway badge (`"22"`, `"22L"`), Earth only.
    public let runwayBadge: String?
    /// True course / bearing (`0..360°`) from ownship (or prior fix) to `currentIdent`.
    public let bearingTrueDeg: Double?
    /// Great-circle distance (`NM`) to `currentIdent`.
    public let legDistanceNm: Double?
    /// Total remaining route distance (`NM`) from ownship (or `origin`) through `currentIdent` to final destination.
    public let remainingDistanceNm: Double?
    /// Whether `remainingDistanceNm` spans additional legs beyond `currentIdent`.
    public let hasRemainingLegsBeyondCurrent: Bool
    /// Estimated time enroute to final destination (`"0:09"`, `"1:24"`).
    public let eteFormatted: String?
    /// Estimated fuel required to final destination in US gallons (`Earth` only; `nil` off-world).
    public let fuelRequiredGal: Double?
    /// Whether `eteFormatted` & `fuelRequiredGal` use live `GS` (`true`) or planned cruise `KTAS` (`false`).
    public let usesLiveGroundSpeed: Bool
    /// Magnetic course / bearing (`0..360°`) from ownship (or prior fix) to `currentIdent`.
    public let bearingMagDeg: Double?
    /// Signed cross-track error (`NM`, positive = right of course, negative = left).
    public let xtkNm: Double?
    /// Estimated time enroute for the active leg only (`"0:09"`, `"1:24"`).
    public let legEteFormatted: String?
    /// Estimated UTC arrival timestamp at the final destination.
    public let etaUtcDate: Date?
    /// Distance remaining until Top-of-Descent (`NM`, 3:1 rule to destination + 1,000 ft), Earth only.
    public let todDistanceRemainingNm: Double?
    /// Assigned ATC beacon / squawk code from the active filed plan, if present.
    public let squawkCode: String?
    /// True when the active filed plan has unfiled local operational edits.
    public let hasUnfiledLocalChanges: Bool
    /// True when the staged standby slot originated from an ATC amendment.
    public let standbyIsAtcAmendment: Bool
    /// True when the active route contains missed-approach legs not yet activated.
    public let isMissedApproachAvailable: Bool
    /// True when automatic waypoint sequencing is suspended.
    public let sequencingSuspended: Bool

    public init(
        hasRoute: Bool,
        originIdent: String? = nil,
        hasSequencedGapAfterOrigin: Bool = false,
        currentIdent: String? = nil,
        nextIdent: String? = nil,
        destinationIdent: String? = nil,
        runwayBadge: String? = nil,
        bearingTrueDeg: Double? = nil,
        legDistanceNm: Double? = nil,
        remainingDistanceNm: Double? = nil,
        hasRemainingLegsBeyondCurrent: Bool = false,
        eteFormatted: String? = nil,
        fuelRequiredGal: Double? = nil,
        usesLiveGroundSpeed: Bool = false,
        bearingMagDeg: Double? = nil,
        xtkNm: Double? = nil,
        legEteFormatted: String? = nil,
        etaUtcDate: Date? = nil,
        todDistanceRemainingNm: Double? = nil,
        squawkCode: String? = nil,
        hasUnfiledLocalChanges: Bool = false,
        standbyIsAtcAmendment: Bool = false,
        isMissedApproachAvailable: Bool = false,
        sequencingSuspended: Bool = false
    ) {
        self.hasRoute = hasRoute
        self.originIdent = originIdent
        self.hasSequencedGapAfterOrigin = hasSequencedGapAfterOrigin
        self.currentIdent = currentIdent
        self.nextIdent = nextIdent
        self.destinationIdent = destinationIdent
        self.runwayBadge = runwayBadge
        self.bearingTrueDeg = bearingTrueDeg
        self.legDistanceNm = legDistanceNm
        self.remainingDistanceNm = remainingDistanceNm
        self.hasRemainingLegsBeyondCurrent = hasRemainingLegsBeyondCurrent
        self.eteFormatted = eteFormatted
        self.fuelRequiredGal = fuelRequiredGal
        self.usesLiveGroundSpeed = usesLiveGroundSpeed
        self.bearingMagDeg = bearingMagDeg
        self.xtkNm = xtkNm
        self.legEteFormatted = legEteFormatted
        self.etaUtcDate = etaUtcDate
        self.todDistanceRemainingNm = todDistanceRemainingNm
        self.squawkCode = squawkCode
        self.hasUnfiledLocalChanges = hasUnfiledLocalChanges
        self.standbyIsAtcAmendment = standbyIsAtcAmendment
        self.isMissedApproachAvailable = isMissedApproachAvailable
        self.sequencingSuspended = sequencingSuspended
    }
}

/// Complete reversible snapshot of flight-plan waypoints, active leg index, runway, and procedures
/// for deterministic `Ctrl-Z` / `Cmd-Z` route editing Undo & Redo.
public struct FlightPlanUndoSnapshot: Equatable, Sendable {
    public let waypoints: [FlightPlanWaypoint]
    public let activeWaypointIndex: Int
    public let destinationRunway: String?
    public let activeDepartureProcedure: LoadedProcedureSelection?
    public let activeArrivalProcedure: LoadedProcedureSelection?
    public let activeApproachProcedure: LoadedProcedureSelection?
    public let unread: UnreadRouteText

    public init(
        waypoints: [FlightPlanWaypoint],
        activeWaypointIndex: Int,
        destinationRunway: String?,
        activeDepartureProcedure: LoadedProcedureSelection?,
        activeArrivalProcedure: LoadedProcedureSelection?,
        activeApproachProcedure: LoadedProcedureSelection?,
        unread: UnreadRouteText = UnreadRouteText()
    ) {
        self.unread = unread
        self.waypoints = waypoints
        self.activeWaypointIndex = activeWaypointIndex
        self.destinationRunway = destinationRunway
        self.activeDepartureProcedure = activeDepartureProcedure
        self.activeArrivalProcedure = activeArrivalProcedure
        self.activeApproachProcedure = activeApproachProcedure
    }
}

/// Non-destructive procedure preview rendered on the map & profile strip before committing to FPL.
public struct ProcedurePreviewState: Equatable, Sendable {
    public let procedure: CifpProcedureSummary
    public let runwayTransitionIdent: String?
    public let enrouteOrFeederTransitionIdent: String?
    public let includeMissedApproach: Bool
    public let primaryWaypoints: [FlightPlanWaypoint]
    public let missedWaypoints: [FlightPlanWaypoint]

    public init(
        procedure: CifpProcedureSummary,
        runwayTransitionIdent: String?,
        enrouteOrFeederTransitionIdent: String?,
        includeMissedApproach: Bool,
        primaryWaypoints: [FlightPlanWaypoint],
        missedWaypoints: [FlightPlanWaypoint]
    ) {
        self.procedure = procedure
        self.runwayTransitionIdent = runwayTransitionIdent
        self.enrouteOrFeederTransitionIdent = enrouteOrFeederTransitionIdent
        self.includeMissedApproach = includeMissedApproach
        self.primaryWaypoints = primaryWaypoints
        self.missedWaypoints = missedWaypoints
    }
}

/// Vertical guidance visualization mode comparing precision continuous glidepath against step-down MDA.
public enum ApproachVerticalGuidanceMode: String, CaseIterable, Identifiable, Sendable {
    case precisionGlideslope = "ILS / LPV (GS)"
    case nonPrecisionStepdown = "LOC / LNAV (Step-down)"

    public var id: String { rawValue }

    public var shortLabel: String {
        switch self {
        case .precisionGlideslope: "GS 3.0°"
        case .nonPrecisionStepdown: "STEP / VDP"
        }
    }
}

/// Sampled DEM terrain height along the active along-track corridor.
public struct VerticalProfileTerrainSample: Equatable, Sendable {
    public let distanceNm: Double
    public let elevationFt: Double

    public init(distanceNm: Double, elevationFt: Double) {
        self.distanceNm = distanceNm
        self.elevationFt = elevationFt
    }
}

/// Single fix point projected onto the along-track 2D vertical profile strip.
public struct VerticalProfileFixPoint: Equatable, Identifiable, Sendable {
    public let id: String
    public let ident: String
    public let distanceNm: Double
    public let latitudeDeg: Double
    public let longitudeDeg: Double
    public let minAltitudeFt: Double?
    public let maxAltitudeFt: Double?
    public let glidepathAltitudeFt: Double?
    public let stepdownAltitudeFt: Double?
    public let constraintLabel: String
    public let isIaf: Bool
    public let isFaf: Bool
    public let isMapt: Bool
    public let isMissed: Bool
    public let isActive: Bool

    public init(
        id: String,
        ident: String,
        distanceNm: Double,
        latitudeDeg: Double,
        longitudeDeg: Double,
        minAltitudeFt: Double?,
        maxAltitudeFt: Double?,
        glidepathAltitudeFt: Double?,
        stepdownAltitudeFt: Double?,
        constraintLabel: String,
        isIaf: Bool,
        isFaf: Bool,
        isMapt: Bool,
        isMissed: Bool,
        isActive: Bool
    ) {
        self.id = id
        self.ident = ident
        self.distanceNm = distanceNm
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.minAltitudeFt = minAltitudeFt
        self.maxAltitudeFt = maxAltitudeFt
        self.glidepathAltitudeFt = glidepathAltitudeFt
        self.stepdownAltitudeFt = stepdownAltitudeFt
        self.constraintLabel = constraintLabel
        self.isIaf = isIaf
        self.isFaf = isFaf
        self.isMapt = isMapt
        self.isMissed = isMissed
        self.isActive = isActive
    }
}

/// Complete vertical profile snapshot shared between `FlightDeckController`, `MaplibreMetalView`, and `PadVerticalProfileStrip`.
public struct VerticalProfileSnapshot: Equatable, Sendable {
    public let title: String
    public let totalDistanceNm: Double
    public let minChartFt: Double
    public let maxChartFt: Double
    public let fixes: [VerticalProfileFixPoint]
    public let terrainSamples: [VerticalProfileTerrainSample]
    public let ownshipDistanceNm: Double?
    public let ownshipAltitudeFt: Double?
    public let vdpDistanceNm: Double?
    public let decisionAltitudeFt: Double?
    public let minimumDescentAltitudeFt: Double?
    public let guidanceMode: ApproachVerticalGuidanceMode
    public let isPreview: Bool

    public init(
        title: String,
        totalDistanceNm: Double,
        minChartFt: Double,
        maxChartFt: Double,
        fixes: [VerticalProfileFixPoint],
        terrainSamples: [VerticalProfileTerrainSample],
        ownshipDistanceNm: Double?,
        ownshipAltitudeFt: Double?,
        vdpDistanceNm: Double?,
        decisionAltitudeFt: Double?,
        minimumDescentAltitudeFt: Double?,
        guidanceMode: ApproachVerticalGuidanceMode,
        isPreview: Bool
    ) {
        self.title = title
        self.totalDistanceNm = totalDistanceNm
        self.minChartFt = minChartFt
        self.maxChartFt = maxChartFt
        self.fixes = fixes
        self.terrainSamples = terrainSamples
        self.ownshipDistanceNm = ownshipDistanceNm
        self.ownshipAltitudeFt = ownshipAltitudeFt
        self.vdpDistanceNm = vdpDistanceNm
        self.decisionAltitudeFt = decisionAltitudeFt
        self.minimumDescentAltitudeFt = minimumDescentAltitudeFt
        self.guidanceMode = guidanceMode
        self.isPreview = isPreview
    }
}
