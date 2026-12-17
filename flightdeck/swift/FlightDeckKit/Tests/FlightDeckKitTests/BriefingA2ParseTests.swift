import Foundation
import Testing
@testable import FlightDeckKit

/// design-briefing-map §7.1, step A2: numeric altitude, `uoa` merged with its AIRSPACE NOTAM,
/// passing information and effective time. Hand-written minimal NGB shapes (real Leidos
/// responses stay local).
@Suite("Briefing parse A2: altitude, UAS areas, passing, effective time")
struct BriefingA2ParseTests {
    private static let start = 1_796_063_100_000.0
    private static let end = 1_803_859_140_000.0
    private static let passEarly = 1_797_238_200_000.0
    private static let passLate = 1_797_238_500_000.0

    private static func sample() -> [String: Any] {
        [
            "ntmairspace": [
                "isEmpty": false,
                "notamSection": [[
                    "notamRecord": [[
                        "encodedText": "!TEB 11/133 KTEB AIRSPACE UAS WI AN AREA DEFINED AS 5NM RADIUS OF 404335N0741402W SFC-200FT AGL",
                        "notamKeyword": "AIRSPACE_NOTAM_KEYWORD",
                        "notamLocation": "KTEB",
                        "notamNumber": "11133",
                        "notamStartDate": start,
                        "notamEndDate": end,
                    ]],
                ]],
            ],
            "uoa": [
                "isEmpty": false,
                "uasOperatingAreaList": [
                    [
                        "altitudeRange": ["minimum": 0, "maximum": 200, "qualifier": "AGL"],
                        "geometry": ["center": ["latitude": 40.72639, "longitude": -74.23389], "radius": 9259.843],
                        "ngbSummarizationInformation": [
                            "startTime": start,
                            "endTime": end,
                            "passingInformation": [
                                "earliestPassingTime": passEarly,
                                "latestPassingTime": passLate,
                                "earliestPassingPosition": ["location": ["latitude": 40.7, "longitude": -74.166664]],
                                "latestPassingPosition": ["location": ["latitude": 40.666668, "longitude": -74.333336]],
                                "flightAffectedBySummary": "UOA active while flight estimated to traverse area (0850Z to 0855Z).",
                            ],
                        ],
                        "text": ["encodedText": "NOTAM UAS Operating Area TEB_11/133 DEFINED AS 5NM RADIUS OF 404335N0741402W SFC-860FT (SFC-200FT AGL)"],
                    ],
                    [
                        "altitudeRange": ["minimum": 0, "maximum": 400, "qualifier": "AGL"],
                        "geometry": ["center": ["latitude": 40.9, "longitude": -73.1], "radius": 925.98425],
                        "text": ["encodedText": "NOTAM UAS Operating Area ISP_12/039 DEFINED AS 0.5NM RADIUS OF X SFC-400FT AGL"],
                    ],
                ],
            ],
            "gicing": [[
                "airmets": [
                    "isEmpty": false,
                    "airmetList": [[
                        "altitudeRange": [
                            "conditionBase": ["encodedText": "050-090"],
                            "conditionTop": ["encodedText": "190"],
                        ],
                        "geometry": ["shape": [["point": [
                            ["latitude": 41, "longitude": -75], ["latitude": 41, "longitude": -73],
                            ["latitude": 40, "longitude": -73], ["latitude": 40, "longitude": -75],
                        ]]]],
                        "ngbSummarizationInformation": [
                            "startTime": start,
                            "endTime": end,
                            "passingInformation": ["earliestPassingTime": passEarly, "latestPassingTime": passLate],
                        ],
                        "text": ["encodedText": "MOD ICE BTN FRZLVL AND FL190. FRZLVL 050-090"],
                    ]],
                ],
            ]],
        ]
    }

    @Test("G-AIRMETs from two issuances of one product are both kept")
    func airmetIssuances() {
        func issuance(_ text: String) -> [String: Any] {
            ["airmets": ["isEmpty": false, "airmetList": [[
                "geometry": ["shape": [["point": [
                    ["latitude": 41, "longitude": -75], ["latitude": 41, "longitude": -73],
                    ["latitude": 40, "longitude": -73],
                ]]]],
                "text": ["encodedText": text],
            ]]]]
        }
        let items = LeidosNgbParser.parseAttentionItems(from: ["gicing": [issuance("MOD ICE A"), issuance("MOD ICE B")]])
            .filter { $0.category == .weatherAdvisory }
        #expect(items.count == 2)
        #expect(Set(items.map(\.id)).count == 2)
    }

