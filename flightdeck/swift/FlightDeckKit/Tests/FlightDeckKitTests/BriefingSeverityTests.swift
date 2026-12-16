import Foundation
import Testing
@testable import FlightDeckKit

/// design-briefing-map §5.7 / §7.1 (step A1). Hand-written minimal NGB samples shaped like the
/// real Leidos response; no Leidos data is checked in.
@Suite("Briefing NOTAM classification (design-briefing-map §5.7)")
struct BriefingSeverityTests {
    private static func notam(
        _ encoded: String,
        location: String,
        number: String,
        keyword: String? = nil,
        lat: Double? = nil
    ) -> [String: Any] {
        var rec: [String: Any] = [
            "encodedText": encoded,
            "notamTextPlainText": encoded,
            "notamLocation": location,
            "notamNumber": number,
        ]
        if let keyword { rec["notamKeyword"] = "\(keyword)_NOTAM_KEYWORD" }
        if let lat { rec["geometry"] = ["location": ["latitude": lat, "longitude": -74.0]] }
        return rec
    }

    private static let context = NgbParseContext(keyAirports: ["KEWR", "N51"], flightRules: .vfr)

    private static func sample() -> [String: Any] {
        let ppr = notam("!EWR 12/069 KEWR AD AP CLSD TO NON SKED TRANSIENT GA ACFT EXC 24HR PPR",
                        location: "KEWR", number: "12069", keyword: "AD", lat: 40.69)
        return [
            "ddntm": [
                "isEmpty": false,
                "closedUnsafeNotam": [
                    ["location": "KEWR", "locationType": "Departure", "notamRecord": [ppr]],
                    ["location": "N51", "locationType": "Destination", "isEmpty": true, "notamRecord": []],
                ],
            ],
            "ntmdep": [
                "isEmpty": false,
                "notamSection": [
                    ["sectionHeading": "Aerodrome", "notamRecord": [ppr]],
                    ["sectionHeading": "Runway", "notamRecord": [
                        notam("!EWR 12/118 KEWR RWY 04R HLDG PSN SIGN S SIDE LGT U/S",
                              location: "KEWR", number: "12118", keyword: "RWY", lat: 40.69),
                        notam("!EWR 12/120 KEWR RWY 11/29 CLSD", location: "KEWR", number: "12120",
                              keyword: "RWY", lat: 40.69),
                    ]],
                    ["sectionHeading": "Service", "notamRecord": [
                        notam("!EWR 12/068 EWR SVC FUEL 100LL NOT AVBL", location: "EWR",
                              number: "12068", keyword: "SVC", lat: 40.69),
                    ]],
                    ["sectionHeading": "FDC", "notamRecord": [
                        notam("!FDC 6/6175 KEWR IAP NEWARK LIBERTY INTL, NEWARK, NJ. ILS RWY 22L",
                              location: "KEWR", number: "6175", lat: 40.69),
                    ]],
                    ["sectionHeading": "Obstruction within 10 nm", "notamRecord": [
                        notam("!EWR 11/301 EWR OBST CRANE 250FT AGL", location: "EWR", number: "11301",
                              keyword: "OBST", lat: 40.70),
                    ]],
                ],
            ],
            // Not in the parser's old section list: must still be read.
            "ntmobst": [
                "isEmpty": false,
                "obstructionNotamGroup": [
                    ["sectionHeading": "Location within route corridor:", "obstructionGroupNotams": [
                        notam("!TEB 12/010 TEB OBST TOWER 400FT AGL", location: "TEB", number: "12010",
                              keyword: "OBST", lat: 40.85),
                    ]],
                ],
            ],
            "ntmintl": [
                "isEmpty": false,
                "internationalNotam": [
                    ["location": "Enroute", "notamRecord": [
                        notam("!KZNY 12/001 ZNY ADIZ PROCEDURES", location: "KZNY", number: "12001"),
                    ]],
                ],
            ],
            "ntmrwytwyapronadfdc": [
                "isEmpty": false,
                "rwyTwyApronAdFdcNotam": [
                    notam("!TEB 12/054 KTEB RWY 06/24 CLSD", location: "KTEB", number: "12054",
                          keyword: "RWY", lat: 40.85),
                ],
            ],
            "ntmairspace": [
                "isEmpty": false,
                "airspaceNotam": [
                    notam("!TEB 08/090 TEB AIRSPACE UAS WI AN AREA", location: "TEB", number: "08090",
                          keyword: "AIRSPACE"),
                ],
            ],
            "ntmnav": [
                "isEmpty": false,
                "navigationNotam": [
                    notam("!SBJ 12/002 SBJ NAV VOR U/S", location: "SBJ", number: "12002", keyword: "NAV",
                          lat: 40.58),
                ],
            ],
            "ntmaltn1": ["isEmpty": true, "notamSection": []],
            "notices": ["notABriefingDisclaimerMessage": "THIS IS NOT CONSIDERED A BRIEFING"],
        ]
    }

    private static func item(_ items: [BriefingAttentionItem], _ id: String) throws -> BriefingAttentionItem {
        try #require(items.first { $0.id == id }, "missing \(id)")
    }

