import Foundation

/// A runway closure parsed from a RWY NOTAM (design-briefing-map §5.2).
/// Parsing, UTC window evaluation, and runway geometry placement live in Rust `flightdeck-briefing`.
public struct BriefingRunwayClosure: Equatable, Sendable {
    public enum Extent: Equatable, Sendable {
        case whole
        /// The closed length from the runway end on `side` (`N`, `SW`, …).
        case partial(side: String, lengthFt: Int)
        /// Closed every day between these UTC minutes of the day (end may wrap past midnight).
        case daily(startMinute: Int, endMinute: Int)
        /// A partial closure that applies only during a daily window (`N 650FT CLSD DLY 1200-2000`).
        case partialDaily(side: String, lengthFt: Int, startMinute: Int, endMinute: Int)
    }

    public let itemId: String
    public let airport: String
    public let endA: String
    public let endB: String
    public let extent: Extent

    public static func parse(_ item: BriefingAttentionItem) -> BriefingRunwayClosure? {
        BriefingRustBridge.parseRunwayClosures([item]).first
    }

    /// For a daily closure: is the runway closed at `date` (UTC time of day)?
    public func isClosed(at date: Date) -> Bool {
        let dummy = SurveyedRunwaySegment(
            endA: endA, lonA: -74.0, latA: 40.0,
            endB: endB, lonB: -74.01, latB: 40.01,
            lengthM: 1_500.0,
            widthM: 30.0
        )
        return line(on: dummy, departure: date).map { !$0.scheduled } ?? true
    }

    /// `06` and `6`, `24L` and `24L` are the same runway end.
    static func sameEnd(_ x: String, _ y: String) -> Bool {
        BriefingRustBridge.sameRunwayEnd(x, y)
    }

    /// The surveyed runway this closure names, ends in either order.
    public func segment(in runways: [SurveyedRunwaySegment]) -> SurveyedRunwaySegment? {
        runways.first {
            (Self.sameEnd($0.endA, endA) && Self.sameEnd($0.endB, endB))
                || (Self.sameEnd($0.endA, endB) && Self.sameEnd($0.endB, endA))
        }
    }

    /// Where to draw it on `seg` at `departure`, or nil when nothing should be drawn.
    public func line(on seg: SurveyedRunwaySegment, departure: Date) -> BriefingRunwayClosureLine? {
        BriefingRustBridge.runwayClosureLine(closure: self, segment: seg, departure: departure)
    }
}

/// A closure placed on the map.
public struct BriefingRunwayClosureLine: Codable, Equatable, Sendable {
    public let itemId: String
    public let lonA: Double
    public let latA: Double
    public let lonB: Double
    public let latB: Double
    /// X marks on both ends (the whole runway is closed now).
    public let markEnds: Bool
    /// Closed at other hours, open at the planned departure: amber dashed, no X.
    public let scheduled: Bool

    public init(
        itemId: String, lonA: Double, latA: Double, lonB: Double, latB: Double,
        markEnds: Bool = true, scheduled: Bool = false
    ) {
        self.itemId = itemId
        self.lonA = lonA
        self.latA = latA
        self.lonB = lonB
        self.latB = latB
        self.markEnds = markEnds
        self.scheduled = scheduled
    }
}