    @Test("A UAS area and its AIRSPACE NOTAM are one item with the uoa geometry, altitude and passing")
    func uoaMerged() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample())
        let teb = items.filter { $0.id == "!TEB 11/133" }
        #expect(teb.count == 1)
        let item = try #require(teb.first)
        #expect(item.sections.contains("ntmairspace") && item.sections.contains("uoa"))
        #expect(item.encodedText.hasPrefix("!TEB 11/133"))
        #expect(item.altitude == BriefingAltitudeRange(lowerFt: 0, upperFt: 200, datum: .agl))
        #expect(item.altitudeLabel == "SFC–200 ft AGL")
        guard case let .circle(_, _, radiusNm) = item.geometry else {
            Issue.record("expected the uoa circle")
            return
        }
        #expect(abs(radiusNm - 5.0) < 0.01)
        #expect(item.passing?.earliest == Date(timeIntervalSince1970: Self.passEarly / 1000))
        #expect(item.passing?.summary?.contains("0850Z") == true)
        #expect(item.effective?.end == Date(timeIntervalSince1970: Self.end / 1000))
        #expect(item.severity == .caution)
    }

    @Test("A UAS area without a matching NOTAM is kept on its own")
    func uoaAlone() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample())
        let isp = try #require(items.first { $0.id == "!ISP 12/039" })
        #expect(isp.sections == ["uoa"])
        #expect(isp.altitude?.upperFt == 400)
        #expect(isp.notamKeyword == "AIRSPACE")
    }

    @Test("G-AIRMET bases in hundreds of feet, a freezing-level range, and FL above 18,000")
    func airmetAltitude() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample())
        let ice = try #require(items.first { $0.title.hasPrefix("G-AIRMET Icing") })
        #expect(ice.altitude == BriefingAltitudeRange(lowerFt: 5_000, upperFt: 19_000, datum: .msl, lowerUpperFt: 9_000))
        #expect(ice.altitudeLabel == "5,000 ft…9,000 ft–FL190")
        #expect(ice.passing != nil)
        #expect(ice.effective?.start != nil)
    }

    @Test("Altitude text that is not a number leaves the bound open via Rust parser")
    func unknownAltitudeText() {
        let parsed = LeidosNgbParser.parseAttentionItems(from: [
            "gicing": [[
                "airmets": [
                    "isEmpty": false,
                    "airmetList": [[
                        "altitudeRange": [
                            "conditionBase": ["encodedText": "FRZLVL"],
                            "conditionTop": ["encodedText": "300"],
                        ],
                        "geometry": ["shape": [["point": [
                            ["latitude": 41, "longitude": -75], ["latitude": 41, "longitude": -73],
                            ["latitude": 40, "longitude": -73],
                        ]]]],
                        "text": ["encodedText": "MOD ICE FRZLVL-FL300"],
                    ]],
                ],
            ]],
        ])
        let airmet = parsed.first { $0.category == .weatherAdvisory }
        #expect(airmet?.altitude?.lowerFt == nil)
        #expect(airmet?.altitude?.upperFt == 30_000)
        #expect(BriefingAltitudeRange(lowerFt: 30_000, upperFt: 42_000, datum: .msl).label == "FL300–FL420")
    }

    @Test("NOTAMs carry their effective window")
    func notamEffective() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample())
        let teb = try #require(items.first { $0.id == "!TEB 11/133" })
        let window = try #require(teb.effective)
        #expect(window.isActive(at: Date(timeIntervalSince1970: (Self.start + 1_000) / 1000)))
        #expect(!window.isActive(at: Date(timeIntervalSince1970: (Self.end + 1_000) / 1000)))
    }

    /// Real Leidos response, local only: `FLIGHTDECK_NGB_SAMPLE=/path/to/ngb.json swift test`.
    @Test("Real KEWR→N51 sample (local only)", .enabled(if: ProcessInfo.processInfo.environment["FLIGHTDECK_NGB_SAMPLE"] != nil))
    func realSample() throws {
        let path = try #require(ProcessInfo.processInfo.environment["FLIGHTDECK_NGB_SAMPLE"])
        let root = try #require(JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: path))) as? [String: Any])
        let ngb = (root["ngb"] as? [String: Any]) ?? root
        let items = LeidosNgbParser.parseAttentionItems(from: ngb)
        let uasAreas = items.filter { $0.sections.contains("uoa") }
        let merged = uasAreas.filter { $0.sections.count > 1 }
        let withAltitude = items.filter { $0.altitude != nil }
        let withPassing = items.filter { $0.passing != nil }
        let withEffective = items.filter { $0.effective != nil }
        print("[A2 real] items=\(items.count) uoa=\(uasAreas.count) merged=\(merged.count) altitude=\(withAltitude.count) passing=\(withPassing.count) effective=\(withEffective.count)")
        for item in uasAreas { print("[A2 real] \(item.id) \(item.altitudeLabel ?? "-") \(item.sections)") }
        for item in withAltitude where !item.sections.contains("uoa") { print("[A2 real] \(item.title) \(item.altitudeLabel ?? "-")") }
        #expect(uasAreas.count == 8)
        #expect(Set(items.map(\.id)).count == items.count)
    }
}

