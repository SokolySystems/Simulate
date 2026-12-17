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

    @Test("KIL prefix near N51 ranks local KILMA (16 NM) and KILG (67 NM) ahead of distant KILE (1249 NM)")
    func kilPrefixNearN51RanksLocalFixesAheadOfDistantAirport() {
        let radius = 6_371_008.8
        let kilma = NavigationPoint(
            key: "fix:KILMA",
            identifier: "KILMA",
            kind: .fix,
            name: "KILMA",
            region: "NJ",
            latitudeDeg: 40.583,
            longitudeDeg: -74.517,
            elevationDatumM: 0.0
        )
        let kilg = NavigationPoint(
            key: "apt:KILG",
            identifier: "KILG",
            kind: .airport,
            name: "Wilmington Airport",
            region: "DE",
            latitudeDeg: 39.679,
            longitudeDeg: -75.607,
            elevationDatumM: 24.0
        )
        let kile = NavigationPoint(
            key: "apt:KILE",
            identifier: "KILE",
            kind: .airport,
            name: "Skylark Field",
            region: "TX",
            latitudeDeg: 31.086,
            longitudeDeg: -97.686,
            elevationDatumM: 258.0
        )
        let sorted = NavigationDatabaseIndex.sortSearchCandidates(
            [kile, kilg, kilma],
            query: "KIL",
            nearLatDeg: 40.583,
            nearLonDeg: -74.737,
            radiusMeters: radius
        )
        #expect(sorted.map(\.identifier) == ["KILMA", "KILG", "KILE"])
    }

    @Test("Multi-format coordinates and CommFrequencyItem/InspectedAirspace decode cleanly")
    func multiFormatCoordsAndCommsDecodeCleanly() throws {
        let comma = RouteAsciiInput.parseCoordinate("38.39, -119.55")
        #expect(comma != nil)
        #expect(abs((comma?.latitudeDeg ?? 0) - 38.39) < 0.001)
        #expect(abs((comma?.longitudeDeg ?? 0) - (-119.55)) < 0.001)

        let spacedDm = RouteAsciiInput.parseCoordinate("N38 23.4 W119 33.0")
        #expect(spacedDm != nil)
        #expect(abs((spacedDm?.latitudeDeg ?? 0) - 38.39) < 0.001)

        let dms = RouteAsciiInput.parseCoordinate("38°23'24\"N 119°33'00\"W")
        #expect(dms != nil)
        #expect(abs((dms?.latitudeDeg ?? 0) - 38.39) < 0.001)

        let json = """
        [{
          "airspace_key": "MOA_WALKER_LO",
          "ident": "WALKER LO*",
          "name": "WALKER LO* MOA",
          "class_code": "MOA",
          "local_type": "MOA",
          "lower_ft": 0,
          "upper_ft": 13499,
          "lower_datum": "sfc",
          "upper_datum": "msl",
          "altitude_summary": "Surface - 13,499' MSL",
          "agency": "OAKLAND ARTCC",
          "hours": "BY NOTAM",
          "is_enroute_blanket": false,
          "center_lat": 38.39,
          "center_lon": -119.55,
          "frequencies": [{
            "role": "CTR",
            "label": "Center",
            "freq_mhz": "125.75",
            "freq_khz": 125750,
            "callsign": "OAKLAND CENTER",
            "sector": "LOW",
            "hours": "24",
            "remark": ""
          }],
          "outline_geojson": "{\\"type\\":\\"FeatureCollection\\",\\"features\\":[]}"
        }]
        """
        let decoded = try JSONDecoder().decode([InspectedAirspace].self, from: Data(json.utf8))
        #expect(decoded.count == 1)
        #expect(decoded.first?.primaryFrequencyLabel == "125.75")
        #expect(decoded.first?.frequencies.first?.bucket == .enroute)
        #expect(decoded.first?.remarks == "")

        let withRemarksJson = """
        [{
          "airspace_key": "MMU D",
          "ident": "MMU",
          "name": "MORRISTOWN CLASS D",
          "class_code": "D",
          "local_type": "CLASS_D",
          "lower_ft": 0,
          "upper_ft": 1800,
          "lower_datum": "sfc",
          "upper_datum": "msl",
          "altitude_summary": "SFC - 1,799' MSL",
          "agency": "NEW YORK APCH",
          "hours": "NOTAM",
          "is_enroute_blanket": false,
          "center_lat": 40.78,
          "center_lon": -74.34,
          "frequencies": [],
          "remarks": "Excludes overlying NEW YORK CLASS B (14 CFR § 71.9); published ceiling 2,700' MSL.",
          "outline_geojson": "{\\"type\\":\\"FeatureCollection\\",\\"features\\":[]}"
        }]
        """
        let decodedRemarks = try JSONDecoder().decode([InspectedAirspace].self, from: Data(withRemarksJson.utf8))
        #expect(decodedRemarks.first?.remarks.contains("14 CFR § 71.9") == true)
        #expect(decodedRemarks.first?.cruiseTable == nil)

        let firJson = """
        [{
          "airspace_key": "ZNY FIR",
          "ident": "KZNY",
          "name": "NEW YORK FIR",
          "class_code": "FIR",
          "local_type": "ARTCC_FIR",
          "lower_ft": 0,
          "upper_ft": 17999,
          "lower_datum": "sfc",
          "upper_datum": "msl",
          "altitude_summary": "SFC - 17,999' MSL",
          "agency": "ZNY ARTCC",
          "hours": "H24",
          "is_enroute_blanket": false,
          "center_lat": 40.5,
          "center_lon": -74.2,
          "frequencies": [],
          "cruise_table": {
            "course_basis": "Magnetic Course (14 CFR § 91.159 / § 91.179)",
            "bands": [{
              "stratum": "VFR (> 3,000' AGL – 17,999' MSL)",
              "eastbound": "Odd + 500' (3,500' – 17,500')",
              "westbound": "Even + 500' (4,500' – 16,500')"
            }]
          },
          "outline_geojson": "{\\"type\\":\\"FeatureCollection\\",\\"features\\":[]}"
        }]
        """
        let decodedFir = try JSONDecoder().decode([InspectedAirspace].self, from: Data(firJson.utf8))
        #expect(decodedFir.first?.cruiseTable?.bands.count == 1)
    }
}
