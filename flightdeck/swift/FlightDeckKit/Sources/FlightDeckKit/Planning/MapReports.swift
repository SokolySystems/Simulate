import Foundation
import Observation

/// Airport reports and advisories for the visible part of the map.
@MainActor
@Observable
public final class MapReports {
    /// What is known about one product.
    public enum State: Equatable, Sendable {
        case notAsked
        case loading
        case received(Date)
        /// Why it could not be loaded, in words for the pilot.
        case failed(String)
    }

    /// Where a response goes; returns a negative number when it cannot be read.
    typealias Ingest = @MainActor (_ kind: String, _ data: Data) -> Int32

    public private(set) var stations = State.notAsked
    public private(set) var advisories = State.notAsked

    @ObservationIgnored private let transport: FlightWeatherLoader.Transport
    @ObservationIgnored private var lastAltimeterRequest: TimeInterval?
    @ObservationIgnored private var stationsQuery = Query()
    @ObservationIgnored private var advisoriesQuery = Query()

    /// The question asked last.
    private struct Query {
        var area: MapArea?
        var askedAt = Date.distantPast
        var isRunning = false

        /// Reports are replaced every few minutes. A failed question is repeated sooner, and none
        /// more than once a second while the map moves.
        func isDue(at now: Date, hasFailed: Bool, isAreaCovered: Bool) -> Bool {
            let age = now.timeIntervalSince(askedAt)
            guard !isRunning, age > 1 else { return false }
            return age > (hasFailed ? 20 : 120) || (!isAreaCovered && !hasFailed)
        }
    }

    init(transport: @escaping FlightWeatherLoader.Transport = FlightWeatherLoader.live) {
        self.transport = transport
    }

    /// Asks for what is shown and not held. Called for every frame of the map.
    func refresh(
        visible: MapArea, wantsStations: Bool, wantsAdvisories: Bool, now: Date = Date(),
        ingest: @escaping Ingest
    ) {
        if wantsStations, stationsQuery.isDue(
            at: now, hasFailed: stations.hasFailed, isAreaCovered: stationsQuery.area?.isDetailedEnough(for: visible) ?? false
        ) {
            let area = visible.withMarginInHundredths()
            stationsQuery = Query(area: area, askedAt: now, isRunning: true)
            if stations == .notAsked { stations = .loading }
            Task {
                stations = await load([("metar", Self.stationsAddress(area))], ingest: ingest)
                stationsQuery.isRunning = false
            }
        }
        if wantsAdvisories, advisoriesQuery.isDue(at: now, hasFailed: advisories.hasFailed, isAreaCovered: true) {
            advisoriesQuery = Query(askedAt: now, isRunning: true)
            if advisories == .notAsked { advisories = .loading }
            Task {
                advisories = await load(Self.advisoryAddresses, ingest: ingest)
                advisoriesQuery.isRunning = false
            }
        }
    }

    /// Independent of the map layers, pan, zoom and selected airport. Charge failed
    /// attempts to the same uptime budget, including across sheet re-openings.
    func refreshAltimeter(
        area: MapArea?, pageOpen: Bool, selected: Bool,
        now: TimeInterval = ProcessInfo.processInfo.systemUptime, ingest: @escaping Ingest
    ) async {
        guard pageOpen || selected, let area,
              area.south < area.north, area.west < area.east,
              area.south >= -90, area.north <= 90, area.west >= -180, area.east <= 180,
              [area.south, area.west, area.north, area.east].allSatisfy({ $0.rounded() == $0 }),
              lastAltimeterRequest.map({ now - $0 >= 600 }) ?? true else { return }
        lastAltimeterRequest = now
        _ = await load([("metar", Self.stationsAddress(area))], ingest: ingest)
    }

    private func load(_ products: [(kind: String, address: String)], ingest: Ingest) async -> State {
        for product in products {
            guard let url = URL(string: product.address) else { return .failed("The weather service has no such address") }
            var request = URLRequest(url: url, timeoutInterval: 15)
            request.setValue("FlightPlanning/1.0", forHTTPHeaderField: "User-Agent")
            guard let (data, response) = try? await transport(request) else {
                return .failed("The weather service could not be reached")
            }
            switch (response as? HTTPURLResponse)?.statusCode {
            case 200: guard ingest(product.kind, data) >= 0 else { return .failed("The weather service sent something unreadable") }
            // Nothing to report in this area.
            case 204: continue
            case let status: return .failed("The weather service answered with error \(status ?? 0)")
            }
        }
        return .received(Date())
    }

    private static let service = "https://aviationweather.gov/api/data/"
    private static let advisoryAddresses = [
        (kind: "sigmet", address: service + "airsigmet?format=json"),
        (kind: "airmet", address: service + "gairmet?format=json"),
    ]

    static func stationsAddress(_ area: MapArea) -> String {
        let corners = [area.south, area.west, area.north, area.east]
            .map { String(format: "%.2f", locale: Locale(identifier: "en_US_POSIX"), $0) }
        return service + "metar?bbox=\(corners.joined(separator: ","))&format=json"
    }
}

public extension MapReports.State {
    var hasFailed: Bool {
        if case .failed = self { true } else { false }
    }
}

extension MapArea {
    /// A quarter more on every side, so that small movements need no new question. Rounded
    /// outward to hundredths, because the service refuses a box with many decimals.
    func withMarginInHundredths() -> MapArea {
        let sideways = (east - west) / 4
        let upward = (north - south) / 4
        return MapArea(
            west: max(((west - sideways) * 100).rounded(.down) / 100, -180),
            south: max(((south - upward) * 100).rounded(.down) / 100, -90),
            east: min(((east + sideways) * 100).rounded(.up) / 100, 180),
            north: min(((north + upward) * 100).rounded(.up) / 100, 90)
        )
    }

    /// True when a response for this area serves `visible`. The service leaves out stations in a
    /// large area, so zooming in needs a new one.
    func isDetailedEnough(for visible: MapArea) -> Bool {
        contains(visible) && (east - west) < 4 * (visible.east - visible.west)
    }
}

extension FlightDeckController {
    /// The session supplies whole-degree bounds only when a position is usable.
    public func refreshAltimeterWeather(pageOpen: Bool) async {
        guard celestialBody.isEarthWgs84, let tape = hudAltimetry else { return }
        await mapReports.refreshAltimeter(area: tape.weatherArea, pageOpen: pageOpen, selected: tape.setting != nil) { [weak self] kind, data in
            self?.ingestAwcWeatherJson(kind: kind, data: data) ?? 0
        }
    }

    /// Keeps the reports for the visible part of the map current.
    public func refreshMapReports(visible: MapArea, wantsStations: Bool, wantsAdvisories: Bool) {
        guard celestialBody.isEarthWgs84 else { return }
        mapReports.refresh(visible: visible, wantsStations: wantsStations, wantsAdvisories: wantsAdvisories) { [weak self] kind, data in
            self?.ingestAwcWeatherJson(kind: kind, data: data) ?? 0
        }
    }
}
