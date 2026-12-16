import Foundation
import flightdeck_ffiFFI

/// Thin Swift-to-Rust C-ABI bridge delegating `FBCIFP01` archive loading, airway expansion,
/// GeoJSON export, terminal procedure queries/assembly, route dot-tokenization, and SID/STAR/IAP
/// splicing to `flightdeck-map::cifp`.
internal final class CifpDbHandle: @unchecked Sendable {
    let raw: OpaquePointer

    init?(filePath: String) {
        guard let ptr = filePath.withCString({ flightdeck_cifp_open_file($0) }) else {
            return nil
        }
        self.raw = ptr
    }

    init?(data: Data) {
        let ptr: OpaquePointer? = data.withUnsafeBytes { rawBuf in
            guard let base = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return nil }
            return flightdeck_cifp_open_bytes(base, data.count)
        }
        guard let valid = ptr else { return nil }
        self.raw = valid
    }

    deinit {
        flightdeck_cifp_free(raw)
    }
}

public enum CifpRustBridge {
    private static let encoder = JSONEncoder()
    private static let decoder = JSONDecoder()

    struct MetadataDto: Decodable {
        let airacCode: String
        let airwayCount: Int
        let airwayFixCount: Int
        let procedureCount: Int
        let transitionCount: Int
        let legCount: Int
    }

    struct AirwayDto: Decodable {
        let routeIdent: String
        let fixCount: Int
        let firstFixIndex: Int
    }

    struct TransitionDto: Decodable {
        let ident: String
        let phase: UInt8
        let routeType: UInt8
        let legCount: Int
        let firstLegIndex: Int
    }

    struct ProcedureDto: Decodable {
        let airportIdent: String
        let procedureIdent: String
        let kind: UInt8
        let routeType: UInt8
        let humanTitle: String
        let shortBadge: String
        let associatedRunwayDesignator: String?
        let transitions: [TransitionDto]
    }

    struct CifpAltConstraintDto: Decodable {
        let kind: String
        let feet: Int?
        let upperFeet: Int?
        let lowerFeet: Int?

        func toSwift() -> CifpAltitudeConstraint {
            switch kind {
            case "at": return .at(feet: feet ?? 0)
            case "atOrAbove": return .atOrAbove(feet: feet ?? 0)
            case "atOrBelow": return .atOrBelow(feet: feet ?? 0)
            case "between":
                return .between(upperFeet: upperFeet ?? 0, lowerFeet: lowerFeet ?? 0)
            default: return .none
            }
        }
    }

    struct LegDto: Decodable {
        let fixIdent: String
        let pathTerminator: String
        let waypointKind: String
        let hasCoordinates: Bool
        let latitudeDeg: Double
        let longitudeDeg: Double
        let altitudeConstraint: CifpAltConstraintDto
        let speedLimitKt: Int
        let isMissedApproach: Bool
        let isIaf: Bool
        let isFaf: Bool
        let isMapt: Bool

        func toSwift() -> CifpLegSummary {
            CifpLegSummary(
                fixIdent: fixIdent,
                pathTerminator: pathTerminator,
                waypointKind: Self.swiftKind(waypointKind),
                hasCoordinates: hasCoordinates,
                latitudeDeg: latitudeDeg,
                longitudeDeg: longitudeDeg,
                altitudeConstraint: altitudeConstraint.toSwift(),
                speedLimitKt: speedLimitKt,
                isMissedApproach: isMissedApproach,
                isIaf: isIaf,
                isFaf: isFaf,
                isMapt: isMapt
            )
        }

        private static func swiftKind(_ raw: String) -> WaypointKind {
            switch raw {
            case "airport": return .airport
            case "vortac": return .vortac
            case "vor_dme": return .vorDme
            case "vor": return .vor
            case "tacan": return .tacan
            case "ndb": return .ndb
            case "fix": return .fix
            case "vfr": return .vfrWaypoint
            case "site": return .planetarySite
            default: return .coordinate
            }
        }
    }

    private struct AssembleRequestDto: Encodable {
        let airportIdent: String
        let kind: UInt8
        let procedureIdent: String
        let runwayTransitionIdent: String?
        let enrouteOrFeederTransitionIdent: String?
        let isVectorsToFinal: Bool
        let partialStartFixIdent: String?
        let partialExitFixIdent: String?
        let includeMissedApproach: Bool
    }