    @Test("Closed/unsafe comes only from ddntm; a CLSD runway elsewhere is not 'closed'")
    func closedOnlyFromDdntm() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample(), context: Self.context)
        let closed = items.filter { $0.category == .closedUnsafeNotam }
        #expect(closed.map(\.id) == ["!EWR 12/069"])
        #expect(closed.first?.severity == .warning)
        #expect(try Self.item(items, "!TEB 12/054").category == .notam)
    }

    @Test("A NOTAM listed in ddntm and ntmdep is one item that remembers both sections")
    func multiSectionNotamIsOneItem() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample(), context: Self.context)
        #expect(items.filter { $0.id == "!EWR 12/069" }.count == 1)
        #expect(try Self.item(items, "!EWR 12/069").sections == ["ddntm", "ntmdep"])
    }

    @Test("Every ntm* section is read, including ones the old parser skipped")
    func allNtmSectionsTraversed() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample(), context: Self.context)
        #expect(try Self.item(items, "!TEB 12/010").sections == ["ntmobst"])
        #expect(try Self.item(items, "!KZNY 12/001").sections == ["ntmintl"])
    }

    @Test("§5.7 per-record grading at key airports")
    func perRecordGrading() throws {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample(), context: Self.context)
        #expect(try Self.item(items, "!EWR 12/120").severity == .caution)   // key airport RWY CLSD
        #expect(try Self.item(items, "!EWR 12/118").severity == .advisory)  // sign light U/S
        #expect(try Self.item(items, "!EWR 12/068").severity == .caution)   // fuel not available
        #expect(try Self.item(items, "!FDC 6/6175").severity == .advisory)  // IAP, VFR flight
        #expect(try Self.item(items, "!EWR 11/301").severity == .advisory)  // obstacle
        #expect(try Self.item(items, "!TEB 12/054").severity == .advisory)  // RWY CLSD, not a key airport
        #expect(try Self.item(items, "!TEB 08/090").severity == .caution)   // airspace
        #expect(try Self.item(items, "!KZNY 12/001").severity == .info)     // international
        #expect(try Self.item(items, "!SBJ 12/002").severity == .advisory)  // NAV, VFR flight
    }

    @Test("NAVAID and key-airport procedure NOTAMs are caution on IFR flights and when rules are unknown")
    func graderByFlightRules() throws {
        for rules in [BriefingFlightRules.ifr, nil] {
            let ctx = NgbParseContext(keyAirports: ["KEWR", "N51"], flightRules: rules)
            let items = LeidosNgbParser.parseAttentionItems(from: Self.sample(), context: ctx)
            #expect(try Self.item(items, "!SBJ 12/002").severity == .caution)
            #expect(try Self.item(items, "!FDC 6/6175").severity == .caution)
        }
    }

    @Test("Text matching only upgrades: the same text away from a key airport is not caution")
    func keyAirportGate() throws {
        let ctx = NgbParseContext(keyAirports: ["KJFK"], flightRules: .ifr)
        var noDdntm = Self.sample()
        noDdntm["ddntm"] = ["isEmpty": true, "closedUnsafeNotam": []]
        let items = LeidosNgbParser.parseAttentionItems(from: noDdntm, context: ctx)
        #expect(try Self.item(items, "!EWR 12/068").severity == .advisory)
        #expect(try Self.item(items, "!FDC 6/6175").severity == .advisory)
        #expect(try Self.item(items, "!EWR 12/120").severity == .advisory)

        // Leidos' ddntm groups are keyed by departure/destination, so their locations count as
        // key airports even when the context does not list them.
        let withDdntm = LeidosNgbParser.parseAttentionItems(from: Self.sample(), context: ctx)
        #expect(try Self.item(withDdntm, "!EWR 12/068").severity == .caution)
    }

    @Test("Unknown non-empty top-level sections surface as caution, never silently dropped")
    func unclassifiedFallback() throws {
        var ngb = Self.sample()
        ngb["brandNewHazards"] = ["isEmpty": false, "list": [["text": "something"]]]
        ngb["brandNewEmpty"] = ["isEmpty": true]
        let items = LeidosNgbParser.parseAttentionItems(from: ngb, context: Self.context)
        let unclassified = items.filter { $0.category == .unclassified }
        #expect(unclassified.map(\.code) == ["brandNewHazards"])
        #expect(unclassified.first?.severity == .caution)
        // Known metadata keys never trigger the fallback.
        #expect(!items.contains { $0.code == "notices" })
    }

    @Test("Invariant: warning and caution are always shown individually")
    func severityInvariant() {
        #expect(BriefingSeverity.warning.mustShowIndividually)
        #expect(BriefingSeverity.caution.mustShowIndividually)
        #expect(!BriefingSeverity.advisory.mustShowIndividually)
        #expect(!BriefingSeverity.info.mustShowIndividually)
        #expect(BriefingSeverity.caution < BriefingSeverity.advisory)
        #expect(BriefingSeverity.advisory < BriefingSeverity.info)
    }

    @Test("Spoken digest counts one closed/unsafe NOTAM, not every CLSD text")
    func digestUsesNewClassification() {
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sample(), context: Self.context)
        let digest = RustBriefingSummarizer().summarize(
            kind: .route(departure: "KEWR", destination: "N51", routeString: "DCT", corridorWidthNm: 25),
            tailNumber: "N172SP",
            items: items
        )
        #expect(digest.closedUnsafeNotamCount == 1)
        #expect(digest.spokenSummary.contains("1 closed or unsafe NOTAMs"))
    }

    @Test("NOTAM id is the PDF spelling when available, else location-number")
    func notamIds() {
        let withPdfId = LeidosNgbParser.parseAttentionItems(from: [
            "ntmrwy": ["notamRecord": [["encodedText": "!EWR 12/069 KEWR AD AP CLSD", "notamNumber": "12/069"]]],
        ])
        let locNumOnly = LeidosNgbParser.parseAttentionItems(from: [
            "ntmrwy": ["notamRecord": [["notamLocation": "KZNY", "notamNumber": "429", "encodedText": "TWY B CLSD"]]],
        ])
        #expect(withPdfId.first?.id == "!EWR 12/069")
        #expect(locNumOnly.first?.id == "KZNY-429")
        #expect(LeidosNgbParser.sameAirport("KEWR", "EWR"))
        #expect(!LeidosNgbParser.sameAirport("KEWR", "KTEB"))
    }
}
