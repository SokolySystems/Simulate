import Foundation
import flightdeck_ffiFFI

/// Flight stage controlling map & SVS weather portrayal, altitude filtering, and plate decluttering.
public enum WeatherFlightStage: UInt8, Sendable {
    case preflightPlanning = 0
    case taxiDeparture = 1
    case enrouteInflight = 2
    case terminalApproach = 3
}

extension FlightDeckController {
    /// Current monotonic `Airmass` weather snapshot revision in `flightdeck-core`.
    public func weatherSnapshotRevision() -> UInt64 {
        sessionHandle.withSession { session in
            flightdeck_session_weather_snapshot_revision(session)
        } ?? 0
    }

    /// Advances the `Airmass` weather clock so expired reports/advisories drop cleanly.
    public func advanceWeatherClock(now: Date = Date()) {
        guard primaryBody == .earth else { return }
        let before = weatherSnapshotRevision()
        let utcMs = Int64(now.timeIntervalSince1970 * 1_000.0)
        let monoMs = UInt64(max(ProcessInfo.processInfo.systemUptime * 1_000.0, 0.0))
        _ = sessionHandle.withSession { session in
            flightdeck_session_advance_weather(session, utcMs, monoMs)
        }
        let after = weatherSnapshotRevision()
        if after != before {
            weatherOverlayRevision &+= 1
        }
    }

    /// Seeds `Airmass` with preflight Leidos NGB METARs and weather advisories at lower priority
    /// than live AWC / FIS-B.
    public func ingestLeidosBriefingWeather(_ bundle: LeidosBriefingBundle) {
        guard primaryBody == .earth else { return }
        let metars: [[String: Any]] = bundle.attentionItems.compactMap { item in
            guard item.category == .metar else { return nil }
            var obj: [String: Any] = [
                "station": item.code.uppercased(),
                "rawText": item.encodedText.isEmpty ? item.plainText : item.encodedText,
                "obsMs": Int64(bundle.fetchedAt.timeIntervalSince1970 * 1_000.0),
            ]
            if let fc = item.flightCategory { obj["flightCategory"] = fc }
            if let lat = item.latitudeDeg, let lon = item.longitudeDeg {
                obj["lat"] = lat
                obj["lon"] = lon
            }
            return obj
        }
        let advisories: [[String: Any]] = bundle.attentionItems.compactMap { item in
            guard item.category == .weatherAdvisory,
                  let ring = item.geometry?.closedPolygonRingLonLat() else { return nil }
            let upperTitle = item.title.uppercased()
            let kind: String
            if upperTitle.contains("CONVECTIVE") {
                kind = "convective_sigmet"
            } else if upperTitle.contains("SIGMET") {
                kind = "sigmet"
            } else if upperTitle.contains("CENTER WEATHER") || upperTitle.contains("CWA") {
                kind = "cwa"
            } else if upperTitle.contains("G-AIRMET") {
                kind = "g_airmet"
            } else {
                kind = "airmet"
            }
            var obj: [String: Any] = [
                "id": item.id,
                "kind": kind,
                "ringLonLat": ring,
            ]
            if let alt = item.altitude {
                obj["lowerFt"] = max(alt.lowerFt ?? 0, 0)
                obj["upperFt"] = max(alt.upperFt ?? 45_000, alt.lowerFt ?? 0)
                obj["datum"] = alt.isAgl ? "agl" : "msl"
            }
            if let eff = item.effective {
                if let s = eff.start { obj["startMs"] = Int64(s.timeIntervalSince1970 * 1_000.0) }
                if let e = eff.end { obj["endMs"] = Int64(e.timeIntervalSince1970 * 1_000.0) }
            }
            return obj
        }
        guard !metars.isEmpty || !advisories.isEmpty,
              let data = try? JSONSerialization.data(withJSONObject: ["metars": metars, "advisories": advisories]),
              let json = String(data: data, encoding: .utf8) else {
            return
        }
        let utcMs = Int64(Date().timeIntervalSince1970 * 1_000.0)
        let monoMs = UInt64(max(ProcessInfo.processInfo.systemUptime * 1_000.0, 0.0))
        let accepted = sessionHandle.withSession { session in
            json.utf8CString.withUnsafeBufferPointer { buf in
                let len = max(buf.count - 1, 0)
                return buf.baseAddress.map { ptr in
                    ptr.withMemoryRebound(to: UInt8.self, capacity: len) { u8Ptr in
                        flightdeck_session_ingest_leidos_weather_json(session, u8Ptr, len, utcMs, monoMs)
                    }
                } ?? 0
            }
        } ?? 0
        if accepted > 0 {
            weatherOverlayRevision &+= 1
        }
    }

