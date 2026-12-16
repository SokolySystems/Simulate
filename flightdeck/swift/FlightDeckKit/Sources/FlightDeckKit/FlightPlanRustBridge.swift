import Foundation
import flightdeck_ffiFFI

/// Thin Swift-to-Rust C-ABI bridge delegating `FlightPlanReducer`, spherical leg metrics,
/// great-circle arc sampling, altitude constraint parsing, and route/corridor GeoJSON building
/// to `flightdeck-map::flight_plan` via `flightdeck_ffi`.
public enum FlightPlanRustBridge {
    private static let encoder = JSONEncoder()
    private static let decoder = JSONDecoder()

    // MARK: - Leg Metrics & Great-Circle Sampling

    public static func computeLegMetrics(
        fromLatDeg: Double,
        fromLonDeg: Double,
        toLatDeg: Double,
        toLonDeg: Double,
        radiusMeters: Double
    ) -> RouteLegMetrics {
        let raw = flightdeck_route_leg_metrics(
            fromLatDeg,
            fromLonDeg,
            toLatDeg,
            toLonDeg,
            radiusMeters
        )
        return RouteLegMetrics(
            distanceMeters: raw.distance_meters,
            initialBearingTrueDeg: raw.initial_bearing_true_deg
        )
    }

    public static func greatCircleSamples(
        fromLatDeg: Double,
        fromLonDeg: Double,
        toLatDeg: Double,
        toLonDeg: Double,
        radiusMeters: Double,
        stepNm: Double = 15.0,
        minSteps: Int = 1,
        maxSteps: Int = 128
    ) -> [(lat: Double, lon: Double)] {
        let data = takeBuffer(
            flightdeck_route_gc_samples_json(
                fromLatDeg,
                fromLonDeg,
                toLatDeg,
                toLonDeg,
                radiusMeters,
                stepNm,
                max(1, minSteps),
                max(1, maxSteps)
            )
        )
        guard let coords = try? decoder.decode([[Double]].self, from: data) else {
            return [(fromLatDeg, fromLonDeg), (toLatDeg, toLonDeg)]
        }
        let pairs: [(Double, Double)] = coords.compactMap { pair in
            guard pair.count == 2 else { return nil }
            return (pair[0], pair[1])
        }
        return pairs.isEmpty ? [(fromLatDeg, fromLonDeg), (toLatDeg, toLonDeg)] : pairs
    }

    // MARK: - Altitude Constraints

    private struct ConstraintEnvelope: Codable {
        let constraint: WireConstraint?
    }

    private struct FeetRangeEnvelope: Decodable {
        let minFt: Double?
        let maxFt: Double?
    }

    public static func parseAltitudeConstraint(_ raw: String) -> WaypointAltitudeConstraint? {
        let data = raw.withCString { cStr in
            takeBuffer(flightdeck_parse_altitude_constraint_json(cStr))
        }
        guard let env = try? decoder.decode(ConstraintEnvelope.self, from: data),
              let wire = env.constraint
        else {
            return nil
        }
        return wire.toSwift()
    }

    public static func parseAltitudeConstraintFeet(from tag: String) -> (minFt: Double?, maxFt: Double?) {
        let data = tag.withCString { cStr in
            takeBuffer(flightdeck_parse_altitude_constraint_feet_json(cStr))
        }
        guard let env = try? decoder.decode(FeetRangeEnvelope.self, from: data) else {
            return (nil, nil)
        }
        return (env.minFt, env.maxFt)
    }

    // MARK: - FlightPlanReducer & Normalization

    private struct ReduceResultDto: Decodable {
        let state: WireFlightPlanState
        let mutated: Bool
    }

    public static func reduce(
        state: FlightPlanState,
        action: FlightPlanAction
    ) -> (state: FlightPlanState, mutated: Bool) {
        let wireState = WireFlightPlanState(state)
        let wireAction = WireAction(action)
        guard let stateStr = encodeUtf8(wireState),
              let actionStr = encodeUtf8(wireAction)
        else {
            return (state, false)
        }
        let data = stateStr.withCString { sPtr in
            actionStr.withCString { aPtr in
                takeBuffer(flightdeck_flight_plan_reduce_json(sPtr, aPtr))
            }
        }
        guard let decoded = try? decoder.decode(ReduceResultDto.self, from: data) else {
            return (state, false)
        }
        return (decoded.state.toSwift(), decoded.mutated)
    }

