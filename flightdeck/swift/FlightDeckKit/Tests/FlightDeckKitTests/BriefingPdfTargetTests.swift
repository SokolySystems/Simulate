import Testing
@testable import FlightDeckKit

/// Item → PDF jump (design-briefing-map §5.5, step E2). Page numbers below are from the real
/// KEWR→N51 briefing measured with PDFKit (0-based indices).
@Suite("Briefing PDF target")
struct BriefingPdfTargetTests {
    private static func item(_ id: String, _ category: BriefingHazardCategory, title: String = "") -> BriefingAttentionItem {
        BriefingAttentionItem(id: id, category: category, severity: .caution, code: "EWR", title: title, summary: "")
    }

    @Test("A closed NOTAM opens its Adverse Conditions entry, another NOTAM its section")
    func notams() {
        let closed = BriefingPdfTarget.of(Self.item("!EWR 12/069", .closedUnsafeNotam))
        #expect(closed.terms == ["!EWR 12/069"] && closed.highlight)
        #expect(closed.choose(hitPages: [3, 39], frontMatterEnd: 2) == 0)
        let other = BriefingPdfTarget.of(Self.item("!EWR 12/069", .notam))
        #expect(other.choose(hitPages: [3, 39], frontMatterEnd: 2) == 1)
    }

    @Test("Weather jumps to its section heading, skipping the table of contents")
    func weather() {
        let metar = BriefingPdfTarget.of(Self.item("metar-KEWR", .metar))
        #expect(metar.terms == ["METARs"] && !metar.highlight)
        #expect(metar.choose(hitPages: [2, 14], frontMatterEnd: 2) == 1)
        #expect(BriefingPdfTarget.of(Self.item("wx", .weatherAdvisory, title: "G-AIRMET Icing GICING")).terms == ["G-AIRMETs"])
        #expect(metar.choose(hitPages: [2], frontMatterEnd: 2) == nil)
    }

    @Test("Section names repeated in the departure-time summary (page 2) are skipped")
    func frontMatter() {
        let taf = BriefingPdfTarget.of(Self.item("taf-KEWR", .taf))
        #expect(taf.terms.first == "Terminal Aerodrome Forecasts")
        #expect(taf.choose(hitPages: [2, 31], frontMatterEnd: 2) == 1)
        #expect(taf.choose(hitPages: [1], frontMatterEnd: 2) == nil)
        let sigmet = BriefingPdfTarget.of(Self.item("wx", .weatherAdvisory, title: "SIGMET Tango"))
        #expect(sigmet.choose(hitPages: [1, 2, 2, 3, 3], frontMatterEnd: 2) == 3)
        let cwa = BriefingPdfTarget.of(Self.item("wx", .weatherAdvisory, title: "Center Weather Advisory"))
        #expect(cwa.choose(hitPages: [1, 2, 13], frontMatterEnd: 2) == 2)
    }

    @Test("A METAR jumps to its own observation line")
    func metarLine() {
        let m = BriefingAttentionItem(
            id: "metar-KORD", category: .metar, severity: .warning, code: "KORD", title: "", summary: "",
            plainText: "Special, Chicago O'Hare International, Chicago, IL (KORD). Dec 4, 1905Z. Light Snow"
        )
        let t = BriefingPdfTarget.of(m)
        #expect(t.terms == ["KORD 041905Z", "METARs"] && t.highlight)
        let missing = BriefingAttentionItem(
            id: "metar-KPAO", category: .metar, severity: .advisory, code: "KPAO", title: "", summary: "",
            plainText: "KPAO  METAR not available"
        )
        #expect(BriefingPdfTarget.of(missing).terms == ["METARs"])
    }

    @Test("A PIREP jumps to its decoded sentence, falling back to its section")
    func pireps() {
        let text = "Urgent, Over John F Kennedy International, New York, NY (KJFK), 225° radial at 3 nautical miles, Time: 1910Z, Altitude: 1,000 feet"
        let urgent = BriefingAttentionItem(id: "pirep-uua-0-KJFK", category: .pirep, severity: .warning, code: "KJFK", title: "", summary: "", plainText: text)
        let u = BriefingPdfTarget.of(urgent)
        #expect(u.terms.first == "Urgent, Over John F Kennedy International, New York, NY (KJFK), 225° radial at 3 nautical miles, Time: 1910Z")
        #expect(u.terms.last == "Urgent PIREPs" && u.highlight)
        let bare = BriefingPdfTarget.of(Self.item("pirep-ua-0-JFK", .pirep))
        #expect(bare.terms == ["PIREPs & AIREPs", "PIREPs"] && !bare.highlight)
        // "PIREPs & AIREPs" hits: contents ×2, Urgent heading p14, routine heading p22.
        #expect(bare.choose(hitPages: [2, 2, 13, 21], frontMatterEnd: 2) == 3)
    }

    @Test("PIREP text comes from the nested text object, without HTML")
    func pirepParsing() {
        let ngb: [String: Any] = ["uua": ["isEmpty": false, "urgentPilotReportList": [[
            "text": [
                "encodedText": "UUA /OV JFK225003/TM 1910/FL010/TP A321/TB SEV",
                "plainText": "<span class='textUrgentPirep'>Urgent</span>, Over John F Kennedy International, Time: 1910Z",
            ],
        ]]]]
        let p = LeidosNgbParser.parseAttentionItems(from: ngb).first { $0.category == .pirep }
        #expect(p?.plainText == "Urgent, Over John F Kennedy International, Time: 1910Z")
        #expect(p?.encodedText == "UUA /OV JFK225003/TM 1910/FL010/TP A321/TB SEV")
        #expect(p?.code == "JFK")
    }

    @Test("A UAS operating area without a NOTAM entry falls back to its UOA heading")
    func uoa() {
        let uoa = BriefingAttentionItem(
            id: "!BOS 12/185", category: .notam, severity: .caution, code: "BOS", title: "", summary: "",
            encodedText: "NOTAM UAS Operating Area BOS_12/185 DEFINED AS .25NM RADIUS"
        )
        #expect(BriefingPdfTarget.of(uoa).terms == ["!BOS 12/185", "UAS Operating Area BOS_12/185"])
        #expect(BriefingPdfTarget.of(Self.item("!EWR 12/069", .notam)).terms == ["!EWR 12/069"])
    }

    @Test("International NOTAMs are found by their printed id")
    func internationalNotam() {
        let intlItems = LeidosNgbParser.parseAttentionItems(from: [
            "ntmaero": ["notamRecord": [[
                "encodedText": "KZNY A0429/09 KZNY 20090629175200 PERM QXXXX BEACON CODE",
                "notamLocation": "KZNY", "notamNumber": "429",
            ]]],
        ])
        let id = intlItems.first?.id ?? ""
        #expect(id == "KZNY A0429/09")
        let t = BriefingPdfTarget.of(Self.item(id, .notam))
        #expect(t.terms == ["KZNY A0429/09"] && t.highlight)
        #expect(BriefingPdfTarget.of(Self.item("KZNY-429", .notam)).terms.isEmpty)
        let secItems = LeidosNgbParser.parseAttentionItems(from: [
            "ntmaero": ["notamRecord": [[
                "encodedText": "SECURITY..UNITED STATES",
                "notamLocation": "KICZ",
                "notamNumber": "5",
            ]]],
        ])
        #expect(secItems.first?.id == "KICZ-5")
    }
}
