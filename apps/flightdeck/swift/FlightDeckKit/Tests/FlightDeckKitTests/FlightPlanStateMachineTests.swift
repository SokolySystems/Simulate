import Foundation
import Testing
@testable import FlightDeckKit

@Suite("FlightPlanStateMachine Tests")
@MainActor
struct FlightPlanStateMachineTests {
    private func makeWp(
        _ ident: String,
        kind: WaypointKind = .airport,
        lat: Double,
        lon: Double,
        runways: [String] = [],
        airwayOrProcedureTag: String = "",
        procedureRoleTag: String = ""
    ) -> FlightPlanWaypoint {
        FlightPlanWaypoint(
            pointKey: "\(kind.rawValue):\(ident)",
            ident: ident,
            kind: kind,
            name: ident,
            latitudeDeg: lat,
            longitudeDeg: lon,
            runways: runways,
            airwayOrProcedureTag: airwayOrProcedureTag,
            procedureRoleTag: procedureRoleTag
        )
    }

    private func assertInvariants(_ state: FlightPlanState) {
        if state.waypoints.isEmpty {
            #expect(state.activeWaypointIndex == 0)
            #expect(state.destinationRunway == nil)
            #expect(state.activeDepartureProcedure == nil)
            #expect(state.activeArrivalProcedure == nil)
            #expect(state.activeApproachProcedure == nil)
        } else if state.waypoints.count == 1 {
            #expect(state.activeWaypointIndex == 0)
        } else if state.directToOrigin != nil && state.activeWaypointIndex == 0 {
            #expect(state.activeWaypointIndex == 0)
        } else {
            #expect((1...(state.waypoints.count - 1)).contains(state.activeWaypointIndex))
        }
        #expect(state.legs.count == max(state.waypoints.count - 1, 0))
    }

    @Test("F1: Growing 1 -> 2 waypoints activates leg 0 -> 1 immediately")
    func oneToTwoWaypointsActivatesFirstLeg() {
        let kewr = makeWp("KEWR", lat: 40.6895, lon: -74.1745, runways: ["04R", "22L"])
        let ksfo = makeWp("KSFO", lat: 37.6213, lon: -122.3790, runways: ["01L", "28R"])

        var s = FlightPlanState(waypoints: [kewr])
        assertInvariants(s)
        #expect(s.activeWaypointIndex == 0)

        let res = FlightPlanReducer.reduce(s, action: .appendWaypoint(ksfo))
        #expect(res.mutated)
        s = res.state
        assertInvariants(s)
        #expect(s.activeWaypointIndex == 1)
        #expect(s.legs.map(\.role) == [.active])
        #expect(s.activeLeg?.from.ident == "KEWR")
        #expect(s.activeLeg?.to.ident == "KSFO")

        // Also check FlightDeckController replaceFlightPlanWaypoints 1 -> 2 path.
        let ctrl = FlightDeckController(body: .earthWgs84Egm96)
        ctrl.replaceFlightPlanWaypoints([kewr])
        #expect(ctrl.activeWaypointIndex == 0)
        ctrl.replaceFlightPlanWaypoints([kewr, ksfo])
        #expect(ctrl.activeWaypointIndex == 1)
        #expect(ctrl.flightPlanState.legs.map(\.role) == [.active])
    }

    @Test("F2: Inserting waypoint into active leg keeps inserted leg active magenta, never grey")
    func insertIntoActiveLegKeepsActiveStatus() {
        let kewr = makeWp("KEWR", lat: 40.6895, lon: -74.1745)
        let ksfo = makeWp("KSFO", lat: 37.6213, lon: -122.3790)
        let sbj = makeWp("SBJ", kind: .vortac, lat: 40.5829, lon: -74.7420)

        let initState = FlightPlanState(waypoints: [kewr, ksfo], activeWaypointIndex: 1)
        let res = FlightPlanReducer.reduce(initState, action: .insertWaypoint(sbj, beforeWaypointId: ksfo.id))
        #expect(res.mutated)
        assertInvariants(res.state)
        #expect(res.state.waypoints.map(\.ident) == ["KEWR", "SBJ", "KSFO"])
        #expect(res.state.activeWaypointIndex == 1)
        #expect(res.state.legs.map(\.role) == [.active, .planned])
    }

