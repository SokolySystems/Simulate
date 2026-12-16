import Foundation
import Testing
@testable import FlightDeckKit

/// NGB-first briefing (design-briefing-map step B2): the map is drawn from `NGB` before the PDF arrives,
/// so both requests must describe the same briefing and the late PDF must attach to the same bundle.
@Suite("Briefing NGB-first fetch plan")
struct BriefingFetchPlanTests {
    private static let draft = CurrentRouteBriefingDraft(
        departure: "KEWR",
        destination: "N51",
        routeString: "DCT",
        flightDurationIso: "PT45M",
        altitudeFt: 4500,
        speedKt: 110,
        aircraftTailNumber: "N172SP",
        aircraftType: "C172",
        flightRules: .vfr
    )

    private static func json(_ data: Data) throws -> [String: Any] {
        try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    @Test("NGB and PDF requests share one departure instant and differ only in briefing type")
    func routePlanSharesDeparture() throws {
        let plan = try LeidosBriefingClient().planRouteBriefing(draft: Self.draft, settings: BriefingRelaySettings())
        #expect(plan.ngbUrl.path.hasSuffix("/v1/leidos/briefings/route"))
        #expect(plan.pdfUrl.path.hasSuffix("/v1/leidos/briefings/route/pdf"))
        var ngb = try Self.json(plan.ngbBody)
        let pdf = try Self.json(plan.pdfBody)
        #expect(ngb["briefingType"] as? String == "NGB")
        #expect(pdf["briefingType"] == nil)
        #expect(ngb["departureInstant"] as? String == plan.departureUtc)
        ngb.removeValue(forKey: "briefingType")
        #expect(NSDictionary(dictionary: ngb).isEqual(to: pdf))
    }

    @Test("An invalid relay URL fails at planning time, before any request")
    func invalidRelay() {
        #expect(throws: BriefingClientError.self) {
            try LeidosBriefingClient().planRouteBriefing(
                draft: Self.draft,
                settings: BriefingRelaySettings(baseURLString: "not a url")
            )
        }
    }

    @Test("A late PDF attaches to the same briefing id")
    func pdfKeepsBundleId() {
        let bundle = LeidosBriefingBundle(
            kind: .route(departure: "KEWR", destination: "N51", routeString: "DCT", corridorWidthNm: 25),
            aircraftTailNumber: "N172SP",
            aircraftType: "C172",
            flightRules: .vfr,
            departureInstantUtc: "2026-12-14T07:00:00Z",
            briefingIdentifier: nil,
            pdfData: nil,
            attentionItems: [],
            digest: RustBriefingSummarizer().summarize(
                kind: .area(fixName: "N51", radiusNm: 25), tailNumber: "N172SP", items: []
            ),
            upstreamLatencyMs: 900
        )
        let withPdf = bundle.withPdfData(Data("%PDF".utf8))
        #expect(withPdf.id == bundle.id)
        #expect(withPdf.fetchedAt == bundle.fetchedAt)
        #expect(withPdf.pdfData == Data("%PDF".utf8))
        #expect(withPdf.attentionItems == bundle.attentionItems)
    }
}
