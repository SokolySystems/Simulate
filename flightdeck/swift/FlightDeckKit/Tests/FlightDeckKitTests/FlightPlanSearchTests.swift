import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("Flight Plan Navigation Search Ranking")
struct FlightPlanSearchTests {
    @Test("Direct prefix KLNS beats distant IATA-only PALB when searching KLN near KBWI")
    func klnPrefixBeatsDistantIataAlias() {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.setFlightPlanCodes(["47N", "KBWI"])

        let stagedNasr = AeroDataPackStore.repoStagedResourcesDirectory
            .appendingPathComponent("nasr_waypoints.bin")
        if FileManager.default.fileExists(atPath: stagedNasr.path) {
            #expect(controller.syncedNavdataPackPath != nil)
        }
        let matches = controller.searchNavigationPoints("KLN", limit: 7)
        #expect(!matches.isEmpty)
        if controller.syncedNavdataPackPath != nil {
            #expect(matches.first?.identifier == "KLNS")
            if let palbIdx = matches.firstIndex(where: { $0.identifier == "PALB" }),
               let klnnIdx = matches.firstIndex(where: { $0.identifier == "KLNN" }) {
                #expect(klnnIdx < palbIdx)
            }

            let lnsMatches = controller.searchNavigationPoints("LNS", limit: 7)
            #expect(lnsMatches.first?.identifier == "KLNS")
        }

        let palbMatches = controller.searchNavigationPoints("PALB", limit: 7)
        #expect(palbMatches.first?.identifier == "PALB")

        let egllMatches = controller.searchNavigationPoints("EGLL", limit: 7)
        #expect(egllMatches.first?.identifier == "EGLL")
    }

    @Test("Shared candidate sorter keeps coordinate points and exact K-matches ahead of prefix and IATA aliases")
    func sortSearchCandidatesTierOrdering() {
        let radius = 6_371_008.8
        // Approximate KBWI (39.18, -76.67) reference.
        let palb = NavigationPoint(
            key: "apt:PALB",
            identifier: "PALB",
            kind: .airport,
            name: "Larsen Bay Airport · Larsen Bay",
            region: "AK",
            latitudeDeg: 57.535,
            longitudeDeg: -153.977,
            elevationDatumM: 26.0
        )
        let klns = NavigationPoint(
            key: "apt:KLNS",
            identifier: "KLNS",
            kind: .airport,
            name: "Lancaster Airport · Lancaster",
            region: "PA",
            latitudeDeg: 40.122,
            longitudeDeg: -76.294,
            elevationDatumM: 123.0
        )
        let klnn = NavigationPoint(
            key: "apt:KLNN",
            identifier: "KLNN",
            kind: .airport,
            name: "Lake County Executive Airport · Willoughby",
            region: "OH",
            latitudeDeg: 41.684,
            longitudeDeg: -81.390,
            elevationDatumM: 191.0
        )
        let sorted = NavigationDatabaseIndex.sortSearchCandidates(
            [palb, klnn, klns],
            query: "KLN",
            nearLatDeg: 39.175,
            nearLonDeg: -76.668,
            radiusMeters: radius
        )
        #expect(sorted.map(\.identifier) == ["KLNS", "KLNN", "PALB"])

        let coord = RouteAsciiInput.parseCoordinate("40.58/-74.70")
        #expect(coord != nil)
        if let coord {
            let withCoord = NavigationDatabaseIndex.sortSearchCandidates(
                [klns, coord],
                query: "40.58/-74.70",
                nearLatDeg: 39.175,
                nearLonDeg: -76.668,
                radiusMeters: radius
            )
            #expect(withCoord.first?.kind == .coordinate)
        }
    }
}
