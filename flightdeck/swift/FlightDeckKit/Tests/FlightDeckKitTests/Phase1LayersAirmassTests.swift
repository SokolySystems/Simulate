import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("Phase 1 Layers, Airmass, Surveillance & Flight FFI")
struct Phase1LayersAirmassTests {
    @Test("LayerConfiguration JSON sync roundtrips through Rust FlightDeckSession")
    func layerConfigSyncRoundtrip() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        let payload: [String: Any] = [
            "traffic_enabled": true,
            "traffic_filter_mode": 1,
            "internet_traffic_enabled": true,
            "airspace_altitude_cap_enabled": true,
            "airspace_altitude_cap_above_ft": 3_500,
            "airport_surface_enabled": false,
            "flight_plan_route_enabled": true,
            "notices_tfr_visible": true,
            "plate_overlay_enabled": true,
            "weather_radar_enabled": true,
        ]
        let inputData = try JSONSerialization.data(withJSONObject: payload)
        controller.syncLayerConfigurationJson(inputData)

        let roundtrippedData = try #require(controller.fetchLayerConfigurationJson())
        let roundtripped = try #require(
            try JSONSerialization.jsonObject(with: roundtrippedData) as? [String: Any]
        )
        #expect((roundtripped["traffic_enabled"] as? Bool) == true)
        #expect((roundtripped["traffic_filter_mode"] as? Int) == 1)
        #expect((roundtripped["internet_traffic_enabled"] as? Bool) == true)
        #expect((roundtripped["airspace_altitude_cap_enabled"] as? Bool) == true)
        #expect((roundtripped["airspace_altitude_cap_above_ft"] as? Int) == 3_500)
        #expect((roundtripped["airport_surface_enabled"] as? Bool) == false)
        #expect((roundtripped["flight_plan_route_enabled"] as? Bool) == true)
        #expect((roundtripped["notices_tfr_visible"] as? Bool) == true)
        #expect((roundtripped["plate_overlay_enabled"] as? Bool) == true)
        #expect((roundtripped["weather_radar_enabled"] as? Bool) == true)
    }

    @Test("AWC METAR JSON ingests into Rust Airmass and exports station GeoJSON")
    func awcMetarIngestAndGeoJson() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        let obsTime = Int64(Date().timeIntervalSince1970) - 300
        let sample: [[String: Any]] = [[
            "icaoId": "KEWR",
            "obsTime": obsTime,
            "lat": 40.6925,
            "lon": -74.1687,
            "temp": 14.0,
            "dewp": 6.0,
            "wdir": 270,
            "wspd": 12,
            "visib": "10+",
            "fltCat": "VFR",
            "rawOb": "KEWR 141251Z 27012KT 10SM FEW040 14/06 A3012",
        ]]
        let data = try JSONSerialization.data(withJSONObject: sample)
        let ingested = controller.ingestAwcWeatherJson(kind: "metar", data: data)
        #expect(ingested > 0)
        #expect(controller.airmassSummary.stationReportCount >= 1)
        #expect(controller.airmassSummary.productCount >= 1)
        #expect(controller.airmassSummary.primarySource == "AWC")

        let geojsonStr = controller.airmassGeoJson()
        let geojsonData = try #require(geojsonStr.data(using: .utf8))
        let fc = try #require(try JSONSerialization.jsonObject(with: geojsonData) as? [String: Any])
        #expect((fc["type"] as? String) == "FeatureCollection")
        let features = try #require(fc["features"] as? [[String: Any]])
        #expect(!features.isEmpty)
    }

    @Test("FlightRecord upserts and binds 1:1 with Briefing in Rust FlightStore")
    func flightRecordAndBriefingBinding() {
        let defaults = UserDefaults.standard
        let previous = defaults.data(forKey: FlightDeckController.flightStoreDefaultsKey)
        defer {
            if let previous {
                defaults.set(previous, forKey: FlightDeckController.flightStoreDefaultsKey)
            } else {
                defaults.removeObject(forKey: FlightDeckController.flightStoreDefaultsKey)
            }
        }
        defaults.removeObject(forKey: FlightDeckController.flightStoreDefaultsKey)

        let controller = FlightDeckController(body: .earthWgs84Egm96)
        let record = FlightRecordModel(
            id: "flight-test-1",
            departure: "KEWR",
            destination: "KMMU",
            routeString: "KEWR SBJ KMMU",
            cruiseAltitudeFt: 4_500,
            aircraftId: "N172SP",
            status: "planned",
            updatedUtcS: Int64(Date().timeIntervalSince1970)
        )
        controller.upsertFlightRecord(record)
        #expect(controller.activeFlightRecord?.id == "flight-test-1")

        controller.bindBriefingToActiveFlight(briefingId: "briefing-abc-123")
        #expect(controller.activeFlightRecord?.id == "flight-test-1")
        #expect(controller.activeFlightRecord?.briefingId == "briefing-abc-123")
        #expect(defaults.data(forKey: FlightDeckController.flightStoreDefaultsKey) != nil)
    }

    @Test("Viewport sync, zoom-scaled Internet ADS-B radius, and custom relay URL override")
    func viewportAndInternetAdsbRelay() {
        let defaults = UserDefaults.standard
        let previousRelay = defaults.string(forKey: FlightDeckController.internetAdsbRelayUrlDefaultsKey)
        defer {
            if let previousRelay {
                defaults.set(previousRelay, forKey: FlightDeckController.internetAdsbRelayUrlDefaultsKey)
            } else {
                defaults.removeObject(forKey: FlightDeckController.internetAdsbRelayUrlDefaultsKey)
            }
        }

        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.updateMapViewport(latDeg: 40.6925, lonDeg: -74.1687, spanNm: 45.0, zoom: 9.5)
        #expect(abs(controller.mapReferenceLatitudeDeg - 40.6925) < 1e-6)
        #expect(abs(controller.mapReferenceLongitudeDeg - (-74.1687)) < 1e-6)

        controller.setInternetAdsbRelayURL("https://adsb-relay.example.com/v2")
        #expect(controller.internetAdsbRelayURL == "https://adsb-relay.example.com/v2")
        #expect(defaults.string(forKey: FlightDeckController.internetAdsbRelayUrlDefaultsKey) == "https://adsb-relay.example.com/v2")

        #expect(InternetAdsbPoller.radiusNm(forZoom: 12.0) <= InternetAdsbPoller.radiusNm(forZoom: 5.0))
        let customUrl = NetworkFeedEndpoint(relayBaseURL: "https://adsb-relay.example.com/").url(
            latitudeDeg: 40.6925,
            longitudeDeg: -74.1687,
            radiusNm: 60
        )
        #expect(customUrl?.absoluteString == "https://adsb-relay.example.com/v2/lat/40.6925/lon/-74.1687/dist/60")
    }
}
