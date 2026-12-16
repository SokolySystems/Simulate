import Foundation
import flightdeck_ffiFFI

/// Combined output returned by Rust `flightdeck_briefing_plan_tour_bundle_json`.
public struct BriefingPlanBundleResult: Codable, Equatable, Sendable {
    public let projected: [BriefingProjectedItem]
    public let promptBundle: BriefingPlanPromptBundle
}

/// Thin Swift-to-Rust C-ABI bridge delegating all briefing parsing, anchoring, validation,
/// tool execution, and GeoJSON generation to `flightdeck-briefing`.
public enum BriefingRustBridge {
    private static let encoder: JSONEncoder = {
        let e = JSONEncoder()
        e.dateEncodingStrategy = .secondsSince1970
        return e
    }()

    private static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.dateDecodingStrategy = .secondsSince1970
        return d
    }()

    /// Parses Leidos `ngbweatherBriefing` JSON using Rust `flightdeck-briefing`.
    public static func parseAttentionItems(
        ngbJsonData: Data,
        context: NgbParseContext = NgbParseContext(),
        sessionPtr: OpaquePointer? = nil
    ) -> [BriefingAttentionItem] {
        let ctxData = (try? encoder.encode(context)) ?? Data()
        let outData = withBytes(ngbJsonData) { ngbPtr, ngbLen in
            withBytes(ctxData) { ctxPtr, ctxLen in
                takeBuffer(
                    flightdeck_briefing_parse_ngb_json(
                        sessionPtr,
                        ngbPtr,
                        ngbLen,
                        ctxPtr,
                        ctxLen
                    )
                )
            }
        }
        return (try? decoder.decode([BriefingAttentionItem].self, from: outData)) ?? []
    }

    /// Anchors items onto surveyed runways/navdata, projects them onto the flight route, and
    /// produces the token-budgeted `BriefingPlanPromptBundle` + 0ms deterministic `fallbackTour`.
    public static func planTourBundle(
        briefingId: String,
        title: String,
        items: [BriefingAttentionItem],
        route: [BriefingRouteWaypoint],
        keyAirports: [String],
        cruiseAltitudeFt: Int?,
        requiredRunwayFt: Int? = nil,
        maxCandidates: Int = 24,
        sessionPtr: OpaquePointer? = nil
    ) -> BriefingPlanBundleResult? {
        struct Request: Encodable {
            let briefingId: String
            let title: String
            let items: [BriefingAttentionItem]
            let route: [BriefingRouteWaypoint]
            let keyAirports: [String]
            let cruiseAltitudeFt: Int?
            let requiredRunwayFt: Int?
            let maxCandidates: Int
        }
        let req = Request(
            briefingId: briefingId,
            title: title,
            items: items,
            route: route,
            keyAirports: keyAirports,
            cruiseAltitudeFt: cruiseAltitudeFt,
            requiredRunwayFt: requiredRunwayFt,
            maxCandidates: maxCandidates
        )
        guard let reqData = try? encoder.encode(req) else { return nil }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_plan_tour_bundle_json(sessionPtr, ptr, len))
        }
        guard !outData.isEmpty else { return nil }
        return try? decoder.decode(BriefingPlanBundleResult.self, from: outData)
    }

    /// Validates raw LLM tour JSON via Rust `validate_and_ground_tour`, stripping hallucinated
    /// IDs and guaranteeing 100% `.warning`/`.caution` coverage.
    public static func validateAndGroundTour(
        briefingId: String,
        title: String,
        provenance: BriefingTourProvenance,
        rawTourJson: String,
        keyMappings: [BriefingShortKeyMapping],
        projected: [BriefingProjectedItem]
    ) -> BriefingFlightTour? {
        guard let draftData = rawTourJson.data(using: .utf8),
              let draft = try? decoder.decode(RawTourDraftResponse.self, from: draftData) else {
            return nil
        }
        return validateAndGroundTour(
            briefingId: briefingId,
            title: title,
            provenance: provenance,
            overallBriefing: draft.overallBriefing,
            rawStops: draft.stops,
            keyMappings: keyMappings,
            projected: projected
        )
    }

    /// Overload accepting an already-decoded `RawTourStopDraft` list.
    public static func validateAndGroundTour(
        briefingId: String,
        title: String,
        provenance: BriefingTourProvenance,
        overallBriefing: String,
        rawStops: [RawTourStopDraft],
        keyMappings: [BriefingShortKeyMapping],
        projected: [BriefingProjectedItem]
    ) -> BriefingFlightTour? {
        struct Request: Encodable {
            let briefingId: String
            let title: String
            let provenance: BriefingTourProvenance
            let overallBriefing: String
            let rawStops: [RawTourStopDraft]
            let keyMappings: [BriefingShortKeyMapping]
            let projected: [BriefingProjectedItem]
        }
        let req = Request(
            briefingId: briefingId,
            title: title,
            provenance: provenance,
            overallBriefing: overallBriefing,
            rawStops: rawStops,
            keyMappings: keyMappings,
            projected: projected
        )
        guard let reqData = try? encoder.encode(req) else { return nil }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_validate_tour_json(ptr, len))
        }
        guard !outData.isEmpty else { return nil }
        return try? decoder.decode(BriefingFlightTour.self, from: outData)
    }

    /// Executes a model tool request (`query_briefing_items`, `focus_briefing_item`, or `inspect_airport_runways`).
    public static func executeTool(
        projected: [BriefingProjectedItem],
        keyMappings: [BriefingShortKeyMapping],
        toolRequestJson: Data,
        sessionPtr: OpaquePointer? = nil
    ) -> BriefingToolResponse {
        guard let reqObj = try? JSONSerialization.jsonObject(with: toolRequestJson),
              let projectedObj = try? jsonObject(projected),
              let mappingsObj = try? jsonObject(keyMappings) else {
            return BriefingToolResponse(
                outputText: "Invalid tool invocation payload.",
                focusedItemId: nil,
                focusedPreset: nil
            )
        }
        let body: [String: Any] = [
            "projected": projectedObj,
            "keyMappings": mappingsObj,
            "toolRequest": reqObj,
        ]
        guard let reqData = try? JSONSerialization.data(withJSONObject: body) else {
            return BriefingToolResponse(
                outputText: "Unable to encode tool request.",
                focusedItemId: nil,
                focusedPreset: nil
            )
        }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_execute_tool_json(sessionPtr, ptr, len))
        }
        return (try? decoder.decode(BriefingToolResponse.self, from: outData))
            ?? BriefingToolResponse(
                outputText: "No tool output returned.",
                focusedItemId: nil,
                focusedPreset: nil
            )
    }

    /// Deterministic offline Q&A fallback executed in Rust.
    public static func deterministicQa(
        projected: [BriefingProjectedItem],
        keyMappings: [BriefingShortKeyMapping],
        question: String,
        sessionPtr: OpaquePointer? = nil
    ) -> BriefingAssistantFallbackReply {
        struct Request: Encodable {
            let projected: [BriefingProjectedItem]
            let keyMappings: [BriefingShortKeyMapping]
            let question: String
        }
        let req = Request(projected: projected, keyMappings: keyMappings, question: question)
        guard let reqData = try? encoder.encode(req) else {
            return BriefingAssistantFallbackReply(
                text: "Unable to encode question.",
                focusedItemId: nil,
                referencedItemIds: []
            )
        }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_fallback_qa_json(sessionPtr, ptr, len))
        }
        return (try? decoder.decode(BriefingAssistantFallbackReply.self, from: outData))
            ?? BriefingAssistantFallbackReply(
                text: "No briefing data available.",
                focusedItemId: nil,
                referencedItemIds: []
            )
    }

    /// Builds RFC 7946 `FeatureCollection` GeoJSON via Rust `flightdeck-briefing`.
    public static func buildGeoJson(
        items: [BriefingAttentionItem],
        visibleGroups: Set<BriefingFilterGroup>,
        itemFilters: Set<BriefingItemFilter>,
        selectedItemIds: Set<String>,
        subSelectedItemId: String? = nil,
        runwayClosures: [BriefingRunwayClosureLine],
        anchoredCoords: [String: (Double, Double)]? = nil
    ) -> String {
        struct Request: Encodable {
            let items: [BriefingAttentionItem]
            let visibleGroups: [BriefingFilterGroup]
            let itemFilters: [BriefingItemFilter]
            let selectedItemIds: [String]
            let subSelectedItemId: String?
            let runwayClosures: [BriefingRunwayClosureLine]
            let anchoredCoords: [String: [Double]]?
        }
        let coordsMap = anchoredCoords?.mapValues { [$0.0, $0.1] }
        let req = Request(
            items: items,
            visibleGroups: Array(visibleGroups),
            itemFilters: Array(itemFilters),
            selectedItemIds: Array(selectedItemIds),
            subSelectedItemId: subSelectedItemId,
            runwayClosures: runwayClosures,
            anchoredCoords: coordsMap
        )
        guard let reqData = try? encoder.encode(req) else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_build_geojson_json(ptr, len))
        }
        return String(data: outData, encoding: .utf8)
            ?? "{\"type\":\"FeatureCollection\",\"features\":[]}"
    }

    /// Computes airport map badges via Rust `flightdeck-briefing`.
    public static func airportBadges(
        items: [BriefingAttentionItem],
        visibleGroups: Set<BriefingFilterGroup>,
        itemFilters: Set<BriefingItemFilter>
    ) -> [BriefingAirportBadge] {
        struct Request: Encodable {
            let items: [BriefingAttentionItem]
            let visibleGroups: [BriefingFilterGroup]
            let itemFilters: [BriefingItemFilter]
        }
        let req = Request(
            items: items,
            visibleGroups: Array(visibleGroups),
            itemFilters: Array(itemFilters)
        )
        guard let reqData = try? encoder.encode(req) else { return [] }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_airport_badges_json(ptr, len))
        }
        return (try? decoder.decode([BriefingAirportBadge].self, from: outData)) ?? []
    }

    /// Computes a deterministic briefing digest via Rust `flightdeck-briefing`.
    public static func summarizeDeterministic(
        title: String,
        tailNumber: String,
        items: [BriefingAttentionItem]
    ) -> BriefingDigest {
        struct Request: Encodable {
            let items: [BriefingAttentionItem]
            let title: String
            let tailNumber: String
        }
        let req = Request(items: items, title: title, tailNumber: tailNumber)
        if let reqData = try? encoder.encode(req) {
            let outData = withBytes(reqData) { ptr, len in
                takeBuffer(flightdeck_briefing_summarize_deterministic_json(ptr, len))
            }
            if let decoded = try? decoder.decode(BriefingDigest.self, from: outData) {
                return decoded
            }
        }
        return BriefingDigest(
            headline: "Briefing ready for \(title)",
            spokenSummary: "Briefing for \(title), aircraft \(tailNumber).",
            tfrCount: 0,
            closedUnsafeNotamCount: 0,
            weatherHazardCount: 0,
            notamCount: 0,
            stationCategories: [:],
            topAttentionSummaries: [],
            aiPromptContext: ""
        )
    }

    /// True when two airport identifiers refer to the same airport (`KEWR` == `EWR`).
    public static func sameAirport(_ lhs: String, _ rhs: String) -> Bool {
        withUtf8(lhs) { lp, ll in
            withUtf8(rhs) { rp, rl in
                flightdeck_briefing_same_airport(lp, ll, rp, rl)
            }
        }
    }

    /// Normalizes `KEWR` / `EWR` -> `EWR` via Rust `flightdeck-briefing`.
    public static func airportKey(_ code: String) -> String {
        let out = withUtf8(code) { ptr, len in
            takeBuffer(flightdeck_briefing_airport_key(ptr, len))
        }
        return String(data: out, encoding: .utf8) ?? code.uppercased()
    }

    /// True when two runway end designators refer to the same end (`06` == `6`, `6L` != `6R`).
    public static func sameRunwayEnd(_ lhs: String, _ rhs: String) -> Bool {
        withUtf8(lhs) { lp, ll in
            withUtf8(rhs) { rp, rl in
                flightdeck_briefing_same_runway_end(lp, ll, rp, rl)
            }
        }
    }

    /// Parses active or scheduled map runway closures from `BriefingAttentionItem`s via Rust.
    public static func parseRunwayClosures(_ items: [BriefingAttentionItem]) -> [BriefingRunwayClosure] {
        guard let reqData = try? encoder.encode(items) else { return [] }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_parse_runway_closures_json(ptr, len))
        }
        guard let decoded = try? decoder.decode([WireRunwayClosure].self, from: outData) else { return [] }
        return decoded.compactMap { $0.toModel() }
    }

    /// Projects one `BriefingRunwayClosure` onto a `SurveyedRunwaySegment` at `departure`.
    public static func runwayClosureLine(
        closure: BriefingRunwayClosure,
        segment: SurveyedRunwaySegment,
        departure: Date
    ) -> BriefingRunwayClosureLine? {
        struct Request: Encodable {
            let closure: WireRunwayClosure
            let segment: WireRunwaySegment
            let departureUnixSecs: Double
        }
        let req = Request(
            closure: WireRunwayClosure(closure),
            segment: WireRunwaySegment(segment),
            departureUnixSecs: departure.timeIntervalSince1970
        )
        guard let reqData = try? encoder.encode(req) else { return nil }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_runway_closure_line_on_json(ptr, len))
        }
        return try? decoder.decode(BriefingRunwayClosureLine.self, from: outData)
    }

    /// Computes placed map runway closure lines across all briefing items in a single C-ABI call.
    public static func runwayClosureLines(
        items: [BriefingAttentionItem],
        departure: Date,
        showAll: Bool,
        sessionPtr: OpaquePointer?
    ) -> [BriefingRunwayClosureLine] {
        struct Request: Encodable {
            let items: [BriefingAttentionItem]
            let departureUnixSecs: Double
            let showAll: Bool
        }
        let req = Request(
            items: items,
            departureUnixSecs: departure.timeIntervalSince1970,
            showAll: showAll
        )
        guard let reqData = try? encoder.encode(req) else { return [] }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_runway_closure_lines_json(sessionPtr, ptr, len))
        }
        return (try? decoder.decode([BriefingRunwayClosureLine].self, from: outData)) ?? []
    }

    /// Classifies `item` into its canonical `BriefingItemFilter` chip via Rust `flightdeck-briefing`.
    public static func itemFilter(of item: BriefingAttentionItem) -> BriefingItemFilter {
        guard let itemData = try? encoder.encode(item) else { return .airport }
        let outData = withBytes(itemData) { ptr, len in
            takeBuffer(flightdeck_briefing_item_filter_json(ptr, len))
        }
        return (try? decoder.decode(BriefingItemFilter.self, from: outData)) ?? .airport
    }

    /// Expands a `BriefingGeometry` circle or polygon into closed `[[lon, lat], ...]` coordinates via Rust.
    public static func closedPolygonRingLonLat(
        _ geometry: BriefingGeometry,
        circleSegments: Int = 36
    ) -> [[Double]]? {
        guard let geomData = try? encoder.encode(geometry) else { return nil }
        let outData = withBytes(geomData) { ptr, len in
            takeBuffer(flightdeck_briefing_geometry_polygon_ring_json(ptr, len, max(circleSegments, 12)))
        }
        guard !outData.isEmpty else { return nil }
        return try? decoder.decode([[Double]].self, from: outData)
    }

    /// Builds deterministic panel summary, status bar state, closure banner, and route groups in Rust.
    static func buildPanelSummary(
        kind: BriefingKind,
        fetchedAt: Date,
        now: Date,
        currentRoute: (String, String)?,
        items: [BriefingAttentionItem],
        itemFilters: Set<BriefingItemFilter>
    ) -> WirePanelSummary? {
        struct Request: Encodable {
            let kind: WireBriefingKind
            let fetchedAtUnix: Double
            let nowUnix: Double
            let currentRoute: [String]?
            let items: [BriefingAttentionItem]
            let itemFilters: [BriefingItemFilter]
        }
        let req = Request(
            kind: WireBriefingKind(kind),
            fetchedAtUnix: fetchedAt.timeIntervalSince1970,
            nowUnix: now.timeIntervalSince1970,
            currentRoute: currentRoute.map { [$0.0, $0.1] },
            items: items,
            itemFilters: Array(itemFilters)
        )
        guard let reqData = try? encoder.encode(req) else { return nil }
        let outData = withBytes(reqData) { ptr, len in
            takeBuffer(flightdeck_briefing_build_panel_summary_json(ptr, len))
        }
        guard !outData.isEmpty else { return nil }
        return try? decoder.decode(WirePanelSummary.self, from: outData)
    }

    private struct WireRunwayExtent: Codable {
        let kind: String
        let side: String?
        let lengthFt: Int?
        let startMinute: Int?
        let endMinute: Int?
    }

    private struct WireRunwayClosure: Codable {
        let itemId: String
        let airport: String
        let endA: String
        let endB: String
        let extent: WireRunwayExtent

        init(_ c: BriefingRunwayClosure) {
            itemId = c.itemId
            airport = c.airport
            endA = c.endA
            endB = c.endB
            switch c.extent {
            case .whole:
                extent = WireRunwayExtent(kind: "whole", side: nil, lengthFt: nil, startMinute: nil, endMinute: nil)
            case let .partial(side, lengthFt):
                extent = WireRunwayExtent(kind: "partial", side: side, lengthFt: lengthFt, startMinute: nil, endMinute: nil)
            case let .daily(startMinute, endMinute):
                extent = WireRunwayExtent(kind: "daily", side: nil, lengthFt: nil, startMinute: startMinute, endMinute: endMinute)
            case let .partialDaily(side, lengthFt, startMinute, endMinute):
                extent = WireRunwayExtent(kind: "partialDaily", side: side, lengthFt: lengthFt, startMinute: startMinute, endMinute: endMinute)
            }
        }

        func toModel() -> BriefingRunwayClosure? {
            let parsedExtent: BriefingRunwayClosure.Extent
            switch extent.kind {
            case "whole":
                parsedExtent = .whole
            case "partial":
                guard let side = extent.side, let lengthFt = extent.lengthFt else { return nil }
                parsedExtent = .partial(side: side, lengthFt: lengthFt)
            case "daily":
                guard let start = extent.startMinute, let end = extent.endMinute else { return nil }
                parsedExtent = .daily(startMinute: start, endMinute: end)
            case "partialDaily":
                guard let side = extent.side, let lengthFt = extent.lengthFt,
                      let start = extent.startMinute, let end = extent.endMinute else { return nil }
                parsedExtent = .partialDaily(side: side, lengthFt: lengthFt, startMinute: start, endMinute: end)
            default:
                return nil
            }
            return BriefingRunwayClosure(itemId: itemId, airport: airport, endA: endA, endB: endB, extent: parsedExtent)
        }
    }

    private struct WireRunwaySegment: Encodable {
        let endA: String
        let lonA: Double
        let latA: Double
        let endB: String
        let lonB: Double
        let latB: Double
        let lengthM: Double

        init(_ seg: SurveyedRunwaySegment) {
            endA = seg.endA
            lonA = seg.lonA
            latA = seg.latA
            endB = seg.endB
            lonB = seg.lonB
            latB = seg.latB
            lengthM = seg.lengthM
        }
    }

    private struct WireBriefingKind: Encodable {
        let kind: String
        let departure: String?
        let destination: String?
        let routeString: String?
        let corridorWidthNm: Int?
        let fixName: String?
        let radiusNm: Int?

        init(_ value: BriefingKind) {
            switch value {
            case let .route(dep, dest, routeStr, corridorNm):
                kind = "route"
                departure = dep
                destination = dest
                routeString = routeStr
                corridorWidthNm = corridorNm
                fixName = nil
                radiusNm = nil
            case let .area(fix, radius):
                kind = "area"
                departure = nil
                destination = nil
                routeString = nil
                corridorWidthNm = nil
                fixName = fix
                radiusNm = radius
            }
        }
    }

    struct WirePanelSummaryState: Decodable {
        let kind: String
        let minutes: Int?
    }

    struct WirePanelGroup: Decodable {
        let id: String
        let kind: String
        let title: String
        let attention: [BriefingAttentionItem]
        let other: [BriefingAttentionItem]
        let otherBreakdown: String
    }

    struct WirePanelSummary: Decodable {
        let state: WirePanelSummaryState
        let title: String
        let fetchedAtUnix: Double
        let warningCount: Int
        let cautionCount: Int
        let advisoryCount: Int
        let closedUnsafeCount: Int
        let runwayClosureCount: Int
        let departureCategory: String?
        let destinationCategory: String?
        let departureAirport: String?
        let destinationAirport: String?
        let closureLine: String?
        let groups: [WirePanelGroup]
    }

    private static func jsonObject<T: Encodable>(_ value: T) throws -> Any {
        let data = try encoder.encode(value)
        return try JSONSerialization.jsonObject(with: data)
    }

    private static func withUtf8<R>(
        _ string: String,
        _ body: (UnsafePointer<UInt8>?, Int) -> R
    ) -> R {
        withBytes(Data(string.utf8), body)
    }

    private static func withBytes<R>(
        _ data: Data,
        _ body: (UnsafePointer<UInt8>?, Int) -> R
    ) -> R {
        if data.isEmpty {
            return body(nil, 0)
        }
        return data.withUnsafeBytes { raw in
            let ptr = raw.bindMemory(to: UInt8.self).baseAddress
            return body(ptr, data.count)
        }
    }

    private static func takeBuffer(_ buf: FlightDeckByteBuffer) -> Data {
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return Data() }
        return Data(bytes: ptr, count: buf.len)
    }
}