@Suite("Briefing SVS volumes")
struct BriefingVolumeTests {
    @Test("An unlimited TFR keeps its AGL floor and open top through Swift and the SVS bridge")
    func unlimitedRestriction() throws {
        let restriction: [String: Any] = [
            "notamRecord": ["altitudeRange": ["minimum": 1500, "maximum": "UNL", "qualifier": "AGL"]],
            "geometry": ["shape": [["center": ["latitude": 32.1, "longitude": -111.2], "radius": 5]]]
        ]
        let items = LeidosNgbParser.parseAttentionItems(from: [
            "tfr": ["temporaryFlightRestrictionList": [restriction]]
        ])
        let tfr = try #require(items.first { $0.category == .tfr })
        #expect(tfr.altitude?.upperReference == .unl)
        #expect(tfr.altitudeLabel == "1,500 ft AGL–UNL")
        #expect(tfr.altitude?.label == tfr.altitudeLabel)
        let geoJson = BriefingGeoJsonBuilder.buildGeoJson(
            items: [tfr], visibleGroups: Set(BriefingFilterGroup.allCases), selectedItemId: tfr.id
        )
        #expect(geoJson.contains("\"source_lower_datum\":\"agl\""))
        #expect(geoJson.contains("\"source_upper_datum\":\"unl\""))
        let paints = FlightDeckAeroStyleLayers.briefingVolumes().compactMap { $0["paint"] as? [String: Any] }
        #expect(paints.contains { $0["fill-extrusion-translucent-profile"] as? String == "fade-top" })
    }

    @Test("MSL zero, the surface, and a published flight level keep their original references")
    func references() throws {
        for (lower, upper, label) in [
            ("0", "60000", "0 ft MSL–60,000 ft MSL"),
            ("SFC", "FL600", "SFC–FL600"),
            ("FL050", "UNLTD", "FL050–UNL")
        ] {
            let range = ["minimum": lower, "maximum": upper, "qualifier": "MSL"]
            let items = LeidosNgbParser.parseAttentionItems(from: [
                "tfr": ["temporaryFlightRestrictionList": [["altitudeRange": range]]]
            ])
            let item = try #require(items.first)
            #expect(item.altitudeLabel == label)
            #expect(item.altitude?.label == label)
        }
    }

    @Test("UAS areas get an AGL volume in metres; G-AIRMETs stay flat")
    func volumes() throws {
        let uas = BriefingAttentionItem(
            id: "!TEB 11/133", category: .notam, severity: .caution, code: "TEB", title: "", summary: "",
            geometry: .circle(centerLatitudeDeg: 40.7, centerLongitudeDeg: -74.2, radiusNm: 5),
            notamKeyword: "AIRSPACE", sections: ["uoa"],
            altitude: BriefingAltitudeRange(lowerFt: 0, upperFt: 200, datum: .agl)
        )
        let ice = BriefingAttentionItem(
            id: "wx", category: .weatherAdvisory, severity: .caution, code: "GICING", title: "", summary: "",
            geometry: .polygon(ringLonLat: [[-75, 41], [-73, 41], [-73, 40], [-75, 41]]),
            altitude: BriefingAltitudeRange(lowerFt: 5_000, upperFt: 19_000, datum: .msl)
        )
        let json = BriefingGeoJsonBuilder.buildGeoJson(items: [uas, ice], visibleGroups: Set(BriefingFilterGroup.allCases))
        #expect(json.contains("\"volume\":true") && json.contains("\"datum\":\"agl\""))
        #expect(!json.contains("\"id\":\"wx\""))
    }
}

@Suite("Briefing passing segments")
struct BriefingPassingSegmentTests {
    @Test("The selected area emits its route segment; others do not")
    func segment() throws {
        let item = BriefingAttentionItem(
            id: "!TEB 11/133", category: .notam, severity: .caution, code: "TEB", title: "", summary: "",
            geometry: .circle(centerLatitudeDeg: 40.7, centerLongitudeDeg: -74.2, radiusNm: 5),
            notamKeyword: "AIRSPACE",
            passing: BriefingPassing(
                earliest: Date(timeIntervalSince1970: 0), latest: Date(timeIntervalSince1970: 300),
                earliestLatitudeDeg: 40.7, earliestLongitudeDeg: -74.17,
                latestLatitudeDeg: 40.67, latestLongitudeDeg: -74.33
            )
        )
        let none = BriefingGeoJsonBuilder.buildGeoJson(items: [item], visibleGroups: Set(BriefingFilterGroup.allCases))
        #expect(!none.contains("\"passing_segment\""))
        let json = BriefingGeoJsonBuilder.buildGeoJson(
            items: [item], visibleGroups: Set(BriefingFilterGroup.allCases), selectedItemId: item.id)
        #expect(json.contains("\"passing_segment\"") && json.contains("\"LineString\""))
    }
}
