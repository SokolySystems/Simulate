import Foundation

/// Semantic role of a leg connecting two consecutive waypoints in `FlightPlanState`.
public enum FlightPlanLegRole: String, Equatable, Sendable {
    /// Already sequenced past by the active leg.
    case past
    /// Currently active TO leg (`activeFrom -> activeTo`).
    case active
    /// Future enroute or terminal leg ahead of the active leg.
    case planned
    /// Missed-approach segment beyond the MAPt.
    case missedApproach
}

/// Semantic role of an individual waypoint in `FlightPlanState`.
public enum FlightPlanWaypointRole: String, Equatable, Sendable {
    case origin
    case activeFrom
    case activeTo
    case intermediate
    case destination
    case directToTarget
    case procedureFix
}

/// Derived, immutable flight-plan leg with stable UUID-derived identifier and great-circle metrics.
public struct FlightPlanLeg: Identifiable, Equatable, Sendable {
    public let id: String
    public let fromIndex: Int
    public let toIndex: Int
    public let from: FlightPlanWaypoint
    public let to: FlightPlanWaypoint
    public let role: FlightPlanLegRole
    public let distanceNm: Double
    public let bearingTrueDeg: Double
}

/// Single source of truth for flight-plan state, enforcing active-leg invariants and monotonic `routeRevision`.
public struct FlightPlanState: Equatable, Sendable {
    public var waypoints: [FlightPlanWaypoint]
    public var activeWaypointIndex: Int
    public var destinationRunway: String?
    public var activeDepartureProcedure: LoadedProcedureSelection?
    public var activeArrivalProcedure: LoadedProcedureSelection?
    public var activeApproachProcedure: LoadedProcedureSelection?
    public var directToOrigin: FlightPlanWaypoint?
    public var routeRevision: UInt64
    public var bodyRadiusMeters: Double

    public init(
        waypoints: [FlightPlanWaypoint] = [],
        activeWaypointIndex: Int = 0,
        destinationRunway: String? = nil,
        activeDepartureProcedure: LoadedProcedureSelection? = nil,
        activeArrivalProcedure: LoadedProcedureSelection? = nil,
        activeApproachProcedure: LoadedProcedureSelection? = nil,
        directToOrigin: FlightPlanWaypoint? = nil,
        routeRevision: UInt64 = 1,
        bodyRadiusMeters: Double = 6_371_008.8
    ) {
        self.waypoints = waypoints
        self.activeWaypointIndex = activeWaypointIndex
        self.destinationRunway = destinationRunway
        self.activeDepartureProcedure = activeDepartureProcedure
        self.activeArrivalProcedure = activeArrivalProcedure
        self.activeApproachProcedure = activeApproachProcedure
        self.directToOrigin = directToOrigin
        self.routeRevision = routeRevision
        self.bodyRadiusMeters = bodyRadiusMeters
        self = FlightPlanReducer.normalizedState(self)
    }

    internal init(
        uncheckedWaypoints: [FlightPlanWaypoint],
        activeWaypointIndex: Int,
        destinationRunway: String?,
        activeDepartureProcedure: LoadedProcedureSelection?,
        activeArrivalProcedure: LoadedProcedureSelection?,
        activeApproachProcedure: LoadedProcedureSelection?,
        directToOrigin: FlightPlanWaypoint?,
        routeRevision: UInt64,
        bodyRadiusMeters: Double
    ) {
        self.waypoints = uncheckedWaypoints
        self.activeWaypointIndex = activeWaypointIndex
        self.destinationRunway = destinationRunway
        self.activeDepartureProcedure = activeDepartureProcedure
        self.activeArrivalProcedure = activeArrivalProcedure
        self.activeApproachProcedure = activeApproachProcedure
        self.directToOrigin = directToOrigin
        self.routeRevision = routeRevision
        self.bodyRadiusMeters = bodyRadiusMeters
    }

    public var origin: FlightPlanWaypoint? { waypoints.first }
    public var destination: FlightPlanWaypoint? { waypoints.last }

    public var activeWaypoint: FlightPlanWaypoint? {
        guard !waypoints.isEmpty else { return nil }
        let idx = min(max(activeWaypointIndex, 0), waypoints.count - 1)
        return waypoints[idx]
    }

