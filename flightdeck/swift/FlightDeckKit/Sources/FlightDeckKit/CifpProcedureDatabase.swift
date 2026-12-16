import Foundation

/// ARINC 424-18 terminal procedure family compiled in `FBCIFP01` (`cifp_procedures.bin`).
public enum CifpProcedureKind: UInt8, CaseIterable, Codable, Identifiable, Sendable {
    /// Standard Instrument Departure (`PD`).
    case sid = 0
    /// Standard Terminal Arrival Route (`PE`).
    case star = 1
    /// Instrument Approach Procedure (`PF`).
    case approach = 2

    public var id: UInt8 { rawValue }

    public var badge: String {
        switch self {
        case .sid: "Departure"
        case .star: "Arrival"
        case .approach: "Approach"
        }
    }

    public var sectionTitle: String {
        switch self {
        case .sid: "Departure (SID)"
        case .star: "Arrival (STAR)"
        case .approach: "Instrument Approach"
        }
    }
}

/// ARINC 424-18 altitude constraint decoded from `FBCIFP01` procedure legs.
public enum CifpAltitudeConstraint: Equatable, Sendable {
    case none
    case at(feet: Int)
    case atOrAbove(feet: Int)
    case atOrBelow(feet: Int)
    case between(upperFeet: Int, lowerFeet: Int)

    public var conciseLabel: String {
        switch self {
        case .none:
            return ""
        case .at(let ft):
            return "@\(Self.formatAltitude(ft))"
        case .atOrAbove(let ft):
            return "+\(Self.formatAltitude(ft))"
        case .atOrBelow(let ft):
            return "-\(Self.formatAltitude(ft))"
        case .between(let hi, let lo):
            return "\(Self.formatAltitude(lo))-\(Self.formatAltitude(hi))"
        }
    }

    private static func formatAltitude(_ ft: Int) -> String {
        if ft >= 18_000 && ft % 100 == 0 {
            return "FL\(ft / 100)"
        }
        return "\(ft) FT"
    }
}

/// Single named transition or common core within a CIFP procedure (`Table 4`).
public struct CifpTransitionSummary: Equatable, Identifiable, Sendable {
    /// Transition identifier (`"PIYIN"`, `"RW22B"`, `"BIGGY"`, or `""` for common core / final).
    public let ident: String
    /// Phase (`0 = Runway`, `1 = CommonCore`, `2 = EnrouteOrFeeder`).
    public let phase: UInt8
    /// ARINC 424 route type byte.
    public let routeType: UInt8
    /// Number of legs in this transition.
    public let legCount: Int
    /// First leg index in `Table 5`.
    let firstLegIndex: Int

    public var id: String { "\(phase):\(ident.isEmpty ? "CORE" : ident)" }

    public var displayLabel: String {
        if ident.isEmpty {
            return "Final / Core"
        }
        return ident
    }
}

/// Decoded procedure leg from `Table 5` of `cifp_procedures.bin`.
public struct CifpLegSummary: Equatable, Sendable {
    public let fixIdent: String
    public let pathTerminator: String
    public let waypointKind: WaypointKind
    public let hasCoordinates: Bool
    public let latitudeDeg: Double
    public let longitudeDeg: Double
    public let altitudeConstraint: CifpAltitudeConstraint
    public let speedLimitKt: Int
    public let isMissedApproach: Bool
    public let isIaf: Bool
    public let isFaf: Bool
    public let isMapt: Bool

    public var isVectorOrHeadingLeg: Bool {
        ["VA", "VI", "VM", "VD", "VR", "FM"].contains(pathTerminator) || (!hasCoordinates && fixIdent.isEmpty)
    }

    public var mappedWaypointAltitudeConstraint: WaypointAltitudeConstraint {
        switch altitudeConstraint {
        case .none: .none
        case .at(let ft): .at(feet: ft)
        case .atOrAbove(let ft): .atOrAbove(feet: ft)
        case .atOrBelow(let ft): .atOrBelow(feet: ft)
        case .between(let hi, let lo): .between(lowerFeet: min(lo, hi), upperFeet: max(lo, hi))
        }
    }

    public var roleBadgeOnly: String {
        var parts: [String] = []
        if isIaf { parts.append("IAF") }
        if isFaf { parts.append("FAF") }
        if isMapt { parts.append("MAPt") }
        if isMissedApproach { parts.append("MISSED") }
        return parts.joined(separator: "·")
    }

    public var combinedConstraintLabel: String {
        var parts: [String] = []
        let alt = altitudeConstraint.conciseLabel
        if !alt.isEmpty {
            parts.append(alt)
        }
        if speedLimitKt > 0 {
            parts.append("\(speedLimitKt) KT")
        }
        if isIaf { parts.append("IAF") }
        if isFaf { parts.append("FAF") }
        if isMapt { parts.append("MAPt") }
        if isMissedApproach { parts.append("MISSED") }
        return parts.joined(separator: " · ")
    }
}

