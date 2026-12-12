import Foundation
import Testing
@testable import FlightDeckKit

@Suite("CompassHeading and Ownship Heading One-Lane Policy")
struct OwnshipHeadingPolicyTests {
    private static func makeOwnship(
        trueHeadingDeg: Double?,
        groundTrackTrueDeg: Double?,
        groundSpeedKt: Double? = 115.0
    ) -> OwnshipSnapshot {
        OwnshipSnapshot(
            gnssValid: true,
            groundVectorValid: groundTrackTrueDeg != nil,
            latitudeDeg: 40.583,
            longitudeDeg: -74.742,
            altitudeMslM: 750.0,
            pressureAltitudeFt: 2_450.0,
            groundSpeedKt: groundSpeedKt,
            verticalSpeedFpm: 0.0,
            trueHeadingDeg: trueHeadingDeg,
            groundTrackTrueDeg: groundTrackTrueDeg,
            pitchDeg: 1.5,
            rollDeg: 0.0,
            callsign: "N123SV"
        )
    }

    @Test("CompassHeading covers all 8 octants, wraparound, and spoken VoiceOver names")
    func compassCardinalAndSpokenHeadings() {
        let expectations: [(Double, String, String)] = [
            (0.0, "N", "north"),
            (359.0, "N", "north"),
            (-5.0, "N", "north"),
            (45.0, "NE", "north east"),
            (90.0, "E", "east"),
            (135.0, "SE", "south east"),
            (180.0, "S", "south"),
            (225.0, "SW", "south west"),
            (270.0, "W", "west"),
            (315.0, "NW", "north west"),
            (405.0, "NE", "north east"),
            (.nan, "N", "north"),
        ]
        for (deg, short, spoken) in expectations {
            #expect(CompassHeading.cardinal(deg) == short)
            #expect(CompassHeading.spokenHeading(deg) == spoken)
        }
    }

    @Test("Aircraft ownship mark strictly refuses tablet compass or course-over-ground substitution")
    func ownshipMarkOneLaneRule() {
        let withCourseOnly = Self.makeOwnship(trueHeadingDeg: nil, groundTrackTrueDeg: 245.0, groundSpeedKt: 110.0)
        // Aircraft position mark must stay withheld (`nil`) even when device compass & COG exist.
        #expect(
            OwnshipHeadingPolicy.headingForOwnshipMark(
                ownship: withCourseOnly,
                positionSource: .aircraft,
                deviceHeadingDeg: 120.0,
                deviceHeadingIsTrue: true
            ) == nil
        )

        // Device position mark accepts device compass (`deviceTrue` vs `deviceMagnetic`) and refuses COG.
        let devTrue = OwnshipHeadingPolicy.headingForOwnshipMark(
            ownship: withCourseOnly,
            positionSource: .device,
            deviceHeadingDeg: 120.0,
            deviceHeadingIsTrue: true
        )
        #expect(devTrue == OwnshipResolvedHeading(degrees: 120.0, source: .deviceTrue))

        let devMag = OwnshipHeadingPolicy.headingForOwnshipMark(
            ownship: withCourseOnly,
            positionSource: .device,
            deviceHeadingDeg: 132.0,
            deviceHeadingIsTrue: false
        )
        #expect(devMag == OwnshipResolvedHeading(degrees: 132.0, source: .deviceMagnetic))

        // Aircraft position mark accepts stated aircraft heading and ignores device compass.
        let withCrab = Self.makeOwnship(trueHeadingDeg: 258.0, groundTrackTrueDeg: 245.0)
        let aircraftMark = OwnshipHeadingPolicy.headingForOwnshipMark(
            ownship: withCrab,
            positionSource: .aircraft,
            deviceHeadingDeg: 12.0,
            deviceHeadingIsTrue: true
        )
        #expect(aircraftMark == OwnshipResolvedHeading(degrees: 258.0, source: .aircraft))
    }

    @Test("Map rotation follows aircraft heading -> device compass -> course over ground (>= 3 kt)")
    func mapRotationPrecedence() {
        let crab = Self.makeOwnship(trueHeadingDeg: 258.0, groundTrackTrueDeg: 245.0, groundSpeedKt: 110.0)
        #expect(
            OwnshipHeadingPolicy.headingForMapRotation(
                ownship: crab,
                deviceHeadingDeg: 10.0,
                deviceHeadingIsTrue: true
            ) == OwnshipResolvedHeading(degrees: 258.0, source: .aircraft)
        )

        let noAhrs = Self.makeOwnship(trueHeadingDeg: nil, groundTrackTrueDeg: 245.0, groundSpeedKt: 110.0)
        #expect(
            OwnshipHeadingPolicy.headingForMapRotation(
                ownship: noAhrs,
                deviceHeadingDeg: 35.0,
                deviceHeadingIsTrue: true
            ) == OwnshipResolvedHeading(degrees: 35.0, source: .deviceTrue)
        )

        #expect(
            OwnshipHeadingPolicy.headingForMapRotation(
                ownship: noAhrs,
                deviceHeadingDeg: nil,
                deviceHeadingIsTrue: true
            ) == OwnshipResolvedHeading(degrees: 245.0, source: .courseOverGround)
        )

        let slowNoHeading = Self.makeOwnship(trueHeadingDeg: nil, groundTrackTrueDeg: 245.0, groundSpeedKt: 1.5)
        #expect(
            OwnshipHeadingPolicy.headingForMapRotation(
                ownship: slowNoHeading,
                deviceHeadingDeg: nil,
                deviceHeadingIsTrue: true
            ) == nil
        )
    }

    @Test("ownshipOverlayGeoJson omits heading_deg when withheld while preserving COG ground-track vector")
    @MainActor
    func overlayGeoJsonWithholdsHeadingWithoutAircraftAttitude() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.sourceMode = .gdl90LiveUdp
        // External GNSS without XATT attitude and below 18 kt kinematic synthesis threshold (11.6 kt >= 5 kt vector threshold).
        _ = controller.ingestXPlaneUdpBytes(Data("XGPSMSFS,-74.742,40.583,750.0,245.0,6.0".utf8), nowMs: 1_000)
        _ = controller.stepFrame(nowMs: 1_100)

        let geoJson = controller.ownshipOverlayGeoJson(is3DPerspective: false)
        let data = try #require(geoJson.data(using: .utf8))
        let obj = try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
        let features = try #require(obj["features"] as? [[String: Any]])
        let ownFeature = try #require(features.first { ($0["properties"] as? [String: Any])?["kind"] as? String == "ownship_2d" })
        let vecFeature = features.first { ($0["properties"] as? [String: Any])?["kind"] as? String == "ownship_vector" }
        let props = try #require(ownFeature["properties"] as? [String: Any])

        #expect(vecFeature != nil)
        #expect(props["heading_valid"] as? Bool == false)
        #expect(props["heading_deg"] == nil)
    }
}