    /// Derived ordered legs from `waypoints`, classifying past, active, planned, and missed-approach segments.
    public var legs: [FlightPlanLeg] {
        guard waypoints.count >= 2 else { return [] }
        let activeIdx = min(max(activeWaypointIndex, 1), waypoints.count - 1)
        var out: [FlightPlanLeg] = []
        out.reserveCapacity(waypoints.count - 1)
        for toIdx in 1..<waypoints.count {
            let fromIdx = toIdx - 1
            let from = waypoints[fromIdx]
            let to = waypoints[toIdx]
            let isMissed = to.procedureRoleTag.uppercased().hasPrefix("MA")
                && !to.procedureRoleTag.uppercased().contains("MAPT")
            let role: FlightPlanLegRole
            if toIdx < activeIdx {
                role = .past
            } else if toIdx == activeIdx {
                role = .active
            } else if isMissed {
                role = .missedApproach
            } else {
                role = .planned
            }
            let metrics = RouteLegMetrics.between(
                lat1Deg: from.latitudeDeg,
                lon1Deg: from.longitudeDeg,
                lat2Deg: to.latitudeDeg,
                lon2Deg: to.longitudeDeg,
                radiusMeters: bodyRadiusMeters
            )
            out.append(FlightPlanLeg(
                id: "\(from.id.uuidString)->\(to.id.uuidString)",
                fromIndex: fromIdx,
                toIndex: toIdx,
                from: from,
                to: to,
                role: role,
                distanceNm: metrics.distanceNauticalMiles,
                bearingTrueDeg: metrics.initialBearingTrueDeg
            ))
        }
        return out
    }

    public var activeLeg: FlightPlanLeg? {
        legs.first { $0.role == .active }
    }

    public func waypointRole(at index: Int) -> FlightPlanWaypointRole {
        guard index >= 0, index < waypoints.count else { return .intermediate }
        if index == activeWaypointIndex {
            return directToOrigin != nil ? .directToTarget : .activeTo
        }
        if waypoints.count >= 2, index + 1 == activeWaypointIndex {
            return .activeFrom
        }
        if index == 0 {
            return .origin
        }
        if index == waypoints.count - 1 {
            return .destination
        }
        if !waypoints[index].airwayOrProcedureTag.isEmpty {
            return .procedureFix
        }
        return .intermediate
    }

    public func undoSnapshot() -> FlightPlanUndoSnapshot {
        FlightPlanUndoSnapshot(
            waypoints: waypoints,
            activeWaypointIndex: activeWaypointIndex,
            destinationRunway: destinationRunway,
            activeDepartureProcedure: activeDepartureProcedure,
            activeArrivalProcedure: activeArrivalProcedure,
            activeApproachProcedure: activeApproachProcedure
        )
    }
}

/// Atomic state-machine mutations for `FlightPlanState`.
public enum FlightPlanAction: Equatable, Sendable {
    case setWaypoints(
        [FlightPlanWaypoint],
        destinationRunway: String? = nil,
        preferredActiveId: UUID? = nil,
        preferredActiveIndex: Int? = nil,
        resetProcedures: Bool = false
    )
    case appendWaypoint(FlightPlanWaypoint)
    case insertWaypoint(FlightPlanWaypoint, beforeWaypointId: UUID)
    case insertWaypointAtIndex(FlightPlanWaypoint, index: Int)
    case replaceWaypoint(id: UUID, with: FlightPlanWaypoint)
    case updateWaypointMetadata(
        id: UUID,
        altitudeConstraint: WaypointAltitudeConstraint,
        turnType: WaypointTurnType,
        turnDirection: WaypointTurnDirection,
        customIdent: String? = nil,
        customKind: WaypointKind? = nil
    )
    case removeWaypoint(id: UUID)
    case removeWaypointAtIndex(Int)
    case reverseRoute
    case activateLeg(toWaypointId: UUID)
    case activateLegAtIndex(Int)
    case advanceActiveWaypoint
    case directTo(FlightPlanWaypoint, ownshipPosition: FlightPlanWaypoint?)
    case applyProcedure(
        waypoints: [FlightPlanWaypoint],
        selection: LoadedProcedureSelection,
        explicitDestinationRunway: String?
    )
    case clearProcedure(CifpProcedureKind)
    case selectDestinationRunway(String?)
    case restoreSnapshot(FlightPlanUndoSnapshot)
    case setBodyRadiusMeters(Double)
    case clearAll
}

/// Pure, deterministic reducer enforcing every Flight Plan invariant across mutations.
public enum FlightPlanReducer {
    private static let duplicateDistanceMeters: Double = 92.6 // ~0.05 NM

    public static func reduce(
        _ current: FlightPlanState,
        action: FlightPlanAction
    ) -> (state: FlightPlanState, mutated: Bool) {
        FlightPlanRustBridge.reduce(state: current, action: action)
    }

    public static func normalizedState(_ raw: FlightPlanState) -> FlightPlanState {
        FlightPlanRustBridge.normalizedState(raw)
    }

    public static func isDuplicateAdjacent(
        _ a: FlightPlanWaypoint,
        _ b: FlightPlanWaypoint,
        radiusMeters: Double
    ) -> Bool {
        guard a.ident.caseInsensitiveCompare(b.ident) == .orderedSame else {
            return false
        }
        let metrics = RouteLegMetrics.between(
            lat1Deg: a.latitudeDeg,
            lon1Deg: a.longitudeDeg,
            lat2Deg: b.latitudeDeg,
            lon2Deg: b.longitudeDeg,
            radiusMeters: radiusMeters
        )
        return metrics.distanceMeters <= duplicateDistanceMeters
    }
}