    private struct AssembledDto: Decodable {
        let waypoints: [FlightPlanRustBridge.WireWaypoint]
        let previewLegs: [LegDto]
        let hasVectorLegs: Bool
        let isVectorsToFinal: Bool
        let isPartial: Bool
        let vtfFafIdent: String?
        let vtfFafLatDeg: Double?
        let vtfFafLonDeg: Double?
        let vtfInboundCourseTrueDeg: Double?
    }

    private struct SpliceRequestDto: Encodable {
        let currentWaypoints: [FlightPlanRustBridge.WireWaypoint]
        let kind: UInt8
        let airportIdent: String
        let shortBadge: String
        let associatedRunwayDesignator: String?
        let rawLegs: [FlightPlanRustBridge.WireWaypoint]
        let airportWaypoint: FlightPlanRustBridge.WireWaypoint?
    }

    private struct SpliceResultDto: Decodable {
        let waypoints: [FlightPlanRustBridge.WireWaypoint]
        let explicitRunway: String?
    }

    static func metadata(handle: CifpDbHandle) -> MetadataDto? {
        let data = takeBuffer(flightdeck_cifp_metadata_json(handle.raw))
        return try? decoder.decode(MetadataDto.self, from: data)
    }

    static func lookupAirway(handle: CifpDbHandle, routeIdent: String) -> AirwayDto? {
        let data = routeIdent.withCString { ptr in
            takeBuffer(flightdeck_cifp_lookup_airway_json(handle.raw, ptr))
        }
        return try? decoder.decode(AirwayDto.self, from: data)
    }

    static func expandAirway(
        handle: CifpDbHandle,
        routeIdent: String,
        entryIdent: String,
        exitIdent: String,
        includeEntry: Bool
    ) -> [FlightPlanWaypoint]? {
        let data = routeIdent.withCString { rPtr in
            entryIdent.withCString { fPtr in
                exitIdent.withCString { tPtr in
                    takeBuffer(
                        flightdeck_cifp_expand_airway_json(
                            handle.raw,
                            rPtr,
                            fPtr,
                            tPtr,
                            includeEntry
                        )
                    )
                }
            }
        }
        guard let wireList = try? decoder.decode([FlightPlanRustBridge.WireWaypoint].self, from: data) else {
            return nil
        }
        return wireList.map { $0.toSwift() }
    }

    static func airwaysGeoJson(
        handle: CifpDbHandle,
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        includeLow: Bool,
        includeHigh: Bool
    ) -> String {
        let data = takeBuffer(
            flightdeck_cifp_airways_geojson(
                handle.raw,
                minLat,
                minLon,
                maxLat,
                maxLon,
                includeLow,
                includeHigh
            )
        )
        return String(data: data, encoding: .utf8) ?? "{\"type\":\"FeatureCollection\",\"features\":[]}"
    }

    static func procedures(
        handle: CifpDbHandle,
        airportCode: String,
        kind filterKind: CifpProcedureKind?
    ) -> [CifpProcedureSummary] {
        let data = airportCode.withCString { ptr in
            takeBuffer(
                flightdeck_cifp_procedures_json(
                    handle.raw,
                    ptr,
                    filterKind != nil,
                    filterKind?.rawValue ?? 0
                )
            )
        }
        guard let decoded = try? decoder.decode([ProcedureDto].self, from: data) else {
            return []
        }
        return decoded.compactMap { dto in
            guard let kind = CifpProcedureKind(rawValue: dto.kind) else { return nil }
            let transitions = dto.transitions.map { tr in
                CifpTransitionSummary(
                    ident: tr.ident,
                    phase: tr.phase,
                    routeType: tr.routeType,
                    legCount: tr.legCount,
                    firstLegIndex: tr.firstLegIndex
                )
            }
            return CifpProcedureSummary(
                airportIdent: dto.airportIdent,
                procedureIdent: dto.procedureIdent,
                kind: kind,
                routeType: dto.routeType,
                humanTitle: dto.humanTitle,
                shortBadge: dto.shortBadge,
                associatedRunwayDesignator: dto.associatedRunwayDesignator,
                transitions: transitions
            )
        }
    }

    static func legs(
        handle: CifpDbHandle,
        firstLegIndex: Int,
        legCount: Int
    ) -> [CifpLegSummary] {
        guard firstLegIndex >= 0, legCount > 0 else { return [] }
        let data = takeBuffer(
            flightdeck_cifp_transition_legs_json(handle.raw, firstLegIndex, legCount)
        )
        guard let decoded = try? decoder.decode([LegDto].self, from: data) else {
            return []
        }
        return decoded.map { $0.toSwift() }
    }