    public static func normalizedState(_ state: FlightPlanState) -> FlightPlanState {
        let wireState = WireFlightPlanState(state)
        guard let stateStr = encodeUtf8(wireState) else { return state }
        let data = stateStr.withCString { sPtr in
            takeBuffer(flightdeck_flight_plan_normalize_json(sPtr))
        }
        guard let decoded = try? decoder.decode(WireFlightPlanState.self, from: data) else {
            return state
        }
        return decoded.toSwift()
    }

    // MARK: - RFC 7946 Route / Preview / 3D Corridor GeoJSON

    public struct CorridorGeoInput {
        public let airportElevFt: Double
        public let waypoints: [FlightPlanWaypoint]
        public let precisionGlideslope: Bool

        public init(
            airportElevFt: Double,
            waypoints: [FlightPlanWaypoint],
            precisionGlideslope: Bool
        ) {
            self.airportElevFt = airportElevFt
            self.waypoints = waypoints
            self.precisionGlideslope = precisionGlideslope
        }
    }

    private struct WireCorridorGeoInput: Encodable {
        let airportElevFt: Double
        let waypoints: [WireWaypoint]
        let precisionGlideslope: Bool
    }

    private struct WireGeoJsonInput: Encodable {
        let kmlCoords: [[Double]]
        let waypoints: [WireWaypoint]
        let activeWaypointIndex: Int
        let bodyRadiusMeters: Double
        let previewPrimary: [WireWaypoint]
        let previewMissed: [WireWaypoint]
        let previewPoints: [WireWaypoint]
        let corridor: WireCorridorGeoInput?
    }

    public static func buildFlightPlanGeoJson(
        kmlCoords: [[Double]],
        waypoints: [FlightPlanWaypoint],
        activeWaypointIndex: Int,
        bodyRadiusMeters: Double,
        previewPrimary: [FlightPlanWaypoint],
        previewMissed: [FlightPlanWaypoint],
        previewPoints: [FlightPlanWaypoint],
        corridor: CorridorGeoInput?
    ) -> String {
        let payload = WireGeoJsonInput(
            kmlCoords: kmlCoords,
            waypoints: waypoints.map(WireWaypoint.init),
            activeWaypointIndex: activeWaypointIndex,
            bodyRadiusMeters: bodyRadiusMeters,
            previewPrimary: previewPrimary.map(WireWaypoint.init),
            previewMissed: previewMissed.map(WireWaypoint.init),
            previewPoints: previewPoints.map(WireWaypoint.init),
            corridor: corridor.map {
                WireCorridorGeoInput(
                    airportElevFt: $0.airportElevFt,
                    waypoints: $0.waypoints.map(WireWaypoint.init),
                    precisionGlideslope: $0.precisionGlideslope
                )
            }
        )
        guard let jsonStr = encodeUtf8(payload) else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        let data = jsonStr.withCString { ptr in
            takeBuffer(flightdeck_flight_plan_geojson(ptr))
        }
        return String(data: data, encoding: .utf8) ?? "{\"type\":\"FeatureCollection\",\"features\":[]}"
    }

    // MARK: - Along-Track Terrain Samples & 2D Vertical Profile Snapshot

    private struct AlongTrackSamplesInputDto: Encodable {
        let waypoints: [WireWaypoint]
        let bodyRadiusMeters: Double
        let sampleCount: Int
    }

    private struct AlongTrackSampleDto: Decodable {
        let distanceNm: Double
        let latitudeDeg: Double
        let longitudeDeg: Double
    }

    private struct WireTerrainSample: Codable {
        let distanceNm: Double
        let elevationFt: Double
    }

    private struct VerticalProfileInputDto: Encodable {
        let title: String
        let airportElevFt: Double
        let waypoints: [WireWaypoint]
        let activeIdent: String?
        let bodyRadiusMeters: Double
        let ownshipLatDeg: Double?
        let ownshipLonDeg: Double?
        let ownshipAltitudeMslM: Double?
        let terrainSamples: [WireTerrainSample]
        let precisionGlideslope: Bool
        let isPreview: Bool
    }

