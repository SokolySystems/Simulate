import Foundation
import Testing
@testable import FlightDeckKit

/// Result bar and panel grouping (design-briefing-map §5.1, §5.3, §7.2).
@Suite("Briefing summary")
struct BriefingSummaryTests {
    private static let fetched = Date(timeIntervalSince1970: 1_797_238_000)

    private static func item(
        _ id: String, _ code: String, _ severity: BriefingSeverity,
        category: BriefingHazardCategory = .notam, keyword: String? = "RWY",
        sections: [String] = [], located: Bool = true, flightCategory: String? = nil
    ) -> BriefingAttentionItem {
        BriefingAttentionItem(
            id: id, category: category, severity: severity, code: code, title: "\(code) \(id)", summary: "",
            flightCategory: flightCategory,
            latitudeDeg: located ? 40.7 : nil, longitudeDeg: located ? -74.2 : nil,
            notamKeyword: keyword, sections: sections
        )
    }

    private static func bundle(_ items: [BriefingAttentionItem], fetchedAt: Date = fetched) -> LeidosBriefingBundle {
        LeidosBriefingBundle(
            fetchedAt: fetchedAt,
            kind: .route(departure: "KEWR", destination: "N51", routeString: "DCT", corridorWidthNm: 25),
            aircraftTailNumber: "N172SP", aircraftType: "C172", flightRules: .vfr,
            departureInstantUtc: "", briefingIdentifier: nil, pdfData: nil,
            attentionItems: items,
            digest: RustBriefingSummarizer().summarize(kind: .area(fixName: "N51", radiusNm: 25), tailNumber: "N172SP", items: []),
            upstreamLatencyMs: 0
        )
    }

    private static let items = [
        item("1", "KEWR", .warning, category: .closedUnsafeNotam, sections: ["ddntm", "ntmdep"]),
        item("2", "EWR", .caution, sections: ["ntmdep"]),
        item("3", "EWR", .advisory, keyword: "TWY", sections: ["ntmdep"]),
        item("4", "EWR", .advisory, keyword: "OBST", sections: ["ntmdep"]),
        item("5", "EWR", .advisory, keyword: "OBST", sections: ["ntmdep"]),
        item("6", "N51", .advisory, sections: ["ntmdest"]),
        item("7", "TEB", .caution, keyword: "AIRSPACE"),
        item("8", "MMU", .advisory),
        item("9", "FDC", .info, keyword: nil, located: false),
        item("m1", "KEWR", .advisory, category: .metar, keyword: nil, flightCategory: "VFR"),
        item("m2", "N51", .caution, category: .metar, keyword: nil, flightCategory: "MVFR"),
    ]

    @Test("Counts, closures and departure / destination flight categories")
    func counts() {
        let s = BriefingSummary(bundle: Self.bundle(Self.items), now: Self.fetched.addingTimeInterval(60), currentRoute: ("KEWR", "N51"))
        #expect(s.state == .normal)
        #expect(s.title == "KEWR→N51")
        #expect(s.warningCount == 1)
        #expect(s.cautionCount == 3)
        #expect(s.closedUnsafeCount == 1)
        #expect(s.closureLine == "1 closed / unsafe")
        #expect(s.departureCategory == "VFR")
        #expect(s.destinationCategory == "MVFR")
    }

    @Test("Groups in route order; warning and caution listed, the rest folded with a breakdown")
    func grouping() throws {
        let s = BriefingSummary(bundle: Self.bundle(Self.items), now: Self.fetched, currentRoute: ("KEWR", "N51"))
        #expect(s.groups.map(\.kind) == [.departure, .enroute, .enroute, .destination, .other])
        let dep = try #require(s.groups.first)
        #expect(dep.attention.map(\.id) == ["1", "2"])
        #expect(dep.other.count == 4)
        #expect(dep.otherBreakdown == "OBST 2 · METAR 1 · TWY 1")
        // An en-route airport with something to attend to comes before one with only advisories.
        #expect(s.groups[1].id == "TEB")
        #expect(s.groups[2].id == "MMU")
        #expect(s.groupId(forAirport: "EWR") == "dep")
        #expect(s.groupId(forAirport: "KTEB") == "TEB")
    }

    @Test("Stale and route-changed states never claim 'no closures'")
    func states() {
        let clean = [Self.item("2", "EWR", .caution, sections: ["ntmdep"])]
        let fresh = BriefingSummary(bundle: Self.bundle(clean), now: Self.fetched, currentRoute: ("KEWR", "N51"))
        #expect(fresh.closureLine == "No closures at departure or destination (Flight Service)")
        let stale = BriefingSummary(bundle: Self.bundle(clean), now: Self.fetched.addingTimeInterval(61 * 60), currentRoute: ("KEWR", "N51"))
        #expect(stale.state == .stale(minutes: 61))
        #expect(stale.closureLine == nil)
        let moved = BriefingSummary(bundle: Self.bundle(clean), now: Self.fetched, currentRoute: ("KEWR", "KTEB"))
        #expect(moved.state == .routeChanged)
        #expect(moved.closureLine == nil)
        #expect(BriefingSummary.failed("offline").closureLine == nil)
    }

