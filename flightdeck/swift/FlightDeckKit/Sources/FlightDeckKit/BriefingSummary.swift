import Foundation

/// What the result bar and the briefing panel show for one briefing (design-briefing-map §5.1,
/// §5.3, §7.2). Pure: built from a bundle plus the current time and route, so it can be tested.
public struct BriefingSummary: Equatable, Sendable {
    /// The five result-bar states (§5.1). Only `.normal` may show counts in colour and only
    /// `.normal` may say "no closures"; the stale states grey the counts and never make a
    /// negative claim.
    public enum State: Equatable, Sendable {
        case fetching
        case normal
        case failed(String)
        case stale(minutes: Int)
        case routeChanged
    }

    /// One airport or region group in the panel, in route order (§5.3).
    public struct Group: Equatable, Sendable, Identifiable {
        public enum Kind: Int, Comparable, Sendable {
            case departure, enroute, destination, other
            public static func < (a: Kind, b: Kind) -> Bool { a.rawValue < b.rawValue }
        }

        public let id: String
        public let kind: Kind
        public let title: String
        /// Warning and caution items: always listed one by one (§5.7 invariant).
        public let attention: [BriefingAttentionItem]
        /// Advisory and info items: folded into one line until the pilot opens it.
        public let other: [BriefingAttentionItem]

        /// `TWY 8 · OBST 20 · …` for the folded line, most frequent first.
        public var otherBreakdown: String {
            var counts: [String: Int] = [:]
            for item in other { counts[Self.label(item), default: 0] += 1 }
            return counts.sorted { $0.value != $1.value ? $0.value > $1.value : $0.key < $1.key }
                .map { "\($0.key) \($0.value)" }
                .joined(separator: " · ")
        }

        private static func label(_ item: BriefingAttentionItem) -> String {
            if let kw = item.notamKeyword { return kw }
            switch item.category {
            case .metar: return "METAR"
            case .taf: return "TAF"
            case .pirep: return "PIREP"
            case .weatherAdvisory: return "WX"
            case .tfr: return "TFR"
            default: return "NOTAM"
            }
        }
    }

    public let state: State
    public let title: String
    public let fetchedAt: Date?
    public let warningCount: Int
    public let cautionCount: Int
    public let advisoryCount: Int
    /// Leidos `ddntm` lists closed / unsafe items at the departure and destination only.
    public let closedUnsafeCount: Int
    /// Departure and destination flight categories from their METARs (`VFR`, `IFR`, …).
    public let departureCategory: String?
    public let destinationCategory: String?
    public let departureAirport: String?
    public let destinationAirport: String?
    public let groups: [Group]

    /// Briefings older than this are stale (§5.1, tentative).
    public static let staleAfter: TimeInterval = 60 * 60

    public static func fetching(title: String = "Getting briefing…") -> BriefingSummary {
        BriefingSummary(state: .fetching, title: title)
    }

    public static func failed(_ message: String) -> BriefingSummary {
        BriefingSummary(state: .failed(message), title: "Briefing failed")
    }

    private init(state: State, title: String) {
        self.state = state
        self.title = title
        fetchedAt = nil
        warningCount = 0
        cautionCount = 0
        advisoryCount = 0
        closedUnsafeCount = 0
        departureCategory = nil
        destinationCategory = nil
        departureAirport = nil
        destinationAirport = nil
        groups = []
    }