    private struct VerticalProfileFixDto: Decodable {
        let id: String
        let ident: String
        let distanceNm: Double
        let latitudeDeg: Double
        let longitudeDeg: Double
        let minAltitudeFt: Double?
        let maxAltitudeFt: Double?
        let glidepathAltitudeFt: Double
        let stepdownAltitudeFt: Double
        let constraintLabel: String
        let isIaf: Bool
        let isFaf: Bool
        let isMapt: Bool
        let isMissed: Bool
        let isActive: Bool
    }

    private struct VerticalProfileSnapshotDto: Decodable {
        let title: String
        let totalDistanceNm: Double
        let minChartFt: Double
        let maxChartFt: Double
        let fixes: [VerticalProfileFixDto]
        let terrainSamples: [WireTerrainSample]
        let ownshipDistanceNm: Double?
        let ownshipAltitudeFt: Double?
        let vdpDistanceNm: Double?
        let decisionAltitudeFt: Double?
        let minimumDescentAltitudeFt: Double?
        let precisionGlideslope: Bool
        let isPreview: Bool
    }

    public static func alongTrackSampleCoordinates(
        waypoints: [FlightPlanWaypoint],
        bodyRadiusMeters: Double,
        sampleCount: Int
    ) -> [(distanceNm: Double, latitudeDeg: Double, longitudeDeg: Double)] {
        guard sampleCount >= 2, waypoints.count >= 2 else { return [] }
        let input = AlongTrackSamplesInputDto(
            waypoints: waypoints.map(WireWaypoint.init),
            bodyRadiusMeters: bodyRadiusMeters,
            sampleCount: sampleCount
        )
        guard let jsonStr = encodeUtf8(input) else { return [] }
        let data = jsonStr.withCString { ptr in
            takeBuffer(flightdeck_along_track_samples_json(ptr))
        }
        guard let rows = try? decoder.decode([AlongTrackSampleDto].self, from: data) else {
            return []
        }
        return rows.map { ($0.distanceNm, $0.latitudeDeg, $0.longitudeDeg) }
    }

    public static func buildVerticalProfileSnapshot(
        title: String,
        airportElevFt: Double,
        waypoints: [FlightPlanWaypoint],
        activeIdent: String?,
        bodyRadiusMeters: Double,
        ownship: OwnshipSnapshot?,
        terrainSamples: [VerticalProfileTerrainSample],
        guidanceMode: ApproachVerticalGuidanceMode,
        isPreview: Bool
    ) -> VerticalProfileSnapshot? {
        guard waypoints.count >= 2 else { return nil }
        let input = VerticalProfileInputDto(
            title: title,
            airportElevFt: airportElevFt,
            waypoints: waypoints.map(WireWaypoint.init),
            activeIdent: activeIdent,
            bodyRadiusMeters: bodyRadiusMeters,
            ownshipLatDeg: ownship?.latitudeDeg,
            ownshipLonDeg: ownship?.longitudeDeg,
            ownshipAltitudeMslM: ownship?.altitudeMslM,
            terrainSamples: terrainSamples.map {
                WireTerrainSample(distanceNm: $0.distanceNm, elevationFt: $0.elevationFt)
            },
            precisionGlideslope: guidanceMode == .precisionGlideslope,
            isPreview: isPreview
        )
        guard let jsonStr = encodeUtf8(input) else { return nil }
        let data = jsonStr.withCString { ptr in
            takeBuffer(flightdeck_build_vertical_profile_snapshot_json(ptr))
        }
        guard let dto = try? decoder.decode(VerticalProfileSnapshotDto.self, from: data) else {
            return nil
        }
        return VerticalProfileSnapshot(
            title: dto.title,
            totalDistanceNm: dto.totalDistanceNm,
            minChartFt: dto.minChartFt,
            maxChartFt: dto.maxChartFt,
            fixes: dto.fixes.map {
                VerticalProfileFixPoint(
                    id: $0.id,
                    ident: $0.ident,
                    distanceNm: $0.distanceNm,
                    latitudeDeg: $0.latitudeDeg,
                    longitudeDeg: $0.longitudeDeg,
                    minAltitudeFt: $0.minAltitudeFt,
                    maxAltitudeFt: $0.maxAltitudeFt,
                    glidepathAltitudeFt: $0.glidepathAltitudeFt,
                    stepdownAltitudeFt: $0.stepdownAltitudeFt,
                    constraintLabel: $0.constraintLabel,
                    isIaf: $0.isIaf,
                    isFaf: $0.isFaf,
                    isMapt: $0.isMapt,
                    isMissed: $0.isMissed,
                    isActive: $0.isActive
                )
            },
            terrainSamples: dto.terrainSamples.map {
                VerticalProfileTerrainSample(distanceNm: $0.distanceNm, elevationFt: $0.elevationFt)
            },
            ownshipDistanceNm: dto.ownshipDistanceNm,
            ownshipAltitudeFt: dto.ownshipAltitudeFt,
            vdpDistanceNm: dto.vdpDistanceNm,
            decisionAltitudeFt: dto.decisionAltitudeFt,
            minimumDescentAltitudeFt: dto.minimumDescentAltitudeFt,
            guidanceMode: dto.precisionGlideslope ? .precisionGlideslope : .nonPrecisionStepdown,
            isPreview: dto.isPreview
        )
    }

