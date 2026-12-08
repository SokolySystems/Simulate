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
        var next = current
        let beforeCheck = current

        switch action {
        case let .setWaypoints(updated, explicitRunway, preferredActiveId, preferredActiveIndex, resetProcedures):
            if resetProcedures {
                next.activeDepartureProcedure = nil
                next.activeArrivalProcedure = nil
                next.activeApproachProcedure = nil
            }
            next.directToOrigin = nil
            next = applyReplacedWaypoints(
                next,
                oldWaypoints: current.waypoints,
                oldActiveIndex: current.activeWaypointIndex,
                updated: updated,
                explicitDestinationRunway: explicitRunway,
                preferredActiveId: preferredActiveId,
                preferredActiveIndex: preferredActiveIndex
            )

        case let .appendWaypoint(wp):
            if let last = current.waypoints.last,
               isDuplicateAdjacent(last, wp, radiusMeters: current.bodyRadiusMeters) {
                return (current, false)
            }
            var updated = current.waypoints
            updated.append(wp)
            // F1: growing `1 -> 2` waypoints must activate leg `0 -> 1` immediately.
            let preferredIndex: Int? = (current.waypoints.count <= 1 && updated.count >= 2) ? 1 : nil
            let preferredId: UUID? = (preferredIndex == nil && current.activeWaypointIndex < current.waypoints.count)
                ? current.waypoints[current.activeWaypointIndex].id
                : nil
            next.directToOrigin = nil
            next = applyReplacedWaypoints(
                next,
                oldWaypoints: current.waypoints,
                oldActiveIndex: current.activeWaypointIndex,
                updated: updated,
                explicitDestinationRunway: nil,
                preferredActiveId: preferredId,
                preferredActiveIndex: preferredIndex
            )

        case let .insertWaypoint(wp, beforeWaypointId):
            guard let targetIdx = current.waypoints.firstIndex(where: { $0.id == beforeWaypointId }) else {
                return (current, false)
            }
            next = insertAt(
                current,
                wp: wp,
                index: targetIdx
            )

        case let .insertWaypointAtIndex(wp, index):
            let clamped = min(max(index, 0), current.waypoints.count)
            next = insertAt(current, wp: wp, index: clamped)

        case let .replaceWaypoint(id, replacement):
            guard let idx = current.waypoints.firstIndex(where: { $0.id == id }) else {
                return (current, false)
            }
            var updated = current.waypoints
            let replacingOrigin = (idx == 0)
            let replacingDest = (idx == updated.count - 1)
            updated[idx] = replacement
            if replacingOrigin, next.activeDepartureProcedure?.airportIdent.uppercased() != replacement.ident.uppercased() {
                next.activeDepartureProcedure = nil
            }
            if replacingDest {
                let newDest = replacement.ident.uppercased()
                if next.activeArrivalProcedure?.airportIdent.uppercased() != newDest {
                    next.activeArrivalProcedure = nil
                }
                if next.activeApproachProcedure?.airportIdent.uppercased() != newDest {
                    next.activeApproachProcedure = nil
                }
            }
            next.directToOrigin = nil
            next = applyReplacedWaypoints(
                next,
                oldWaypoints: current.waypoints,
                oldActiveIndex: current.activeWaypointIndex,
                updated: updated,
                explicitDestinationRunway: nil,
                preferredActiveId: (current.activeWaypointIndex == idx) ? replacement.id : current.activeWaypoint?.id,
                preferredActiveIndex: nil
            )

        case let .updateWaypointMetadata(id, altConstraint, turnType, turnDir, customIdent, customKind):
            guard let idx = current.waypoints.firstIndex(where: { $0.id == id }) else {
                return (current, false)
            }
            var updated = current.waypoints
            updated[idx].altitudeConstraint = altConstraint
            updated[idx].turnType = turnType
            updated[idx].turnDirection = turnDir
            if !altConstraint.conciseLabel.isEmpty {
                updated[idx].altitudeConstraintTag = updated[idx].effectiveAltitudeDisplayTag
            } else if updated[idx].procedureRoleTag.isEmpty {
                updated[idx].altitudeConstraintTag = ""
            } else {
                updated[idx].altitudeConstraintTag = updated[idx].procedureRoleTag
            }
            if let rawId = customIdent,
               let clean = RouteAsciiInput.normalized(rawId)?.trimmingCharacters(in: .whitespaces),
               !clean.isEmpty {
                updated[idx].ident = String(clean.prefix(12))
            }
            if let customKind {
                updated[idx].kind = customKind
            }
            next.waypoints = updated

        case let .removeWaypoint(id):
            guard let idx = current.waypoints.firstIndex(where: { $0.id == id }) else {
                return (current, false)
            }
            next = removeAt(current, index: idx)

        case let .removeWaypointAtIndex(idx):
            guard idx >= 0, idx < current.waypoints.count else {
                return (current, false)
            }
            next = removeAt(current, index: idx)

        case .reverseRoute:
            guard current.waypoints.count >= 2 else { return (current, false) }
            // F3: reversing direction invalidates directional SID/STAR/Approach terminal procedures.
            next.activeDepartureProcedure = nil
            next.activeArrivalProcedure = nil
            next.activeApproachProcedure = nil
            next.directToOrigin = nil
            let reversed = Array(current.waypoints.reversed())
            next = applyReplacedWaypoints(
                next,
                oldWaypoints: current.waypoints,
                oldActiveIndex: current.activeWaypointIndex,
                updated: reversed,
                explicitDestinationRunway: nil,
                preferredActiveId: nil,
                preferredActiveIndex: reversed.count >= 2 ? 1 : 0
            )

        case let .activateLeg(toWaypointId):
            guard let idx = current.waypoints.firstIndex(where: { $0.id == toWaypointId }) else {
                return (current, false)
            }
            next.activeWaypointIndex = idx

        case let .activateLegAtIndex(index):
            guard index >= 0, index < current.waypoints.count else {
                return (current, false)
            }
            next.activeWaypointIndex = index

        case .advanceActiveWaypoint:
            guard current.waypoints.count >= 2,
                  current.activeWaypointIndex + 1 < current.waypoints.count else {
                return (current, false)
            }
            next.activeWaypointIndex = current.activeWaypointIndex + 1

        case let .directTo(wp, ownshipPosition):
            next = reduceDirectTo(current, target: wp, ownshipPosition: ownshipPosition)

        case let .applyProcedure(updatedWaypoints, selection, explicitRwy):
            switch selection.kind {
            case .sid: next.activeDepartureProcedure = selection
            case .star: next.activeArrivalProcedure = selection
            case .approach: next.activeApproachProcedure = selection
            }
            next.directToOrigin = nil
            next = applyReplacedWaypoints(
                next,
                oldWaypoints: current.waypoints,
                oldActiveIndex: current.activeWaypointIndex,
                updated: updatedWaypoints,
                explicitDestinationRunway: explicitRwy,
                preferredActiveId: current.activeWaypoint?.id,
                preferredActiveIndex: nil
            )

        case let .clearProcedure(kind):
            var updated = current.waypoints
            switch kind {
            case .sid:
                next.activeDepartureProcedure = nil
                updated.removeAll { $0.airwayOrProcedureTag.hasPrefix("SID ") }
            case .star:
                next.activeArrivalProcedure = nil
                updated.removeAll { $0.airwayOrProcedureTag.hasPrefix("STAR ") }
            case .approach:
                next.activeApproachProcedure = nil
                updated.removeAll {
                    $0.isMissedApproach || (
                        $0.pointKey.hasPrefix("cifp:")
                            && !$0.airwayOrProcedureTag.hasPrefix("SID ")
                            && !$0.airwayOrProcedureTag.hasPrefix("STAR ")
                    )
                }
            }
            next.directToOrigin = nil
            next = applyReplacedWaypoints(
                next,
                oldWaypoints: current.waypoints,
                oldActiveIndex: current.activeWaypointIndex,
                updated: updated,
                explicitDestinationRunway: nil,
                preferredActiveId: current.activeWaypoint?.id,
                preferredActiveIndex: nil
            )

        case let .selectDestinationRunway(rwy):
            next.destinationRunway = rwy

        case let .restoreSnapshot(snap):
            next.waypoints = snap.waypoints
            next.activeWaypointIndex = snap.activeWaypointIndex
            next.destinationRunway = snap.destinationRunway
            next.activeDepartureProcedure = snap.activeDepartureProcedure
            next.activeArrivalProcedure = snap.activeArrivalProcedure
            next.activeApproachProcedure = snap.activeApproachProcedure
            next.directToOrigin = nil

        case let .setBodyRadiusMeters(radius):
            next.bodyRadiusMeters = max(radius, 1_000.0)

        case .clearAll:
            next.waypoints = []
            next.activeWaypointIndex = 0
            next.destinationRunway = nil
            next.activeDepartureProcedure = nil
            next.activeArrivalProcedure = nil
            next.activeApproachProcedure = nil
            next.directToOrigin = nil
        }

        next = normalizedState(next)
        let structuralOrVisibleChanged =
            next.waypoints != beforeCheck.waypoints
            || next.activeWaypointIndex != beforeCheck.activeWaypointIndex
            || next.destinationRunway != beforeCheck.destinationRunway
            || next.activeDepartureProcedure != beforeCheck.activeDepartureProcedure
            || next.activeArrivalProcedure != beforeCheck.activeArrivalProcedure
            || next.activeApproachProcedure != beforeCheck.activeApproachProcedure
            || next.directToOrigin != beforeCheck.directToOrigin
        if structuralOrVisibleChanged {
            next.routeRevision = beforeCheck.routeRevision &+ 1
            return (next, true)
        }
        return (current, false)
    }

    private static func insertAt(
        _ current: FlightPlanState,
        wp: FlightPlanWaypoint,
        index clamped: Int
    ) -> FlightPlanState {
        // F7: Reject adjacent duplicate waypoint within 0.05 NM with identical ident.
        if clamped > 0, isDuplicateAdjacent(current.waypoints[clamped - 1], wp, radiusMeters: current.bodyRadiusMeters) {
            return current
        }
        if clamped < current.waypoints.count, isDuplicateAdjacent(wp, current.waypoints[clamped], radiusMeters: current.bodyRadiusMeters) {
            return current
        }
        var updated = current.waypoints
        updated.insert(wp, at: clamped)

        let preferredIndex: Int?
        let preferredId: UUID?
        if current.waypoints.count <= 1 && updated.count >= 2 {
            // F1: growing `0/1 -> 2` activates leg `0 -> 1`.
            preferredIndex = 1
            preferredId = nil
        } else if current.waypoints.count >= 2 && clamped == current.activeWaypointIndex {
            // F2: inserting into the active leg keeps the newly inserted point as `activeTo`
            // (`from -> inserted` stays magenta and never immediately turns grey).
            preferredIndex = clamped
            preferredId = nil
        } else {
            preferredIndex = nil
            preferredId = (current.activeWaypointIndex < current.waypoints.count)
                ? current.waypoints[current.activeWaypointIndex].id
                : nil
        }

        var next = current
        next.directToOrigin = nil
        return applyReplacedWaypoints(
            next,
            oldWaypoints: current.waypoints,
            oldActiveIndex: current.activeWaypointIndex,
            updated: updated,
            explicitDestinationRunway: nil,
            preferredActiveId: preferredId,
            preferredActiveIndex: preferredIndex
        )
    }

    private static func removeAt(_ current: FlightPlanState, index idx: Int) -> FlightPlanState {
        var next = current
        let removingOrigin = (idx == 0)
        let removingDest = (idx == current.waypoints.count - 1)
        var updated = current.waypoints
        updated.remove(at: idx)

        let newOriginIdent = updated.first?.ident.uppercased()
        if removingOrigin && newOriginIdent != next.activeDepartureProcedure?.airportIdent.uppercased() {
            next.activeDepartureProcedure = nil
        }
        let newDestIdent = updated.last?.ident.uppercased()
        if removingDest {
            if newDestIdent != next.activeArrivalProcedure?.airportIdent.uppercased() {
                next.activeArrivalProcedure = nil
            }
            if newDestIdent != next.activeApproachProcedure?.airportIdent.uppercased() {
                next.activeApproachProcedure = nil
            }
        }

        let newActiveIndex: Int
        if updated.count <= 1 {
            newActiveIndex = 0
        } else if idx < current.activeWaypointIndex {
            newActiveIndex = max(1, current.activeWaypointIndex - 1)
        } else {
            newActiveIndex = min(max(current.activeWaypointIndex, 1), updated.count - 1)
        }
        next.directToOrigin = nil
        return applyReplacedWaypoints(
            next,
            oldWaypoints: current.waypoints,
            oldActiveIndex: current.activeWaypointIndex,
            updated: updated,
            explicitDestinationRunway: nil,
            preferredActiveId: nil,
            preferredActiveIndex: newActiveIndex
        )
    }

    private static func reduceDirectTo(
        _ current: FlightPlanState,
        target: FlightPlanWaypoint,
        ownshipPosition: FlightPlanWaypoint?
    ) -> FlightPlanState {
        if let existingIdx = current.waypoints.firstIndex(where: {
            $0.ident == target.ident && abs($0.latitudeDeg - target.latitudeDeg) < 0.02
        }) {
            var next = current
            next.activeWaypointIndex = existingIdx
            next.directToOrigin = (existingIdx == 0) ? ownshipPosition : nil
            return next
        }

        var next = current
        var updated = current.waypoints
        if updated.isEmpty {
            if let ppos = ownshipPosition {
                updated = [ppos, target]
                next.activeWaypointIndex = 1
                next.directToOrigin = ppos
            } else {
                updated = [target]
                next.activeWaypointIndex = 0
                next.directToOrigin = nil
            }
        } else {
            let insertAt = min(max(current.activeWaypointIndex, 1), updated.count)
            updated.insert(target, at: insertAt)
            next.activeWaypointIndex = insertAt
            next.directToOrigin = nil
        }
        return applyReplacedWaypoints(
            next,
            oldWaypoints: current.waypoints,
            oldActiveIndex: current.activeWaypointIndex,
            updated: updated,
            explicitDestinationRunway: nil,
            preferredActiveId: nil,
            preferredActiveIndex: next.activeWaypointIndex
        )
    }

    private static func applyReplacedWaypoints(
        _ base: FlightPlanState,
        oldWaypoints: [FlightPlanWaypoint],
        oldActiveIndex: Int,
        updated: [FlightPlanWaypoint],
        explicitDestinationRunway: String?,
        preferredActiveId: UUID?,
        preferredActiveIndex: Int?
    ) -> FlightPlanState {
        var next = base
        next.waypoints = updated

        if updated.isEmpty {
            next.activeWaypointIndex = 0
            next.destinationRunway = nil
        } else if let idx = preferredActiveIndex {
            next.activeWaypointIndex = idx
        } else if oldWaypoints.count <= 1 && updated.count >= 2 {
            // F1: transitioning from `< 2` waypoints to `>= 2` waypoints always activates leg `0 -> 1`.
            next.activeWaypointIndex = 1
        } else if let prefId = preferredActiveId,
                  let preserved = updated.firstIndex(where: { $0.id == prefId }) {
            next.activeWaypointIndex = preserved
        } else if oldActiveIndex >= 0 && oldActiveIndex < oldWaypoints.count,
                  let preserved = updated.firstIndex(where: { $0.id == oldWaypoints[oldActiveIndex].id }) {
            next.activeWaypointIndex = preserved
        } else {
            next.activeWaypointIndex = updated.count >= 2 ? 1 : 0
        }

        // Clear orphaned terminal procedures whose airport was removed from the route.
        let airportIdents = Set(updated.filter { $0.kind == .airport }.map { $0.ident.uppercased() })
        if let dep = next.activeDepartureProcedure,
           !airportIdents.contains(dep.airportIdent.uppercased()) {
            next.activeDepartureProcedure = nil
        }
        if let arr = next.activeArrivalProcedure,
           !airportIdents.contains(arr.airportIdent.uppercased()) {
            next.activeArrivalProcedure = nil
        }
        if let app = next.activeApproachProcedure,
           !airportIdents.contains(app.airportIdent.uppercased()) {
            next.activeApproachProcedure = nil
        }

        let destAirport = updated.last(where: { $0.kind == .airport && !$0.runways.isEmpty })
        if let explicit = explicitDestinationRunway, !explicit.isEmpty {
            next.destinationRunway = explicit
        } else if let destRwys = destAirport?.runways {
            if let cur = next.destinationRunway, destRwys.contains(cur) {
                // Keep existing valid runway selection.
            } else {
                next.destinationRunway = destRwys.first
            }
        } else {
            next.destinationRunway = nil
        }

        return next
    }

    public static func normalizedState(_ raw: FlightPlanState) -> FlightPlanState {
        var s = raw
        if s.waypoints.isEmpty {
            s.activeWaypointIndex = 0
            s.destinationRunway = nil
            s.activeDepartureProcedure = nil
            s.activeArrivalProcedure = nil
            s.activeApproachProcedure = nil
            s.directToOrigin = nil
        } else if s.waypoints.count == 1 {
            s.activeWaypointIndex = 0
        } else if s.directToOrigin != nil && s.activeWaypointIndex == 0 {
            s.activeWaypointIndex = 0
        } else {
            s.activeWaypointIndex = min(max(s.activeWaypointIndex, 1), s.waypoints.count - 1)
        }
        return s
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
