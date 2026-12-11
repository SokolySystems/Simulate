import Foundation
import Testing
@testable import FlightDeckKit

@Suite("SVS terrain color ramp")
struct SvsTerrainColorRampTests {
    @Test("Stops remain strictly ascending and bounded across all modes and altitudes")
    func strictlyAscendingAcrossAltitudes() {
        let testAltitudesM: [Double] = [-80.0, 0.0, 5.0, 100.0, 300.0, 900.0, 2500.0, 6000.0, 12000.0]
        let modes: [SvsTerrainColorMode] = [.reliefTaws, .relativeTaws]

        for mode in modes {
            for altM in testAltitudesM {
                let groundOptions: [Double?] = [nil, altM - 2.0, altM - 500.0]
                for groundM in groundOptions {
                    let stops = SvsTerrainColorRamp.stops(
                        mode: mode,
                        ownshipAltitudeMslM: altM,
                        ownshipGroundElevationM: groundM
                    )
                    #expect(stops.count >= 2 && stops.count <= 64)
                    for idx in 1..<stops.count {
                        #expect(stops[idx].elevationM > stops[idx - 1].elevationM)
                    }
                    for stop in stops {
                        #expect(stop.hex.hasPrefix("#") && stop.hex.count == 7)
                    }
                }
            }
        }
    }

    @Test("Low-AGL ground inhibit prevents washing out runway elevation in TAWS amber/red")
    func groundInhibitKeepsRunwayGreen() {
        let inhibited = SvsTerrainColorRamp.isGroundInhibited(
            ownshipAltitudeMslM: 1.5,
            ownshipGroundElevationM: 0.0
        )
        #expect(inhibited)

        let stops = SvsTerrainColorRamp.stops(
            mode: .reliefTaws,
            ownshipAltitudeMslM: 1.5,
            ownshipGroundElevationM: 0.0
        )
        let firstRed = stops.first { $0.hex == "#dc2626" }
        let firstAmber = stops.first { $0.hex == "#d99b18" }
        #expect(firstAmber != nil && firstAmber!.elevationM > 45.0)
        #expect(firstRed != nil && firstRed!.elevationM > 120.0)
    }

    @Test("Airborne at 3,000 ft places TAWS caution near 2,000 ft and warning near 2,900 ft")
    func airborneTawsThresholds() throws {
        // 3,000 ft MSL == 914.4 m (quantized to 915.0 m).
        let altM = 914.4
        let groundM = 0.0
        #expect(!SvsTerrainColorRamp.isGroundInhibited(
            ownshipAltitudeMslM: altM,
            ownshipGroundElevationM: groundM
        ))

        for mode in [SvsTerrainColorMode.reliefTaws, SvsTerrainColorMode.relativeTaws] {
            let stops = SvsTerrainColorRamp.stops(
                mode: mode,
                ownshipAltitudeMslM: altM,
                ownshipGroundElevationM: groundM
            )
            let amber = try #require(stops.first { $0.hex == "#d99b18" })
            let red = try #require(stops.first { $0.hex == "#dc2626" })
            #expect(abs(amber.elevationM - (915.0 - SvsTerrainColorRamp.tawsCautionBelowM)) < 1.0)
            #expect(abs(red.elevationM - (915.0 - SvsTerrainColorRamp.tawsWarningBelowM)) < 1.0)
        }
    }

    @Test("JSON expression output serializes to valid MapLibre elevation interpolate expression")
    func jsonSerializationRoundTrip() throws {
        let jsonStr = SvsTerrainColorRamp.maplibreExpressionJson(
            mode: .reliefTaws,
            ownshipAltitudeMslM: 914.4,
            ownshipGroundElevationM: 0.0
        )
        let data = try #require(jsonStr.data(using: .utf8))
        let array = try #require(try JSONSerialization.jsonObject(with: data) as? [Any])
        #expect(array.count >= 7)
        #expect(array.count % 2 == 1)
        #expect(array[0] as? String == "interpolate")
        #expect(array[1] as? [String] == ["linear"])
        #expect(array[2] as? [String] == ["elevation"])
    }

    @Test("Building TAWS ramp stays strictly ascending and flags tall obstacles during ground inhibit")
    func buildingTawsRamps() throws {
        for altM in [-80.0, 0.0, 5.0, 100.0, 300.0, 914.4, 2500.0, 6000.0] {
            for groundM in [nil, altM - 2.0, altM - 500.0] as [Double?] {
                let stops = SvsTerrainColorRamp.buildingStops(
                    ownshipAltitudeMslM: altM,
                    ownshipGroundElevationM: groundM
                )
                #expect(stops.count >= 2 && stops.count <= 64)
                for idx in 1..<stops.count {
                    #expect(stops[idx].elevationM > stops[idx - 1].elevationM)
                }
            }
        }

        let airborneStops = SvsTerrainColorRamp.buildingStops(
            ownshipAltitudeMslM: 914.4,
            ownshipGroundElevationM: 0.0
        )
        let amber = try #require(airborneStops.first { $0.hex == "#d99b18" })
        let red = try #require(airborneStops.first { $0.hex == "#dc2626" })
        #expect(abs(amber.elevationM - (915.0 - SvsTerrainColorRamp.tawsCautionBelowM)) < 1.0)
        #expect(abs(red.elevationM - (915.0 - SvsTerrainColorRamp.tawsWarningBelowM)) < 1.0)

        let jsonStr = SvsTerrainColorRamp.buildingExpressionJson(
            ownshipAltitudeMslM: 914.4,
            ownshipGroundElevationM: 0.0
        )
        let data = try #require(jsonStr.data(using: .utf8))
        let array = try #require(try JSONSerialization.jsonObject(with: data) as? [Any])
        #expect(array[0] as? String == "interpolate")
        #expect(array[2] as? [String] == ["elevation"])
    }
}