    static func assembleProcedure(
        handle: CifpDbHandle,
        procedure: CifpProcedureSummary,
        runwayTransitionIdent: String?,
        enrouteOrFeederTransitionIdent: String?,
        isVectorsToFinal: Bool,
        partialStartFixIdent: String?,
        partialExitFixIdent: String?,
        includeMissedApproach: Bool
    ) -> CifpAssembledProcedure {
        let req = AssembleRequestDto(
            airportIdent: procedure.airportIdent,
            kind: procedure.kind.rawValue,
            procedureIdent: procedure.procedureIdent,
            runwayTransitionIdent: runwayTransitionIdent,
            enrouteOrFeederTransitionIdent: enrouteOrFeederTransitionIdent,
            isVectorsToFinal: isVectorsToFinal,
            partialStartFixIdent: partialStartFixIdent,
            partialExitFixIdent: partialExitFixIdent,
            includeMissedApproach: includeMissedApproach
        )
        guard let jsonStr = encodeUtf8(req) else {
            return emptyAssembled(procedure: procedure, isVtf: isVectorsToFinal)
        }
        let data = jsonStr.withCString { ptr in
            takeBuffer(flightdeck_cifp_assemble_procedure_json(handle.raw, ptr))
        }
        guard let dto = try? decoder.decode(AssembledDto.self, from: data) else {
            return emptyAssembled(procedure: procedure, isVtf: isVectorsToFinal)
        }
        return CifpAssembledProcedure(
            waypoints: dto.waypoints.map { $0.toSwift() },
            previewLegs: dto.previewLegs.map { $0.toSwift() },
            hasVectorLegs: dto.hasVectorLegs,
            isVectorsToFinal: dto.isVectorsToFinal,
            isPartial: dto.isPartial,
            vtfFafIdent: dto.vtfFafIdent,
            vtfFafLatDeg: dto.vtfFafLatDeg,
            vtfFafLonDeg: dto.vtfFafLonDeg,
            vtfInboundCourseTrueDeg: dto.vtfInboundCourseTrueDeg
        )
    }

    public static func tokenizeRouteTokens(_ rawTokens: [String]) -> [String] {
        guard let jsonStr = encodeUtf8(rawTokens) else { return [] }
        let data = jsonStr.withCString { ptr in
            takeBuffer(flightdeck_cifp_tokenize_route_json(ptr))
        }
        return (try? decoder.decode([String].self, from: data)) ?? []
    }

    public static func spliceProcedureWaypoints(
        currentWaypoints: [FlightPlanWaypoint],
        procedure: CifpProcedureSummary,
        rawLegs: [FlightPlanWaypoint],
        airportWaypoint: FlightPlanWaypoint?
    ) -> (waypoints: [FlightPlanWaypoint], explicitRunway: String?) {
        let req = SpliceRequestDto(
            currentWaypoints: currentWaypoints.map(FlightPlanRustBridge.WireWaypoint.init),
            kind: procedure.kind.rawValue,
            airportIdent: procedure.airportIdent,
            shortBadge: procedure.shortBadge,
            associatedRunwayDesignator: procedure.associatedRunwayDesignator,
            rawLegs: rawLegs.map(FlightPlanRustBridge.WireWaypoint.init),
            airportWaypoint: airportWaypoint.map(FlightPlanRustBridge.WireWaypoint.init)
        )
        guard let jsonStr = encodeUtf8(req) else { return (currentWaypoints, nil) }
        let data = jsonStr.withCString { ptr in
            takeBuffer(flightdeck_cifp_splice_procedure_json(ptr))
        }
        guard let res = try? decoder.decode(SpliceResultDto.self, from: data) else {
            return (currentWaypoints, nil)
        }
        return (res.waypoints.map { $0.toSwift() }, res.explicitRunway)
    }

    private static func emptyAssembled(
        procedure: CifpProcedureSummary,
        isVtf: Bool
    ) -> CifpAssembledProcedure {
        CifpAssembledProcedure(
            waypoints: [],
            previewLegs: [],
            hasVectorLegs: false,
            isVectorsToFinal: procedure.kind == .approach && isVtf,
            isPartial: false,
            vtfFafIdent: nil,
            vtfFafLatDeg: nil,
            vtfFafLonDeg: nil,
            vtfInboundCourseTrueDeg: nil
        )
    }

    private static func encodeUtf8<T: Encodable>(_ value: T) -> String? {
        guard let data = try? encoder.encode(value) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    private static func takeBuffer(_ buf: FlightDeckByteBuffer) -> Data {
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return Data() }
        return Data(bytes: ptr, count: buf.len)
    }
}