    /// Ingests AviationWeather.gov (`AWC`) JSON into `Airmass` (`internet_awc` source).
    @discardableResult
    public func ingestInternetWeatherJson(_ json: String, now: Date = Date()) -> UInt32 {
        guard primaryBody == .earth, !json.isEmpty else { return 0 }
        let utcMs = Int64(now.timeIntervalSince1970 * 1_000.0)
        let monoMs = UInt64(max(ProcessInfo.processInfo.systemUptime * 1_000.0, 0.0))
        let accepted = sessionHandle.withSession { session in
            json.utf8CString.withUnsafeBufferPointer { buf in
                let len = max(buf.count - 1, 0)
                return buf.baseAddress.map { ptr in
                    ptr.withMemoryRebound(to: UInt8.self, capacity: len) { u8Ptr in
                        flightdeck_session_ingest_internet_weather_json(session, u8Ptr, len, utcMs, monoMs)
                    }
                } ?? 0
            }
        } ?? 0
        if accepted > 0 {
            weatherOverlayRevision &+= 1
        }
        return accepted
    }

    /// Stage- and altitude-aware GeoJSON for `Airmass` weather advisories (`SIGMET`, `AIRMET`, `G-AIRMET`, `CWA`).
    public func weatherAdvisoriesGeoJson(
        stage: WeatherFlightStage,
        zoom: Double,
        hasPinnedPlate: Bool,
        allAltitudes: Bool,
        now: Date = Date()
    ) -> String {
        guard primaryBody == .earth else {
            return BriefingGeoJsonBuilder.emptyFeatureCollection
        }
        let utcMs = Int64(now.timeIntervalSince1970 * 1_000.0)
        return sessionHandle.withSession { session in
            let buf = flightdeck_session_weather_advisories_geojson(
                session,
                stage.rawValue,
                zoom,
                hasPinnedPlate,
                allAltitudes,
                utcMs
            )
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else {
                return BriefingGeoJsonBuilder.emptyFeatureCollection
            }
            return String(data: Data(bytes: ptr, count: buf.len), encoding: .utf8)
                ?? BriefingGeoJsonBuilder.emptyFeatureCollection
        } ?? BriefingGeoJsonBuilder.emptyFeatureCollection
    }

    /// Stage-aware GeoJSON for `Airmass` station weather (`METAR` / `SPECI` rings + `PIREP` markers).
    public func weatherStationsGeoJson(
        stage: WeatherFlightStage,
        zoom: Double,
        hasPinnedPlate: Bool,
        allAltitudes: Bool,
        now: Date = Date()
    ) -> String {
        guard primaryBody == .earth else {
            return BriefingGeoJsonBuilder.emptyFeatureCollection
        }
        let utcMs = Int64(now.timeIntervalSince1970 * 1_000.0)
        return sessionHandle.withSession { session in
            let buf = flightdeck_session_weather_stations_geojson(
                session,
                stage.rawValue,
                zoom,
                hasPinnedPlate,
                allAltitudes,
                utcMs
            )
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else {
                return BriefingGeoJsonBuilder.emptyFeatureCollection
            }
            return String(data: Data(bytes: ptr, count: buf.len), encoding: .utf8)
                ?? BriefingGeoJsonBuilder.emptyFeatureCollection
        } ?? BriefingGeoJsonBuilder.emptyFeatureCollection
    }

    /// Polls Internet AviationWeather.gov (`METAR` bbox + `AIRSIGMET`) and merges into `Airmass`.
    public func refreshInternetWeather(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double
    ) async {
        guard primaryBody == .earth else { return }
        let sLat = max(min(minLat, maxLat), -85.0)
        let nLat = min(max(minLat, maxLat), 85.0)
        let wLon = max(min(minLon, maxLon), -179.9)
        let eLon = min(max(minLon, maxLon), 179.9)
        guard nLat > sLat, eLon > wLon else { return }

        let metarUrl = URL(string: String(
            format: "https://aviationweather.gov/api/data/metar?bbox=%.3f,%.3f,%.3f,%.3f&format=json",
            sLat, wLon, nLat, eLon
        ))
        let advUrl = URL(string: "https://aviationweather.gov/api/data/airsigmet?format=json")

        async let metarData: Data? = Self.fetchOptionalAwcData(metarUrl)
        async let advData: Data? = Self.fetchOptionalAwcData(advUrl)
        let (mData, aData) = await (metarData, advData)

        let metarsObj = mData.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [[String: Any]] } ?? []
        let advsObj = aData.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [[String: Any]] } ?? []
        guard !metarsObj.isEmpty || !advsObj.isEmpty,
              let merged = try? JSONSerialization.data(withJSONObject: ["metars": metarsObj, "advisories": advsObj]),
              let json = String(data: merged, encoding: .utf8) else {
            return
        }
        _ = ingestInternetWeatherJson(json)
        weatherRadarUpdatedAt = Date()
    }

    private static func fetchOptionalAwcData(_ url: URL?) async -> Data? {
        guard let url else { return nil }
        var req = URLRequest(url: url)
        req.timeoutInterval = 10
        req.setValue("SokolyFlightDeck/1.0", forHTTPHeaderField: "User-Agent")
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              let http = resp as? HTTPURLResponse,
              (200...299).contains(http.statusCode) else {
            return nil
        }
        return data
    }
}