    /// - Parameters:
    ///   - currentRoute: `(departure, destination)` of the flight plan now; nil when there is none.
    ///     A briefing for another route is `.routeChanged`.
    public init(
        bundle: LeidosBriefingBundle,
        now: Date,
        currentRoute: (String, String)?,
        itemFilters: Set<BriefingItemFilter> = Set(BriefingItemFilter.allCases)
    ) {
        let items = bundle.attentionItems
        let routeEnds: (String, String)?
        if case let .route(dep, dest, _, _) = bundle.kind { routeEnds = (dep, dest) } else { routeEnds = nil }

        let age = now.timeIntervalSince(bundle.fetchedAt)
        if let routeEnds, let currentRoute,
           !LeidosNgbParser.sameAirport(routeEnds.0, currentRoute.0) || !LeidosNgbParser.sameAirport(routeEnds.1, currentRoute.1) {
            state = .routeChanged
        } else if age > Self.staleAfter {
            state = .stale(minutes: Int(age / 60))
        } else {
            state = .normal
        }
        title = routeEnds.map { "\($0.0)→\($0.1)" } ?? bundle.kind.displayTitle
        fetchedAt = bundle.fetchedAt
        warningCount = items.filter { $0.severity == .warning }.count
        cautionCount = items.filter { $0.severity == .caution }.count
        advisoryCount = items.filter { $0.severity == .advisory }.count
        closedUnsafeCount = items.filter { item in
            if item.category == .closedUnsafeNotam { return true }
            guard let dep = routeEnds?.0, let dest = routeEnds?.1 else { return false }
            guard let closure = BriefingRunwayClosure.parse(item) else { return false }
            return LeidosNgbParser.sameAirport(closure.airport, dep)
                || LeidosNgbParser.sameAirport(closure.airport, dest)
        }.count
        func category(_ airport: String?) -> String? {
            guard let airport else { return nil }
            return items.first { $0.category == .metar && LeidosNgbParser.sameAirport($0.code, airport) }?.flightCategory
        }
        departureAirport = routeEnds?.0
        destinationAirport = routeEnds?.1
        departureCategory = category(routeEnds?.0)
        destinationCategory = category(routeEnds?.1)
        // Counts always describe the whole briefing; the chips only narrow the list.
        groups = Self.group(
            items.filter { itemFilters.contains(BriefingItemFilter.of($0)) },
            departure: routeEnds?.0, destination: routeEnds?.1
        )
    }

    /// Groups by airport (NOTAM location / station), departure first and destination last,
    /// en-route airports and areas in between, items without a location in "Other".
    static func group(_ items: [BriefingAttentionItem], departure: String?, destination: String?) -> [Group] {
        var byKey: [String: [BriefingAttentionItem]] = [:]
        var order: [String] = []
        for item in items {
            let key = groupKey(item, departure: departure, destination: destination)
            if byKey[key] == nil { order.append(key) }
            byKey[key, default: []].append(item)
        }
        let groups: [Group] = order.compactMap { key in
            guard let members = byKey[key] else { return nil }
            let sorted = members.sorted { $0.severity != $1.severity ? $0.severity < $1.severity : $0.title < $1.title }
            let kind: Group.Kind
            if key == "dep" { kind = .departure } else if key == "dest" { kind = .destination } else if key == "other" { kind = .other } else { kind = .enroute }
            let title: String = switch kind {
            case .departure: "Departure · \(departure ?? "")"
            case .destination: "Destination · \(destination ?? "")"
            case .other: "Other (no position)"
            case .enroute: key
            }
            return Group(
                id: key, kind: kind, title: title,
                attention: sorted.filter { $0.severity <= .caution },
                other: sorted.filter { $0.severity > .caution }
            )
        }
        return groups.sorted { a, b in
            if a.kind != b.kind { return a.kind < b.kind }
            // Worse groups first among en-route airports, then alphabetical.
            let wa = a.attention.first?.severity ?? .info, wb = b.attention.first?.severity ?? .info
            if a.attention.isEmpty != b.attention.isEmpty { return !a.attention.isEmpty }
            if wa != wb { return wa < wb }
            return a.title < b.title
        }
    }

    static func groupKey(_ item: BriefingAttentionItem, departure: String?, destination: String?) -> String {
        if item.sections.contains("ntmdep") { return "dep" }
        if item.sections.contains("ntmdest") { return "dest" }
        let code = item.code
        if let departure, LeidosNgbParser.sameAirport(code, departure) { return "dep" }
        if let destination, LeidosNgbParser.sameAirport(code, destination) { return "dest" }
        guard item.hasLocation else { return "other" }
        switch item.category {
        case .notam, .closedUnsafeNotam, .unclassified, .metar, .taf:
            return BriefingGeoJsonBuilder.airportKey(code)
        case .tfr: return "TFR"
        case .weatherAdvisory, .pirep: return "Weather"
        }
    }

    /// The group an airport badge opens (§5.3: tapping a badge jumps to that airport's group).
    public func groupId(forAirport airport: String) -> String? {
        let key = BriefingGeoJsonBuilder.airportKey(airport)
        if let dep = departureAirport, BriefingGeoJsonBuilder.airportKey(dep) == key { return "dep" }
        if let dest = destinationAirport, BriefingGeoJsonBuilder.airportKey(dest) == key { return "dest" }
        return groups.first { $0.id == key }?.id
    }

    /// `No closures at departure or destination (Leidos)` — only in `.normal` (§5.1).
    public var closureLine: String? {
        guard state == .normal else { return nil }
        if closedUnsafeCount == 0 { return "No closures at departure or destination (Leidos)" }
        return "\(closedUnsafeCount) closed / unsafe"
    }
}
