import Foundation
import QuartzCore
import flightdeck_ffiFFI

extension FlightDeckController {
    /// UserDefaults key persisting the configurable Internet ADS-B relay URL (optional).
    public static let internetAdsbRelayUrlDefaultsKey = "sokoly.flightdeck.internetAdsbRelayUrl"
    /// UserDefaults key persisting the `FlightStore` JSON across launches.
    public static let flightStoreDefaultsKey = "sokoly.flightdeck.flightStore.v1"

    /// Updates both Rust viewport/zoom context AND Dual-Zone Internet ADS-B viewport polling.
    public func updateMapViewport(latDeg: Double, lonDeg: Double, spanNm: Double, zoom: Double) {
        guard latDeg.isFinite, lonDeg.isFinite else { return }
        mapReferenceLatitudeDeg = latDeg
        mapReferenceLongitudeDeg = lonDeg
        _ = sessionHandle.withSession { session in
            flightdeck_set_map_viewport(session, latDeg, lonDeg, spanNm, Float(zoom))
        }
        let own = latestFrame?.ownship
        let ownLat = (own?.gnssValid == true) ? own?.latitudeDeg : nil
        let ownLon = (own?.gnssValid == true) ? own?.longitudeDeg : nil
        internetAdsbPoller?.updateOwnshipCenter(latitudeDeg: ownLat, longitudeDeg: ownLon, radiusNm: 40)
        internetAdsbPoller?.updateViewport(
            latitudeDeg: latDeg,
            longitudeDeg: lonDeg,
            zoom: zoom,
            isActive: internetAdsbEnabled && celestialBody.isEarthWgs84
        )
    }

    /// Configures and persists an optional custom readsb relay URL (`nil` uses `adsb.lol` -> `adsb.fi`).
    public func setInternetAdsbRelayURL(_ urlString: String?) {
        let trimmed = urlString?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        internetAdsbRelayURL = trimmed
        UserDefaults.standard.set(trimmed, forKey: Self.internetAdsbRelayUrlDefaultsKey)
        internetAdsbPoller?.setRelayBaseURL(trimmed.isEmpty ? nil : trimmed)
    }