    @Test("A runway closure listed only with its airport is not reported as 'no closures'")
    func runwayClosureOutsideDdntm() {
        let partial = BriefingAttentionItem(
            id: "!EWR 12/100", category: .notam, severity: .warning, code: "EWR", title: "", summary: "",
            encodedText: "!EWR 12/100 EWR RWY 04L/22R N 1000FT CLSD 2612140100-2612141000",
            notamKeyword: "RWY", sections: ["ntmdep"]
        )
        let elsewhere = BriefingAttentionItem(
            id: "!TEB 12/001", category: .notam, severity: .advisory, code: "TEB", title: "", summary: "",
            encodedText: "!TEB 12/001 TEB RWY 06/24 CLSD 2612140100-2612141000", notamKeyword: "RWY"
        )
        let s = BriefingSummary(bundle: Self.bundle([partial, elsewhere]), now: Self.fetched, currentRoute: ("KEWR", "N51"))
        #expect(s.runwayClosureCount == 1)
        #expect(s.closureLine == "1 runway closure at departure / destination")
        let none = BriefingSummary(bundle: Self.bundle([elsewhere]), now: Self.fetched, currentRoute: ("KEWR", "N51"))
        #expect(none.closureLine == "No closures at departure or destination (Flight Service)")
    }

    @Test("Flight duration for the briefing request comes from distance and speed")
    func flightDuration() {
        #expect(CurrentRouteBriefingDraft.flightDurationIso(distanceNm: 110, speedKt: 110) == "PT1H")
        #expect(CurrentRouteBriefingDraft.flightDurationIso(distanceNm: 330, speedKt: 120) == "PT2H45M")
        #expect(CurrentRouteBriefingDraft.flightDurationIso(distanceNm: 2, speedKt: 110) == "PT15M")
    }
}

@Suite("Briefing filters and selection")
struct BriefingFilterSelectionTests {
    private static func item(_ id: String, _ code: String, _ severity: BriefingSeverity, keyword: String?,
                             category: BriefingHazardCategory = .notam) -> BriefingAttentionItem {
        BriefingAttentionItem(id: id, category: category, severity: severity, code: code, title: id, summary: "",
                              latitudeDeg: 40.7, longitudeDeg: -74.2, notamKeyword: keyword)
    }

    private static func features(_ json: String) throws -> [[String: Any]] {
        let obj = try #require(JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
        return try #require(obj["features"] as? [[String: Any]])
    }

    @Test("Every item has exactly one filter chip")
    func chipOf() {
        #expect(BriefingItemFilter.of(Self.item("a", "EWR", .warning, keyword: "AD", category: .closedUnsafeNotam)) == .closed)
        #expect(BriefingItemFilter.of(Self.item("b", "EWR", .advisory, keyword: "OBST")) == .obstacles)
        #expect(BriefingItemFilter.of(Self.item("c", "TEB", .caution, keyword: "AIRSPACE")) == .areas)
        #expect(BriefingItemFilter.of(Self.item("d", "EWR", .advisory, keyword: "TWY")) == .airport)
        #expect(BriefingItemFilter.of(Self.item("e", "EWR", .advisory, keyword: nil, category: .metar)) == .weather)
    }

    @Test("Chips filter the map; a selected NOTAM marks its airport badge")
    func mapFilterAndSelection() throws {
        let items = [
            Self.item("twy", "EWR", .caution, keyword: "TWY"),
            Self.item("obst", "EWR", .advisory, keyword: "OBST"),
        ]
        let all = try Self.features(BriefingGeoJsonBuilder.buildGeoJson(
            items: items, visibleGroups: Set(BriefingFilterGroup.allCases), selectedItemId: "twy"))
        let badge = try #require(all.first { ($0["properties"] as? [String: Any])?["kind"] as? String == "airport_badge" })
        #expect((badge["properties"] as? [String: Any])?["selected"] as? Bool == true)
        let onlyObstacles = try Self.features(BriefingGeoJsonBuilder.buildGeoJson(
            items: items, visibleGroups: Set(BriefingFilterGroup.allCases), itemFilters: [.obstacles]))
        #expect(onlyObstacles.count == 1)
        #expect((onlyObstacles[0]["properties"] as? [String: Any])?["kind"] as? String == "hazard_diamond")
    }
}