    // MARK: - Wire DTOs

    enum WireConstraint: Codable {
        case none
        case at(feet: Int)
        case atOrAbove(feet: Int)
        case atOrBelow(feet: Int)
        case between(lowerFeet: Int, upperFeet: Int)

        enum CodingKeys: String, CodingKey {
            case kind, feet, lowerFeet, upperFeet
        }

        init(_ c: WaypointAltitudeConstraint) {
            switch c {
            case .none: self = .none
            case let .at(feet): self = .at(feet: feet)
            case let .atOrAbove(feet): self = .atOrAbove(feet: feet)
            case let .atOrBelow(feet): self = .atOrBelow(feet: feet)
            case let .between(lo, hi): self = .between(lowerFeet: lo, upperFeet: hi)
            }
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            switch try c.decode(String.self, forKey: .kind) {
            case "at": self = .at(feet: try c.decode(Int.self, forKey: .feet))
            case "atOrAbove": self = .atOrAbove(feet: try c.decode(Int.self, forKey: .feet))
            case "atOrBelow": self = .atOrBelow(feet: try c.decode(Int.self, forKey: .feet))
            case "between":
                self = .between(
                    lowerFeet: try c.decode(Int.self, forKey: .lowerFeet),
                    upperFeet: try c.decode(Int.self, forKey: .upperFeet)
                )
            default: self = .none
            }
        }

        func encode(to encoder: Encoder) throws {
            var c = encoder.container(keyedBy: CodingKeys.self)
            switch self {
            case .none:
                try c.encode("none", forKey: .kind)
            case let .at(feet):
                try c.encode("at", forKey: .kind)
                try c.encode(feet, forKey: .feet)
            case let .atOrAbove(feet):
                try c.encode("atOrAbove", forKey: .kind)
                try c.encode(feet, forKey: .feet)
            case let .atOrBelow(feet):
                try c.encode("atOrBelow", forKey: .kind)
                try c.encode(feet, forKey: .feet)
            case let .between(lowerFeet, upperFeet):
                try c.encode("between", forKey: .kind)
                try c.encode(lowerFeet, forKey: .lowerFeet)
                try c.encode(upperFeet, forKey: .upperFeet)
            }
        }

        func toSwift() -> WaypointAltitudeConstraint {
            switch self {
            case .none: return .none
            case let .at(feet): return .at(feet: feet)
            case let .atOrAbove(feet): return .atOrAbove(feet: feet)
            case let .atOrBelow(feet): return .atOrBelow(feet: feet)
            case let .between(lo, hi): return .between(lowerFeet: lo, upperFeet: hi)
            }
        }
    }

    private struct WireProcedureSelection: Codable {
        let kind: UInt8
        let airportIdent: String
        let procedureIdent: String
        let humanTitle: String
        let shortBadge: String
        let runwayTransitionIdent: String?
        let enrouteOrFeederTransitionIdent: String?
        let isVectorsToFinal: Bool
        let partialStartFixIdent: String?
        let partialExitFixIdent: String?
        let includeMissedApproach: Bool
        let isPartial: Bool
        let hasVectorLegs: Bool
        let vtfFafIdent: String?
        let vtfFafLatDeg: Double?
        let vtfFafLonDeg: Double?
        let vtfInboundCourseTrueDeg: Double?

