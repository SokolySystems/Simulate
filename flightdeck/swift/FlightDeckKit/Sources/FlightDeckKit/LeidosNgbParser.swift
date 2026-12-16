import Foundation

/// Thin Swift facade over the Rust `flightdeck-briefing` NGB parser, §5.7 severity grader,
/// and RFC 7946 GeoJSON builder (`BriefingRustBridge`).
public enum LeidosNgbParser {
    /// Extracts prioritized `BriefingAttentionItem`s from a Leidos `ngbweatherBriefing` JSON object.
    /// All parsing, deduplication, §5.7 severity grading, and unclassified-section handling live in Rust.
    public static func parseAttentionItems(
        from ngb: [String: Any],
        context: NgbParseContext = NgbParseContext()
    ) -> [BriefingAttentionItem] {
        guard let data = try? JSONSerialization.data(withJSONObject: ngb) else { return [] }
        return BriefingRustBridge.parseAttentionItems(ngbJsonData: data, context: context)
    }

    /// `KEWR` and `EWR` name the same airport; NOTAM locations drop the ICAO `K`.
    static func sameAirport(_ lhs: String, _ rhs: String) -> Bool {
        let a = lhs.uppercased()
        let b = rhs.uppercased()
        guard !a.isEmpty, !b.isEmpty else { return false }
        return a == b || "K" + a == b || a == "K" + b
    }
}

/// Builds RFC 7946 GeoJSON FeatureCollections and airport badges via Rust `flightdeck-briefing`.
public enum BriefingGeoJsonBuilder {
    public static let emptyFeatureCollection = "{\"type\":\"FeatureCollection\",\"features\":[]}"

    public static func buildGeoJson(
        items: [BriefingAttentionItem],
        visibleGroups: Set<BriefingFilterGroup>,
        itemFilters: Set<BriefingItemFilter> = Set(BriefingItemFilter.allCases),
        selectedItemId: String? = nil,
        selectedItemIds: Set<String> = [],
        subSelectedItemId: String? = nil,
        runwayClosures: [BriefingRunwayClosureLine] = [],
        anchoredCoords: [String: (Double, Double)]? = nil
    ) -> String {
        var selected = selectedItemIds
        if let selectedItemId {
            selected.insert(selectedItemId)
        }
        return BriefingRustBridge.buildGeoJson(
            items: items,
            visibleGroups: visibleGroups,
            itemFilters: itemFilters,
            selectedItemIds: selected,
            subSelectedItemId: subSelectedItemId,
            runwayClosures: runwayClosures,
            anchoredCoords: anchoredCoords
        )
    }

    /// Airport badges for the visible briefing items (2D map and SVS overlay share them).
    public static func airportBadges(
        items: [BriefingAttentionItem],
        visibleGroups: Set<BriefingFilterGroup>,
        itemFilters: Set<BriefingItemFilter> = Set(BriefingItemFilter.allCases)
    ) -> [BriefingAirportBadge] {
        BriefingRustBridge.airportBadges(
            items: items,
            visibleGroups: visibleGroups,
            itemFilters: itemFilters
        )
    }

    /// `KEWR` and `EWR` normalize to `EWR`.
    public static func airportKey(_ code: String) -> String {
        let c = code.uppercased()
        return (c.count == 4 && c.hasPrefix("K")) ? String(c.dropFirst()) : c
    }
}

/// One airport's briefing badge: how many NOTAMs need attention there and how bad the worst is.
public struct BriefingAirportBadge: Codable, Equatable, Sendable {
    public let airport: String
    /// The worst item, for selection.
    public let itemId: String
    public let latitudeDeg: Double
    public let longitudeDeg: Double
    public let severity: BriefingSeverity
    /// Warning + caution NOTAMs: the number on the badge.
    public let attentionCount: Int
    /// Advisory NOTAMs at the same airport, shown as a small `+N` beside the badge
    /// (or as the badge's own small grey number when there is nothing to attend to).
    public let otherCount: Int
    public let hasDdntm: Bool
    /// The worst item as a short readable line (warning / caution only).
    public let label: String?

    /// Sprite id in the `brief` namespace: `<severity>|<attention>|<other>|<ddntm 0/1>`.
    public var spriteId: String { "\(severity.rawValue)|\(attentionCount)|\(otherCount)|\(hasDdntm ? 1 : 0)" }

    private enum CodingKeys: String, CodingKey {
        case airport, itemId, latitudeDeg, longitudeDeg, severity, attentionCount, otherCount, hasDdntm, label
    }
}