    /// Pushes serialized `LayerConfiguration` JSON into the Rust `FlightDeckSession`.
    public func syncLayerConfigurationJson(_ jsonData: Data) {
        guard !jsonData.isEmpty else { return }
        _ = sessionHandle.withSession { session in
            jsonData.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                _ = flightdeck_set_layers_json(session, ptr, jsonData.count)
            }
        }
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        _ = stepPadFrame(nowMs: nowMs, forcePublishUi: true)
        refreshPanelAndSurveillanceStatus(includeDiscovery: false)
    }

    /// Reads canonical `LayerConfiguration` JSON directly from the Rust `FlightDeckSession`.
    public func fetchLayerConfigurationJson() -> Data? {
        sessionHandle.withSession { session in
            let buf = flightdeck_get_layers_json(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
    }

    /// Ingests an AWC JSON payload (`"metar"`, `"taf"`, `"sigmet"`, `"airmet"`) into Rust `Airmass`.
    @discardableResult
    public func ingestAwcWeatherJson(kind: String, data: Data) -> Int32 {
        guard !data.isEmpty, celestialBody.isEarthWgs84 else { return 0 }
        let kindBytes = Array(kind.utf8)
        let nowUtcS = Int64(Date().timeIntervalSince1970)
        let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
        let count: Int32 = sessionHandle.withSession { session in
            kindBytes.withUnsafeBufferPointer { kBuf in
                data.withUnsafeBytes { rawBuf in
                    let dPtr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                    return flightdeck_airmass_ingest_awc_json(
                        session,
                        kBuf.baseAddress,
                        kindBytes.count,
                        dPtr,
                        data.count,
                        nowUtcS,
                        nowMs
                    )
                }
            }
        } ?? -1
        if count > 0 {
            airmassSummary = readAirmassSummary()
            airmassOverlayRevision &+= 1
        }
        return count
    }

    /// Reads unified RFC 7946 GeoJSON from Rust `AirmassCoordinator`.
    public func airmassGeoJson() -> String {
        let data: Data? = sessionHandle.withSession { session in
            let buf = flightdeck_airmass_geojson(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
        guard let data, let text = String(data: data, encoding: .utf8) else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        return text
    }

    /// Reads `AirmassSummaryModel` directly from Rust `flightdeck_airmass_summary_json`.
    public func readAirmassSummary() -> AirmassSummaryModel {
        let data: Data? = sessionHandle.withSession { session in
            let buf = flightdeck_airmass_summary_json(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
        guard let data,
              let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return AirmassSummaryModel()
        }
        return AirmassSummaryModel(
            productCount: (obj["product_count"] as? Int) ?? 0,
            stationReportCount: (obj["station_report_count"] as? Int) ?? 0,
            advisoryCount: (obj["advisory_count"] as? Int) ?? 0,
            lastUpdatedUtcS: (obj["last_updated_utc_s"] as? NSNumber)?.int64Value ?? 0,
            primarySource: (obj["primary_source"] as? String) ?? "Planned"
        )
    }

    /// Upserts a `FlightRecordModel` into Rust `FlightStore` and persists the store in `UserDefaults`.
    public func upsertFlightRecord(_ record: FlightRecordModel) {
        guard let jsonData = try? JSONEncoder().encode(record) else { return }
        let updatedData: Data? = sessionHandle.withSession { session in
            jsonData.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                let buf = flightdeck_flight_upsert_json(session, ptr, jsonData.count)
                defer { flightdeck_byte_buffer_free(buf) }
                guard let outPtr = buf.ptr, buf.len > 0 else { return nil }
                return Data(bytes: outPtr, count: buf.len)
            }
        } ?? nil
        if let updatedData {
            UserDefaults.standard.set(updatedData, forKey: Self.flightStoreDefaultsKey)
            activeFlightRecord = record
        }
    }

    /// Ensures an active `FlightRecord` exists for the current flight plan and binds `briefingId` 1:1.
    public func bindBriefingToActiveFlight(briefingId: String) {
        let dep = flightPlanWaypoints.first?.ident
        let dest = flightPlanWaypoints.count >= 2 ? flightPlanWaypoints.last?.ident : nil
        let routeStr = flightPlanWaypoints.map(\.ident).joined(separator: " ")
        var record = activeFlightRecord ?? FlightRecordModel(
            departure: dep,
            destination: dest,
            routeString: routeStr,
            cruiseAltitudeFt: plannedCruiseAltitudeFt,
            aircraftId: selectedAircraft.tailNumber,
            briefingId: briefingId
        )
        record.departure = dep ?? record.departure
        record.destination = dest ?? record.destination
        record.routeString = routeStr
        record.cruiseAltitudeFt = plannedCruiseAltitudeFt
        record.briefingId = briefingId
        record.updatedUtcS = Int64(Date().timeIntervalSince1970)
        upsertFlightRecord(record)

        let fidBytes = Array(record.id.utf8)
        let bidBytes = Array(briefingId.utf8)
        _ = sessionHandle.withSession { session in
            fidBytes.withUnsafeBufferPointer { fBuf in
                bidBytes.withUnsafeBufferPointer { bBuf in
                    _ = flightdeck_flight_bind_briefing(
                        session,
                        fBuf.baseAddress,
                        fidBytes.count,
                        bBuf.baseAddress,
                        bidBytes.count
                    )
                }
            }
        }
        persistFlightStoreSnapshot()
    }

    /// Restores any saved `FlightStore` JSON from `UserDefaults` into Rust at controller init.
    func restoreSavedFlightStoreIfPresent() {
        if let savedRelay = UserDefaults.standard.string(forKey: Self.internetAdsbRelayUrlDefaultsKey),
           !savedRelay.isEmpty {
            internetAdsbRelayURL = savedRelay
            internetAdsbPoller?.setRelayBaseURL(savedRelay)
        }
        guard let storeData = UserDefaults.standard.data(forKey: Self.flightStoreDefaultsKey),
              !storeData.isEmpty else { return }
        _ = sessionHandle.withSession { session in
            storeData.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                _ = flightdeck_flights_restore_json(session, ptr, storeData.count)
            }
        }
        refreshActiveFlightFromRust()
    }

    private func persistFlightStoreSnapshot() {
        let data: Data? = sessionHandle.withSession { session in
            let buf = flightdeck_flights_json(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
        if let data {
            UserDefaults.standard.set(data, forKey: Self.flightStoreDefaultsKey)
        }
    }

    private func refreshActiveFlightFromRust() {
        let data: Data? = sessionHandle.withSession { session in
            let buf = flightdeck_flights_json(session)
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else { return nil }
            return Data(bytes: ptr, count: buf.len)
        } ?? nil
        guard let data,
              let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let activeId = obj["active_flight_id"] as? String,
              let flightsArr = obj["flights"] as? [[String: Any]],
              let rawActive = flightsArr.first(where: { ($0["id"] as? String) == activeId }),
              let rawData = try? JSONSerialization.data(withJSONObject: rawActive),
              let decoded = try? JSONDecoder().decode(FlightRecordModel.self, from: rawData) else {
            return
        }
        activeFlightRecord = decoded
    }
}