        init(_ s: LoadedProcedureSelection) {
            kind = s.kind.rawValue
            airportIdent = s.airportIdent
            procedureIdent = s.procedureIdent
            humanTitle = s.humanTitle
            shortBadge = s.shortBadge
            runwayTransitionIdent = s.runwayTransitionIdent
            enrouteOrFeederTransitionIdent = s.enrouteOrFeederTransitionIdent
            isVectorsToFinal = s.isVectorsToFinal
            partialStartFixIdent = s.partialStartFixIdent
            partialExitFixIdent = s.partialExitFixIdent
            includeMissedApproach = s.includeMissedApproach
            isPartial = s.isPartial
            hasVectorLegs = s.hasVectorLegs
            vtfFafIdent = s.vtfFafIdent
            vtfFafLatDeg = s.vtfFafLatDeg
            vtfFafLonDeg = s.vtfFafLonDeg
            vtfInboundCourseTrueDeg = s.vtfInboundCourseTrueDeg
        }

        func toSwift() -> LoadedProcedureSelection {
            LoadedProcedureSelection(
                kind: CifpProcedureKind(rawValue: kind) ?? .approach,
                airportIdent: airportIdent,
                procedureIdent: procedureIdent,
                humanTitle: humanTitle,
                shortBadge: shortBadge,
                runwayTransitionIdent: runwayTransitionIdent,
                enrouteOrFeederTransitionIdent: enrouteOrFeederTransitionIdent,
                isVectorsToFinal: isVectorsToFinal,
                partialStartFixIdent: partialStartFixIdent,
                partialExitFixIdent: partialExitFixIdent,
                includeMissedApproach: includeMissedApproach,
                isPartial: isPartial,
                hasVectorLegs: hasVectorLegs,
                vtfFafIdent: vtfFafIdent,
                vtfFafLatDeg: vtfFafLatDeg,
                vtfFafLonDeg: vtfFafLonDeg,
                vtfInboundCourseTrueDeg: vtfInboundCourseTrueDeg
            )
        }
    }

    struct WireWaypoint: Codable {
        let id: String
        let pointKey: String
        let ident: String
        let kind: String
        let name: String
        let region: String
        let latitudeDeg: Double
        let longitudeDeg: Double
        let altitudeDatumM: Double
        let runways: [String]
        let airwayOrProcedureTag: String
        let altitudeConstraintTag: String
        let altitudeConstraint: WireConstraint
        let turnType: String
        let turnDirection: String
        let procedureRoleTag: String
        let isMissedApproach: Bool

        init(_ wp: FlightPlanWaypoint) {
            id = wp.id.uuidString
            pointKey = wp.pointKey
            ident = wp.ident
            kind = Self.wireKind(wp.kind)
            name = wp.name
            region = wp.region
            latitudeDeg = wp.latitudeDeg
            longitudeDeg = wp.longitudeDeg
            altitudeDatumM = wp.altitudeDatumM
            runways = wp.runways
            airwayOrProcedureTag = wp.airwayOrProcedureTag
            altitudeConstraintTag = wp.altitudeConstraintTag
            altitudeConstraint = WireConstraint(wp.altitudeConstraint)
            turnType = wp.turnType.rawValue
            turnDirection = wp.turnDirection.rawValue
            procedureRoleTag = wp.procedureRoleTag
            isMissedApproach = wp.isMissedApproach
        }

        func toSwift() -> FlightPlanWaypoint {
            FlightPlanWaypoint(
                id: UUID(uuidString: id) ?? UUID(),
                pointKey: pointKey,
                ident: ident,
                kind: Self.swiftKind(kind),
                name: name,
                region: region,
                latitudeDeg: latitudeDeg,
                longitudeDeg: longitudeDeg,
                altitudeDatumM: altitudeDatumM,
                runways: runways,
                airwayOrProcedureTag: airwayOrProcedureTag,
                altitudeConstraintTag: altitudeConstraintTag,
                altitudeConstraint: altitudeConstraint.toSwift(),
                turnType: WaypointTurnType(rawValue: turnType) ?? .flyBy,
                turnDirection: WaypointTurnDirection(rawValue: turnDirection) ?? .auto,
                procedureRoleTag: procedureRoleTag,
                isMissedApproach: isMissedApproach
            )
        }