/// Airport terminal procedure (`SID`, `STAR`, or `IAP`) from `Table 3` of `cifp_procedures.bin`.
public struct CifpProcedureSummary: Equatable, Identifiable, Sendable {
    public let airportIdent: String
    public let procedureIdent: String
    public let kind: CifpProcedureKind
    public let routeType: UInt8
    public let humanTitle: String
    public let shortBadge: String
    public let associatedRunwayDesignator: String?
    public let transitions: [CifpTransitionSummary]

    public var id: String { "\(airportIdent):\(kind.rawValue):\(procedureIdent)" }

    public var runwayTransitions: [CifpTransitionSummary] {
        transitions.filter { $0.phase == 0 }
    }

    public var commonCoreTransition: CifpTransitionSummary? {
        transitions.first { $0.phase == 1 }
    }

    public var enrouteOrFeederTransitions: [CifpTransitionSummary] {
        transitions.filter { $0.phase == 2 }
    }

    /// Runway group heading (`"RWY 19"`, `"RWY 01"`, or `"Circling / Other"`) for procedure picker grouping.
    public var associatedRunwayLabel: String {
        if let rwy = associatedRunwayDesignator, !rwy.isEmpty {
            return "RWY \(rwy)"
        }
        return "Circling / Other"
    }
}

/// Enroute airway summary from `Table 1` & `Table 2` of `cifp_procedures.bin`.
public struct CifpAirwaySummary: Equatable, Sendable {
    public let routeIdent: String
    public let fixCount: Int
    let firstFixIndex: Int
}

/// Complete result of assembling a CIFP procedure (`SID`, `STAR`, or `Approach`) including VTF & partial departure metadata.
public struct CifpAssembledProcedure: Equatable, Sendable {
    public let waypoints: [FlightPlanWaypoint]
    public let previewLegs: [CifpLegSummary]
    public let hasVectorLegs: Bool
    public let isVectorsToFinal: Bool
    public let isPartial: Bool
    public let vtfFafIdent: String?
    public let vtfFafLatDeg: Double?
    public let vtfFafLonDeg: Double?
    public let vtfInboundCourseTrueDeg: Double?
}

/// Zero-copy Rust-backed `FBCIFP01` (`cifp_procedures.bin`) airway & terminal procedure reader.
public final class CifpProcedureDatabase: Sendable {
    public static let shared = CifpProcedureDatabase()

    public let loadedFilePath: String?
    public let airacCode: String
    public let airwayCount: Int
    public let procedureCount: Int

    private let handle: CifpDbHandle?

    public init(fileUrl: URL? = nil) {
        let resolvedUrl = fileUrl ?? Self.locateDefaultUrl()
        if let url = resolvedUrl,
           let dbHandle = CifpDbHandle(filePath: url.path),
           let meta = CifpRustBridge.metadata(handle: dbHandle) {
            self.loadedFilePath = url.path
            self.airacCode = meta.airacCode
            self.airwayCount = meta.airwayCount
            self.procedureCount = meta.procedureCount
            self.handle = dbHandle
            return
        }

        self.loadedFilePath = nil
        self.airacCode = ""
        self.airwayCount = 0
        self.procedureCount = 0
        self.handle = nil
    }

    public var isLoaded: Bool {
        handle != nil && (airwayCount > 0 || procedureCount > 0)
    }

    /// Returns the shared mapped instance when `packPath` matches, or maps the active cycle file at `packPath`.
    public static func reader(forPackPath packPath: String?) -> CifpProcedureDatabase {
        guard let path = packPath, !path.isEmpty else {
            return shared
        }
        if shared.loadedFilePath == path {
            return shared
        }
        return CifpProcedureDatabase(fileUrl: URL(fileURLWithPath: path))
    }

    private static func locateDefaultUrl() -> URL? {
        if let bundled = Bundle.main.url(forResource: "cifp_procedures", withExtension: "bin") {
            return bundled
        }
        let staged = AeroDataPackStore.repoStagedResourcesDirectory
            .appendingPathComponent("cifp_procedures.bin")
        if FileManager.default.fileExists(atPath: staged.path) {
            return staged
        }
        let flightbagDist = URL(
            fileURLWithPath: "/Users/fangluo/Flightbag/dist/cycles/2026-10-29/cifp_procedures.bin"
        )
        if FileManager.default.fileExists(atPath: flightbagDist.path) {
            return flightbagDist
        }
        return nil
    }

    // MARK: - Enroute Airway Lookup & Expansion (`SBJ V3 MXE` / `SBJ.V3.MXE`)

    /// Binary-searches `Table 1` (`airways`) for `rawRouteIdent` (`"V3"`, `"J60"`, `"Q75"`, `"T218"`).
    public func lookupAirway(_ rawRouteIdent: String) -> CifpAirwaySummary? {
        guard let handle,
              let dto = CifpRustBridge.lookupAirway(handle: handle, routeIdent: rawRouteIdent) else {
            return nil
        }
        return CifpAirwaySummary(
            routeIdent: dto.routeIdent,
            fixCount: dto.fixCount,
            firstFixIndex: dto.firstFixIndex
        )
    }