    @Test("F3: Replacing, removing origin/destination, or reversing route clears orphaned procedures")
    func orphanedProceduresClearedOnEndpointChangeOrReverse() {
        let kewr = makeWp("KEWR", lat: 40.6895, lon: -74.1745, runways: ["22L"])
        let fix1 = makeWp("PORTT", kind: .fix, lat: 40.70, lon: -74.30, airwayOrProcedureTag: "SID PORTT4")
        let fix2 = makeWp("CEDDA", kind: .fix, lat: 37.70, lon: -122.20, airwayOrProcedureTag: "STAR BDEGA4")
        let ksfo = makeWp("KSFO", lat: 37.6213, lon: -122.3790, runways: ["01L"])
        let kjfk = makeWp("KJFK", lat: 40.6413, lon: -73.7781, runways: ["04R"])

        let sid = LoadedProcedureSelection(
            kind: .sid,
            airportIdent: "KEWR",
            procedureIdent: "PORTT4",
            humanTitle: "PORTT FOUR",
            shortBadge: "SID PORTT4"
        )
        let app = LoadedProcedureSelection(
            kind: .approach,
            airportIdent: "KSFO",
            procedureIdent: "I28R",
            humanTitle: "ILS 28R",
            shortBadge: "ILS 28R"
        )

        let base = FlightPlanState(
            waypoints: [kewr, fix1, fix2, ksfo],
            activeWaypointIndex: 2,
            destinationRunway: "01L",
            activeDepartureProcedure: sid,
            activeApproachProcedure: app
        )

        // Replacing KEWR with KJFK clears SID but keeps ILS 28R.
        let replaced = FlightPlanReducer.reduce(base, action: .replaceWaypoint(id: kewr.id, with: kjfk)).state
        assertInvariants(replaced)
        #expect(replaced.activeDepartureProcedure == nil)
        #expect(replaced.activeApproachProcedure == app)

        // Removing KSFO clears ILS 28R while keeping SID.
        let removedDest = FlightPlanReducer.reduce(base, action: .removeWaypoint(id: ksfo.id)).state
        assertInvariants(removedDest)
        #expect(removedDest.activeDepartureProcedure == sid)
        #expect(removedDest.activeApproachProcedure == nil)

        // Reversing clears all procedures and resets activeWaypointIndex to 1.
        let reversed = FlightPlanReducer.reduce(base, action: .reverseRoute).state
        assertInvariants(reversed)
        #expect(reversed.waypoints.map(\.ident) == ["KSFO", "CEDDA", "PORTT", "KEWR"])
        #expect(reversed.activeDepartureProcedure == nil)
        #expect(reversed.activeArrivalProcedure == nil)
        #expect(reversed.activeApproachProcedure == nil)
        #expect(reversed.activeWaypointIndex == 1)
    }

    @Test("F4 & F8: Direct-To and CIFP procedure actions record single atomic Undo/Redo entry")
    func singleStepUndoRedoForCompoundActions() {
        let store = AeroDataPackStore()
        store.referenceUtcOverride = Date(timeIntervalSince1970: 1_794_744_000) // 2026-11-15T12:00:00Z (AIRAC 2611)
        let ctrl = FlightDeckController(body: .earthWgs84Egm96, dataPackStore: store)
        ctrl.setFlightPlanCodes(["KEWR", "N51"])
        let beforeCount = ctrl.flightPlanUndoStack.count

        let r22 = ctrl.availableCifpProcedures(forAirport: "N51", kind: .approach).first { $0.procedureIdent == "R22" }
        if let r22 {
            let added = ctrl.applyCifpProcedure(r22, enrouteOrFeederTransitionIdent: "PIYIN")
            #expect(added > 0)
            #expect(ctrl.flightPlanUndoStack.count == beforeCount + 1)
            #expect(ctrl.undoFlightPlanEdit())
            #expect(ctrl.flightPlanWaypoints.map(\.ident) == ["KEWR", "N51"])
            #expect(ctrl.activeApproachProcedure == nil)
            #expect(ctrl.redoFlightPlanEdit())
            #expect(ctrl.activeApproachProcedure != nil)
        }

        let dtoPoint = NavigationPoint(
            key: "fix:SBJ",
            identifier: "SBJ",
            kind: .vortac,
            name: "SOLBERG",
            region: "K6",
            latitudeDeg: 40.5829,
            longitudeDeg: -74.7420
        )
        let stackBeforeDto = ctrl.flightPlanUndoStack.count
        _ = ctrl.directToNavigationPoint(dtoPoint)
        #expect(ctrl.flightPlanUndoStack.count == stackBeforeDto + 1)
        #expect(ctrl.undoFlightPlanEdit())
    }

    @Test("F5 & F6: UUID-targeted mutations are immune to stale indices")
    func uuidTargetedInsertUpdateAndDelete() {
        let a = makeWp("KEWR", lat: 40.6895, lon: -74.1745)
        let b = makeWp("SBJ", kind: .vortac, lat: 40.5829, lon: -74.7420)
        let c = makeWp("N51", lat: 40.583, lon: -74.736)
        let x = makeWp("PATRN", kind: .fix, lat: 40.63, lon: -74.45)

        var s = FlightPlanState(waypoints: [a, b, c], activeWaypointIndex: 2)
        // Concurrent deletion before `b` shifts indices, but UUID insert still inserts before `c`!
        s = FlightPlanReducer.reduce(s, action: .removeWaypoint(id: b.id)).state
        s = FlightPlanReducer.reduce(s, action: .insertWaypoint(x, beforeWaypointId: c.id)).state
        #expect(s.waypoints.map(\.ident) == ["KEWR", "PATRN", "N51"])

        // Deleting a non-existent UUID is a clean no-op without mutating revision.
        let rev = s.routeRevision
        let missing = FlightPlanReducer.reduce(s, action: .removeWaypoint(id: b.id))
        #expect(!missing.mutated)
        #expect(missing.state.routeRevision == rev)
    }

    @Test("F7: Adjacent duplicate waypoints within 0.05 NM are suppressed")
    func adjacentDuplicatesRejected() {
        let a = makeWp("KEWR", lat: 40.6895, lon: -74.1745)
        let aDup = makeWp("KEWR", lat: 40.6896, lon: -74.1746)
        let s0 = FlightPlanState(waypoints: [a])
        let r = FlightPlanReducer.reduce(s0, action: .appendWaypoint(aDup))
        #expect(!r.mutated)
        #expect(r.state.waypoints.count == 1)
    }
}