        static func wireKind(_ kind: WaypointKind) -> String {
            switch kind {
            case .airport: return "airport"
            case .vortac: return "vortac"
            case .vorDme: return "vor_dme"
            case .vor: return "vor"
            case .tacan: return "tacan"
            case .ndb: return "ndb"
            case .fix: return "fix"
            case .vfrWaypoint: return "vfr"
            case .coordinate: return "coordinate"
            case .planetarySite: return "site"
            }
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

    private struct WireUndoSnapshot: Encodable {
        let waypoints: [WireWaypoint]
        let activeWaypointIndex: Int
        let destinationRunway: String?
        let activeDepartureProcedure: WireProcedureSelection?
        let activeArrivalProcedure: WireProcedureSelection?
        let activeApproachProcedure: WireProcedureSelection?

        init(_ s: FlightPlanUndoSnapshot) {
            waypoints = s.waypoints.map(WireWaypoint.init)
            activeWaypointIndex = s.activeWaypointIndex
            destinationRunway = s.destinationRunway
            activeDepartureProcedure = s.activeDepartureProcedure.map(WireProcedureSelection.init)
            activeArrivalProcedure = s.activeArrivalProcedure.map(WireProcedureSelection.init)
            activeApproachProcedure = s.activeApproachProcedure.map(WireProcedureSelection.init)
        }
    }

    private struct WireFlightPlanState: Codable {
        let waypoints: [WireWaypoint]
        let activeWaypointIndex: Int
        let destinationRunway: String?
        let activeDepartureProcedure: WireProcedureSelection?
        let activeArrivalProcedure: WireProcedureSelection?
        let activeApproachProcedure: WireProcedureSelection?
        let directToOrigin: WireWaypoint?
        let routeRevision: UInt64
        let bodyRadiusMeters: Double

        init(_ s: FlightPlanState) {
            waypoints = s.waypoints.map(WireWaypoint.init)
            activeWaypointIndex = s.activeWaypointIndex
            destinationRunway = s.destinationRunway
            activeDepartureProcedure = s.activeDepartureProcedure.map(WireProcedureSelection.init)
            activeArrivalProcedure = s.activeArrivalProcedure.map(WireProcedureSelection.init)
            activeApproachProcedure = s.activeApproachProcedure.map(WireProcedureSelection.init)
            directToOrigin = s.directToOrigin.map(WireWaypoint.init)
            routeRevision = s.routeRevision
            bodyRadiusMeters = s.bodyRadiusMeters
        }

        func toSwift() -> FlightPlanState {
            FlightPlanState(
                uncheckedWaypoints: waypoints.map { $0.toSwift() },
                activeWaypointIndex: activeWaypointIndex,
                destinationRunway: destinationRunway,
                activeDepartureProcedure: activeDepartureProcedure?.toSwift(),
                activeArrivalProcedure: activeArrivalProcedure?.toSwift(),
                activeApproachProcedure: activeApproachProcedure?.toSwift(),
                directToOrigin: directToOrigin?.toSwift(),
                routeRevision: routeRevision,
                bodyRadiusMeters: bodyRadiusMeters
            )
        }
    }

    private struct WireAction: Encodable {
        let action: FlightPlanAction

        init(_ action: FlightPlanAction) {
            self.action = action
        }

        enum CodingKeys: String, CodingKey {
            case kind
            case waypoints, destinationRunway, preferredActiveId, preferredActiveIndex, resetProcedures
            case waypoint, beforeWaypointId, index
            case id, replacement
            case altitudeConstraint, turnType, turnDirection, customIdent, customKind
            case toWaypointId
            case target, ownshipPosition
            case selection, explicitDestinationRunway
            case procKind
            case runway
            case snapshot
            case radiusMeters
        }

        func encode(to encoder: Encoder) throws {
            var c = encoder.container(keyedBy: CodingKeys.self)
            switch action {
            case let .setWaypoints(wps, rwy, prefId, prefIdx, reset):
                try c.encode("setWaypoints", forKey: .kind)
                try c.encode(wps.map(WireWaypoint.init), forKey: .waypoints)
                try c.encodeIfPresent(rwy, forKey: .destinationRunway)
                try c.encodeIfPresent(prefId?.uuidString, forKey: .preferredActiveId)
                try c.encodeIfPresent(prefIdx, forKey: .preferredActiveIndex)
                try c.encode(reset, forKey: .resetProcedures)
            case let .appendWaypoint(wp):
                try c.encode("appendWaypoint", forKey: .kind)
                try c.encode(WireWaypoint(wp), forKey: .waypoint)
            case let .insertWaypoint(wp, beforeId):
                try c.encode("insertWaypoint", forKey: .kind)
                try c.encode(WireWaypoint(wp), forKey: .waypoint)
                try c.encode(beforeId.uuidString, forKey: .beforeWaypointId)
            case let .insertWaypointAtIndex(wp, index):
                try c.encode("insertWaypointAtIndex", forKey: .kind)
                try c.encode(WireWaypoint(wp), forKey: .waypoint)
                try c.encode(index, forKey: .index)
            case let .replaceWaypoint(id, replacement):
                try c.encode("replaceWaypoint", forKey: .kind)
                try c.encode(id.uuidString, forKey: .id)
                try c.encode(WireWaypoint(replacement), forKey: .replacement)
            case let .updateWaypointMetadata(id, alt, turn, dir, ident, kind):
                try c.encode("updateWaypointMetadata", forKey: .kind)
                try c.encode(id.uuidString, forKey: .id)
                try c.encode(WireConstraint(alt), forKey: .altitudeConstraint)
                try c.encode(turn.rawValue, forKey: .turnType)
                try c.encode(dir.rawValue, forKey: .turnDirection)
                try c.encodeIfPresent(ident, forKey: .customIdent)
                try c.encodeIfPresent(kind.map(WireWaypoint.wireKind), forKey: .customKind)
            case let .removeWaypoint(id):
                try c.encode("removeWaypoint", forKey: .kind)
                try c.encode(id.uuidString, forKey: .id)
            case let .removeWaypointAtIndex(index):
                try c.encode("removeWaypointAtIndex", forKey: .kind)
                try c.encode(index, forKey: .index)
            case .reverseRoute:
                try c.encode("reverseRoute", forKey: .kind)
            case let .activateLeg(id):
                try c.encode("activateLeg", forKey: .kind)
                try c.encode(id.uuidString, forKey: .toWaypointId)
            case let .activateLegAtIndex(index):
                try c.encode("activateLegAtIndex", forKey: .kind)
                try c.encode(index, forKey: .index)
            case .advanceActiveWaypoint:
                try c.encode("advanceActiveWaypoint", forKey: .kind)
            case let .directTo(target, ownship):
                try c.encode("directTo", forKey: .kind)
                try c.encode(WireWaypoint(target), forKey: .target)
                try c.encodeIfPresent(ownship.map(WireWaypoint.init), forKey: .ownshipPosition)
            case let .applyProcedure(wps, sel, rwy):
                try c.encode("applyProcedure", forKey: .kind)
                try c.encode(wps.map(WireWaypoint.init), forKey: .waypoints)
                try c.encode(WireProcedureSelection(sel), forKey: .selection)
                try c.encodeIfPresent(rwy, forKey: .explicitDestinationRunway)
            case let .clearProcedure(procKind):
                try c.encode("clearProcedure", forKey: .kind)
                try c.encode(procKind.rawValue, forKey: .procKind)
            case let .selectDestinationRunway(rwy):
                try c.encode("selectDestinationRunway", forKey: .kind)
                try c.encodeIfPresent(rwy, forKey: .runway)
            case let .restoreSnapshot(snap):
                try c.encode("restoreSnapshot", forKey: .kind)
                try c.encode(WireUndoSnapshot(snap), forKey: .snapshot)
            case let .setBodyRadiusMeters(radius):
                try c.encode("setBodyRadiusMeters", forKey: .kind)
                try c.encode(radius, forKey: .radiusMeters)
            case .clearAll:
                try c.encode("clearAll", forKey: .kind)
            }
        }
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