    /// Expands an airway segment from `entryIdent` to `exitIdent` (forward or reverse), enforcing ARINC 424
    /// airway segment continuity (`segment_break_after`).
    public func expandAirway(
        routeIdent: String,
        from entryIdent: String,
        to exitIdent: String,
        includeEntry: Bool = false
    ) -> [FlightPlanWaypoint]? {
        guard let handle else { return nil }
        return CifpRustBridge.expandAirway(
            handle: handle,
            routeIdent: routeIdent,
            entryIdent: entryIdent,
            exitIdent: exitIdent,
            includeEntry: includeEntry
        )
    }

    /// Exports CIFP enroute airways (`V` Victor, `T` RNAV Low, `J` Jet, `Q` RNAV High) overlapping
    /// `(minLat..maxLat, minLon..maxLon)` as GeoJSON `LineString` features for MapLibre rendering.
    public func airwaysGeoJson(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        includeLow: Bool,
        includeHigh: Bool
    ) -> String {
        guard let handle else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        return CifpRustBridge.airwaysGeoJson(
            handle: handle,
            minLat: minLat,
            minLon: minLon,
            maxLat: maxLat,
            maxLon: maxLon,
            includeLow: includeLow,
            includeHigh: includeHigh
        )
    }

    // MARK: - Airport Terminal Procedures (`SID` / `STAR` / `IAP`)

    /// Binary-searches `Table 3` (`procedures`) for all procedures at `rawAirportCode` (also checking `"K" + code` for 3-letter US IDs).
    public func procedures(
        forAirport rawAirportCode: String,
        kind filterKind: CifpProcedureKind? = nil
    ) -> [CifpProcedureSummary] {
        guard let handle else { return [] }
        return CifpRustBridge.procedures(handle: handle, airportCode: rawAirportCode, kind: filterKind)
    }

    /// Reads all decoded legs of a single `CifpTransitionSummary`.
    public func legs(for transition: CifpTransitionSummary) -> [CifpLegSummary] {
        guard let handle else { return [] }
        return CifpRustBridge.legs(
            handle: handle,
            firstLegIndex: transition.firstLegIndex,
            legCount: transition.legCount
        )
    }

    /// Assembles ordered ground-track `FlightPlanWaypoint`s, vector-leg diagnostics, VTF course geometry,
    /// and optional partial-departure slices for `procedure`.
    public func assembleProcedure(
        for procedure: CifpProcedureSummary,
        runwayTransitionIdent: String? = nil,
        enrouteOrFeederTransitionIdent: String? = nil,
        isVectorsToFinal: Bool = false,
        partialStartFixIdent: String? = nil,
        partialExitFixIdent: String? = nil,
        includeMissedApproach: Bool = false
    ) -> CifpAssembledProcedure {
        guard let handle else {
            return CifpAssembledProcedure(
                waypoints: [],
                previewLegs: [],
                hasVectorLegs: false,
                isVectorsToFinal: procedure.kind == .approach && isVectorsToFinal,
                isPartial: false,
                vtfFafIdent: nil,
                vtfFafLatDeg: nil,
                vtfFafLonDeg: nil,
                vtfInboundCourseTrueDeg: nil
            )
        }
        return CifpRustBridge.assembleProcedure(
            handle: handle,
            procedure: procedure,
            runwayTransitionIdent: runwayTransitionIdent,
            enrouteOrFeederTransitionIdent: enrouteOrFeederTransitionIdent,
            isVectorsToFinal: isVectorsToFinal,
            partialStartFixIdent: partialStartFixIdent,
            partialExitFixIdent: partialExitFixIdent,
            includeMissedApproach: includeMissedApproach
        )
    }

    /// Assembles ordered ground-track `FlightPlanWaypoint`s for `procedure` across optional runway & enroute/feeder
    /// transitions, deduplicating consecutive seam fixes while preserving altitude/role tags.
    public func assembleWaypoints(
        for procedure: CifpProcedureSummary,
        runwayTransitionIdent: String? = nil,
        enrouteOrFeederTransitionIdent: String? = nil,
        includeMissedApproach: Bool = false
    ) -> [FlightPlanWaypoint] {
        assembleProcedure(
            for: procedure,
            runwayTransitionIdent: runwayTransitionIdent,
            enrouteOrFeederTransitionIdent: enrouteOrFeederTransitionIdent,
            includeMissedApproach: includeMissedApproach
        ).waypoints
    }

    /// Parses CIFP / MEA altitude constraints (`"+11000 FT"`, `"@8000 FT"`, `"-10000 FT"`, `"6200 FT-10000 FT"`, `"FL180"`, `"MEA 9000 FT"`, `"7540"`) into `(minFt, maxFt)`.
    public static func parseAltitudeConstraintFeet(from tag: String) -> (minFt: Double?, maxFt: Double?) {
        FlightPlanRustBridge.parseAltitudeConstraintFeet(from: tag)
    }
}
