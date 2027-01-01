import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("Reports for the map")
struct MapReportsTests {
    private static let view = MapArea(west: -75.543219876, south: 39.621234567, east: -73.361234567, north: 41.281234567)

    /// Answers every request with one status and keeps the addresses asked for.
    private actor Service {
        private(set) var asked: [String] = []
        let status: Int
        init(status: Int) { self.status = status }

        func answer(_ request: URLRequest) throws -> (Data, URLResponse) {
            let url = try #require(request.url)
            asked.append(url.absoluteString)
            return (Data("[]".utf8), try #require(HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)))
        }
    }

    /// Waits for the state to leave `loading`, through observation.
    private func settled(_ state: @escaping @MainActor () -> MapReports.State) async -> MapReports.State {
        while state() == .loading || state() == .notAsked {
            await withCheckedContinuation { continuation in
                withObservationTracking { _ = state() } onChange: { continuation.resume() }
            }
            await Task.yield()
        }
        return state()
    }

    @Test("The box covers the view and has at most two decimals")
    func box() {
        let asked = Self.view.withMarginInHundredths()
        #expect(asked.contains(Self.view))
        #expect(MapReports.stationsAddress(asked) == "https://aviationweather.gov/api/data/metar?bbox=39.20,-76.09,41.70,-72.81&format=json")
    }

    @Test("A closer look asks again, because a large area leaves stations out")
    func closerLook() {
        let country = MapArea(west: -110, south: 25, east: -70, north: 48)
        #expect(!country.isDetailedEnough(for: Self.view))
        #expect(Self.view.withMarginInHundredths().isDetailedEnough(for: Self.view))
    }

    @Test("A refused request is reported and not taken for clear weather")
    func refused() async {
        let service = Service(status: 400)
        let reports = MapReports(transport: { try await service.answer($0) })
        reports.refresh(visible: Self.view, wantsStations: true, wantsAdvisories: true) { _, _ in 1 }
        #expect(await settled { reports.stations } == .failed("The weather service answered with error 400"))
        #expect(await settled { reports.advisories }.hasFailed)
    }

    @Test("An unreadable response is reported")
    func unreadable() async {
        let service = Service(status: 200)
        let reports = MapReports(transport: { try await service.answer($0) })
        reports.refresh(visible: Self.view, wantsStations: false, wantsAdvisories: true) { _, _ in -1 }
        #expect(await settled { reports.advisories } == .failed("The weather service sent something unreadable"))
        #expect(reports.stations == .notAsked)
    }

    @Test("A small movement asks nothing new")
    func movement() async {
        let service = Service(status: 200)
        let reports = MapReports(transport: { try await service.answer($0) })
        let start = Date()
        reports.refresh(visible: Self.view, wantsStations: true, wantsAdvisories: false, now: start) { _, _ in 1 }
        _ = await settled { reports.stations }
        var moved = Self.view
        moved.west += 0.1
        moved.east += 0.1
        reports.refresh(visible: moved, wantsStations: true, wantsAdvisories: false, now: start + 30) { _, _ in 1 }
        #expect(await service.asked.count == 1)
    }

    @Test("A page or active setting requests only the coarse cell, even after a failure")
    func altimeterWeather() async {
        let service = Service(status: 503)
        let reports = MapReports(transport: { try await service.answer($0) })
        let area = MapArea(west: -3, south: -2, east: 4, north: 3)
        func ask(_ area: MapArea?, _ open: Bool, _ selected: Bool, _ time: TimeInterval) async {
            await reports.refreshAltimeter(area: area, pageOpen: open, selected: selected, now: time) { _, _ in 1 }
        }
        await ask(nil, true, true, 0)
        await ask(area, false, false, 1)
        await ask(Self.view, true, true, 2)
        #expect(await service.asked.isEmpty)
        await ask(area, true, false, 3)
        await ask(area, false, true, 602)
        #expect(await service.asked == [MapReports.stationsAddress(area)])
        await ask(area, false, true, 603)
        #expect(await service.asked.count == 2)
    }
}
