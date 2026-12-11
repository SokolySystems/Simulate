import Foundation

/// Parses live Leidos `ngbweatherBriefing` JSON into typed map hazards, weather items, and GeoJSON.
public enum LeidosNgbParser {
    /// Extracts prioritized `BriefingAttentionItem`s from a Leidos `ngbweatherBriefing` JSON object.
    public static func parseAttentionItems(from ngb: [String: Any]) -> [BriefingAttentionItem] {
        var items: [BriefingAttentionItem] = []
        var seenIds = Set<String>()

        func appendUnique(_ item: BriefingAttentionItem) {
            if seenIds.insert(item.id).inserted {
                items.append(item)
            }
        }

        parseTfrs(from: ngb["tfr"] as? [String: Any], into: appendUnique)
        parseClosedUnsafeNotams(from: ngb["ddntm"] as? [String: Any], into: appendUnique)
        parseSectionedNotams(from: ngb["ntmdep"] as? [String: Any], prefix: "DEP", into: appendUnique)
        parseSectionedNotams(from: ngb["ntmdest"] as? [String: Any], prefix: "DEST", into: appendUnique)
        parseSectionedNotams(from: ngb["ntmaltn1"] as? [String: Any], prefix: "ALTN1", into: appendUnique)
        parseSectionedNotams(from: ngb["ntmaltn2"] as? [String: Any], prefix: "ALTN2", into: appendUnique)

        for (sectionKey, listKey, label) in [
            ("ntmrwytwyapronadfdc", "rwyTwyApronAdFdcNotam", "RWY/TWY"),
            ("ntmairspace", "airspaceNotam", "AIRSPACE"),
            ("ntmsua", "specialUseAirspaceNotam", "SUA"),
            ("ntmnav", "navigationNotam", "NAV"),
            ("ntmcom", "communicationNotam", "COM"),
            ("ntmsvc", "serviceNotam", "SVC"),
            ("ntmgenfdc", "generalFdcNotam", "FDC"),
        ] {
            parseFlatNotamSection(
                from: ngb[sectionKey] as? [String: Any],
                listKey: listKey,
                fallbackTitle: label,
                into: appendUnique
            )
        }

        parseWeatherAdvisories(from: ngb, into: appendUnique)
        parsePireps(from: ngb["uua"] as? [String: Any], isUrgent: true, into: appendUnique)
        parsePireps(from: ngb["pirep"] as? [String: Any], isUrgent: false, into: appendUnique)
        parseMetars(from: ngb["metar"] as? [String: Any], into: appendUnique)
        parseTafs(from: ngb["taf"] as? [String: Any], into: appendUnique)

        return items.sorted { lhs, rhs in
            if lhs.severity != rhs.severity {
                return lhs.severity < rhs.severity
            }
            return lhs.title < rhs.title
        }
    }

    // MARK: - Section Parsers

    private static func parseTfrs(
        from section: [String: Any]?,
        into emit: (BriefingAttentionItem) -> Void
    ) {
        guard let section,
              (section["isEmpty"] as? Bool) != true,
              let list = section["temporaryFlightRestrictionList"] as? [[String: Any]] else {
            return
        }
        for (idx, raw) in list.enumerated() {
            let record = raw["notamRecord"] as? [String: Any]
            let geom = parseGeometry(raw["geometry"] as? [String: Any])
                ?? parseGeometry(record?["geometry"] as? [String: Any])
            let center = centroid(of: geom)
            let number = (record?["notamNumber"] as? String)
                ?? (raw["notamNumber"] as? String)
                ?? (raw["notamId"] as? String)
                ?? "TFR #\(idx + 1)"
            let plain = decodeHtmlEntities(
                (record?["notamTextPlainText"] as? String)
                    ?? (record?["plainText"] as? String)
                    ?? (raw["plainText"] as? String)
                    ?? (raw["text"] as? String)
                    ?? "Temporary Flight Restriction"
            )
            let encoded = decodeHtmlEntities(
                (record?["encodedText"] as? String)
                    ?? (raw["encodedText"] as? String)
                    ?? plain
            )
            let altRange = formatAltitudeRange(raw["altitudeRange"] as? [String: Any])

            emit(
                BriefingAttentionItem(
                    id: "tfr-\(idx)-\(number)",
                    category: .tfr,
                    severity: .warning,
                    code: number,
                    title: "TFR \(number)",
                    summary: truncated(plain, maxChars: 180),
                    encodedText: encoded,
                    plainText: plain,
                    flightCategory: nil,
                    latitudeDeg: center?.0,
                    longitudeDeg: center?.1,
                    geometry: geom,
                    altitudeLabel: altRange
                )
            )
        }
    }

    private static func parseClosedUnsafeNotams(
        from section: [String: Any]?,
        into emit: (BriefingAttentionItem) -> Void
    ) {
        guard let section,
              (section["isEmpty"] as? Bool) != true,
              let groups = section["closedUnsafeNotam"] as? [[String: Any]] else {
            return
        }
        for group in groups {
            let loc = (group["location"] as? String) ?? ""
            guard let records = group["notamRecord"] as? [[String: Any]] else { continue }
            for (idx, rec) in records.enumerated() {
                emit(notamItem(
                    from: rec,
                    category: .closedUnsafeNotam,
                    severity: .warning,
                    fallbackCode: loc,
                    idPrefix: "ddntm-\(loc)-\(idx)"
                ))
            }
        }
    }

    private static func parseSectionedNotams(
        from section: [String: Any]?,
        prefix: String,
        into emit: (BriefingAttentionItem) -> Void
    ) {
        guard let section,
              (section["isEmpty"] as? Bool) != true,
              let sections = section["notamSection"] as? [[String: Any]] else {
            return
        }
        for sec in sections {
            let heading = (sec["sectionHeading"] as? String) ?? prefix
            guard let records = sec["notamRecord"] as? [[String: Any]] else { continue }
            for (idx, rec) in records.enumerated() {
                let isClosure = isRunwayOrClosureNotam(rec)
                emit(notamItem(
                    from: rec,
                    category: isClosure ? .closedUnsafeNotam : .notam,
                    severity: isClosure ? .warning : .caution,
                    fallbackCode: heading,
                    idPrefix: "\(prefix)-\(heading)-\(idx)"
                ))
            }
        }
    }

    private static func parseFlatNotamSection(
        from section: [String: Any]?,
        listKey: String,
        fallbackTitle: String,
        into emit: (BriefingAttentionItem) -> Void
    ) {
        guard let section,
              (section["isEmpty"] as? Bool) != true,
              let records = section[listKey] as? [[String: Any]] else {
            return
        }
        for (idx, rec) in records.enumerated() {
            let isClosure = isRunwayOrClosureNotam(rec)
            emit(notamItem(
                from: rec,
                category: isClosure ? .closedUnsafeNotam : .notam,
                severity: isClosure ? .warning : .caution,
                fallbackCode: fallbackTitle,
                idPrefix: "\(listKey)-\(idx)"
            ))
        }
    }

    private static func notamItem(
        from rec: [String: Any],
        category: BriefingHazardCategory,
        severity: BriefingSeverity,
        fallbackCode: String,
        idPrefix: String
    ) -> BriefingAttentionItem {
        let loc = (rec["notamLocation"] as? String) ?? fallbackCode
        let num = (rec["notamNumber"] as? String) ?? ""
        let plain = decodeHtmlEntities(
            (rec["notamTextPlainText"] as? String)
                ?? (rec["plainText"] as? String)
                ?? (rec["encodedText"] as? String)
                ?? "NOTAM"
        )
        let encoded = decodeHtmlEntities(
            (rec["notamTextEncoded"] as? String)
                ?? (rec["encodedText"] as? String)
                ?? plain
        )
        let geom = parseGeometry(rec["geometry"] as? [String: Any])
        let center = centroid(of: geom)
        let title = num.isEmpty ? "\(loc) NOTAM" : "\(loc) · \(num)"
        return BriefingAttentionItem(
            id: "\(idPrefix)-\(loc)-\(num)",
            category: category,
            severity: severity,
            code: loc,
            title: title,
            summary: truncated(plain, maxChars: 170),
            encodedText: encoded,
            plainText: plain,
            latitudeDeg: center?.0,
            longitudeDeg: center?.1,
            geometry: geom
        )
    }

    private static func parseWeatherAdvisories(
        from ngb: [String: Any],
        into emit: (BriefingAttentionItem) -> Void
    ) {
        let keys: [(String, String, BriefingSeverity)] = [
            ("wst", "Convective SIGMET", .warning),
            ("ws", "SIGMET", .warning),
            ("cwa", "Center Weather Advisory", .caution),
            ("gicing", "G-AIRMET Icing", .caution),
            ("gifr", "G-AIRMET IFR", .caution),
            ("gturblo", "G-AIRMET Low Turb", .caution),
            ("gturbhigh", "G-AIRMET High Turb", .caution),
            ("gmtnobscn", "G-AIRMET Mtn Obscn", .caution),
            ("gllws", "G-AIRMET LLWS", .caution),
            ("gwindsgt30", "G-AIRMET Surface Winds >30kt", .caution),
            ("icing", "AIRMET Icing", .caution),
            ("ifr", "AIRMET IFR", .caution),
            ("turbolo", "AIRMET Low Turb", .caution),
            ("turbohigh", "AIRMET High Turb", .caution),
            ("mtnobscn", "AIRMET Mtn Obscn", .caution),
            ("llws", "AIRMET LLWS", .caution),
        ]

        for (sectionKey, label, severity) in keys {
            guard let section = ngb[sectionKey] as? [String: Any],
                  (section["isEmpty"] as? Bool) != true else {
                continue
            }
            for (_, value) in section {
                guard let list = value as? [[String: Any]] else { continue }
                for (idx, entry) in list.enumerated() {
                    let geom = parseGeometry(entry["geometry"] as? [String: Any])
                    let center = centroid(of: geom)
                    let text = extractAdvisoryText(from: entry)
                    let code = (entry["series"] as? String)
                        ?? (entry["id"] as? String)
                        ?? (entry["hazard"] as? String)
                        ?? sectionKey.uppercased()
                    emit(
                        BriefingAttentionItem(
                            id: "wx-\(sectionKey)-\(idx)-\(code)",
                            category: .weatherAdvisory,
                            severity: severity,
                            code: code,
                            title: "\(label) \(code)",
                            summary: truncated(text.isEmpty ? label : text, maxChars: 170),
                            encodedText: text,
                            plainText: text,
                            latitudeDeg: center?.0,
                            longitudeDeg: center?.1,
                            geometry: geom
                        )
                    )
                }
            }
        }
    }

    private static func parsePireps(
        from section: [String: Any]?,
        isUrgent: Bool,
        into emit: (BriefingAttentionItem) -> Void
    ) {
        guard let section, (section["isEmpty"] as? Bool) != true else { return }
        for (_, value) in section {
            guard let list = value as? [[String: Any]] else { continue }
            for (idx, entry) in list.enumerated() {
                let rawText = decodeHtmlEntities(
                    (entry["rawText"] as? String)
                        ?? (entry["plainText"] as? String)
                        ?? (entry["encodedText"] as? String)
                        ?? (entry["text"] as? String)
                        ?? "Pilot Report"
                )
                let geom = parseGeometry(entry["geometry"] as? [String: Any])
                let center = centroid(of: geom)
                let code = (entry["location"] as? String) ?? (isUrgent ? "UUA" : "UA")
                emit(
                    BriefingAttentionItem(
                        id: "pirep-\(isUrgent ? "uua" : "ua")-\(idx)-\(code)",
                        category: .pirep,
                        severity: isUrgent ? .warning : .advisory,
                        code: code,
                        title: isUrgent ? "Urgent PIREP (\(code))" : "PIREP (\(code))",
                        summary: truncated(rawText, maxChars: 170),
                        encodedText: rawText,
                        plainText: rawText,
                        latitudeDeg: center?.0,
                        longitudeDeg: center?.1,
                        geometry: geom
                    )
                )
            }
        }
    }

    private static func parseMetars(
        from section: [String: Any]?,
        into emit: (BriefingAttentionItem) -> Void
    ) {
        guard let section,
              (section["isEmpty"] as? Bool) != true,
              let sections = section["metarSection"] as? [[String: Any]] else {
            return
        }
        for sec in sections {
            guard let metars = sec["metars"] as? [[String: Any]] else { continue }
            for entry in metars {
                let station = (entry["airportId"] as? String) ?? ""
                guard !station.isEmpty,
                      let current = entry["currentMetar"] as? [String: Any] else {
                    continue
                }
                let condition = (current["condition"] as? String)?.uppercased()
                let textObj = current["text"] as? [String: Any]
                let encoded = decodeHtmlEntities((textObj?["encodedText"] as? String) ?? "")
                let plain = decodeHtmlEntities((textObj?["plainText"] as? String) ?? encoded)
                let geom = parseGeometry(entry["geometry"] as? [String: Any])
                let center = centroid(of: geom)
                let severity: BriefingSeverity = switch condition {
                case "IFR", "LIFR": .warning
                case "MVFR": .caution
                default: .advisory
                }
                emit(
                    BriefingAttentionItem(
                        id: "metar-\(station)",
                        category: .metar,
                        severity: severity,
                        code: station,
                        title: "\(station) METAR · \(condition ?? "OBS")",
                        summary: encoded.isEmpty ? truncated(plain, maxChars: 160) : encoded,
                        encodedText: encoded,
                        plainText: plain,
                        flightCategory: condition,
                        latitudeDeg: center?.0,
                        longitudeDeg: center?.1,
                        geometry: geom
                    )
                )
            }
        }
    }

    private static func parseTafs(
        from section: [String: Any]?,
        into emit: (BriefingAttentionItem) -> Void
    ) {
        guard let section,
              (section["isEmpty"] as? Bool) != true,
              let tafs = section["terminalAreaForecast"] as? [[String: Any]] else {
            return
        }
        for taf in tafs {
            let station = (taf["icaoLocation"] as? String) ?? ""
            guard !station.isEmpty else { continue }
            let passing = (taf["passingCondition"] as? [String: Any])?["timeCondition"] as? String
            let tafData = taf["tafData"] as? [[String: Any]] ?? []
            let encodedLines = tafData.compactMap { ($0["text"] as? [String: Any])?["encodedText"] as? String }
            let plainLines = tafData.compactMap { ($0["text"] as? [String: Any])?["plainText"] as? String }
            let encoded = decodeHtmlEntities(encodedLines.joined(separator: " "))
            let plain = decodeHtmlEntities(plainLines.joined(separator: "\n"))
            let geom = parseGeometry(taf["geometry"] as? [String: Any])
            let center = centroid(of: geom)
            emit(
                BriefingAttentionItem(
                    id: "taf-\(station)",
                    category: .taf,
                    severity: (passing == "IFR" || passing == "LIFR") ? .caution : .advisory,
                    code: station,
                    title: "\(station) TAF" + (passing.map { " · \($0)" } ?? ""),
                    summary: truncated(encoded.isEmpty ? plain : encoded, maxChars: 170),
                    encodedText: encoded,
                    plainText: plain,
                    flightCategory: passing?.uppercased(),
                    latitudeDeg: center?.0,
                    longitudeDeg: center?.1,
                    geometry: geom
                )
            )
        }
    }

    // MARK: - Geometry & Text Helpers

    private static func parseGeometry(_ geom: [String: Any]?) -> BriefingGeometry? {
        guard let geom else { return nil }

        if let loc = geom["location"] as? [String: Any],
           let lat = doubleValue(loc["latitude"]),
           let lon = doubleValue(loc["longitude"]) {
            return .point(latitudeDeg: lat, longitudeDeg: lon)
        }

        if let shapes = geom["shape"] as? [[String: Any]] {
            for shape in shapes {
                if let points = shape["point"] as? [[String: Any]] {
                    var ring: [[Double]] = []
                    for pt in points {
                        if let lat = doubleValue(pt["latitude"]),
                           let lon = doubleValue(pt["longitude"]) {
                            ring.append([lon, lat])
                        }
                    }
                    if ring.count >= 3 {
                        return .polygon(ringLonLat: ring)
                    } else if let first = ring.first, first.count == 2 {
                        return .point(latitudeDeg: first[1], longitudeDeg: first[0])
                    }
                }
                if let center = shape["center"] as? [String: Any],
                   let lat = doubleValue(center["latitude"]),
                   let lon = doubleValue(center["longitude"]) {
                    let radiusNm = doubleValue(shape["radius"]) ?? 3.0
                    return .circle(
                        centerLatitudeDeg: lat,
                        centerLongitudeDeg: lon,
                        radiusNm: radiusNm
                    )
                }
            }
        }
        return nil
    }

    private static func centroid(of geometry: BriefingGeometry?) -> (Double, Double)? {
        guard let geometry else { return nil }
        switch geometry {
        case let .point(lat, lon):
            return (lat, lon)
        case let .circle(lat, lon, _):
            return (lat, lon)
        case let .polygon(ring):
            guard !ring.isEmpty else { return nil }
            let sum = ring.reduce(into: (lat: 0.0, lon: 0.0)) { acc, pair in
                if pair.count >= 2 {
                    acc.lon += pair[0]
                    acc.lat += pair[1]
                }
            }
            let count = Double(ring.count)
            return (sum.lat / count, sum.lon / count)
        }
    }

    private static func extractAdvisoryText(from dict: [String: Any]) -> String {
        if let textObj = dict["text"] as? [String: Any] {
            let raw = (textObj["plainText"] as? String) ?? (textObj["encodedText"] as? String) ?? ""
            if !raw.isEmpty { return decodeHtmlEntities(raw) }
        }
        for key in ["plainText", "rawText", "encodedText", "text", "summary", "hazard"] {
            if let s = dict[key] as? String, !s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return decodeHtmlEntities(s)
            }
        }
        return ""
    }

    private static func formatAltitudeRange(_ dict: [String: Any]?) -> String? {
        guard let dict else { return nil }
        let low = dict["lowAltitude"] ?? dict["floor"]
        let high = dict["highAltitude"] ?? dict["ceiling"]
        if let low, let high {
            return "\(low)–\(high)"
        }
        return nil
    }

    private static func isRunwayOrClosureNotam(_ rec: [String: Any]) -> Bool {
        let txt = ((rec["notamTextEncoded"] as? String) ?? (rec["encodedText"] as? String) ?? "").uppercased()
        return txt.contains(" CLSD") || txt.contains("CLOSED") || txt.contains("U/S")
    }

    private static func doubleValue(_ raw: Any?) -> Double? {
        switch raw {
        case let d as Double: d.isFinite ? d : nil
        case let n as NSNumber: n.doubleValue.isFinite ? n.doubleValue : nil
        case let s as String: Double(s)
        default: nil
        }
    }

    private static func decodeHtmlEntities(_ raw: String) -> String {
        raw
            .replacingOccurrences(of: "&#176;", with: "°")
            .replacingOccurrences(of: "&deg;", with: "°")
            .replacingOccurrences(of: "&amp;", with: "&")
            .replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">")
            .replacingOccurrences(of: "&quot;", with: "\"")
            .replacingOccurrences(of: "&#39;", with: "'")
            .replacingOccurrences(of: "_NL_", with: "\n")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func truncated(_ raw: String, maxChars: Int) -> String {
        guard raw.count > maxChars else { return raw }
        return String(raw.prefix(maxChars - 1)) + "…"
    }
}

/// Builds RFC 7946 GeoJSON FeatureCollections from `BriefingAttentionItem`s for MapLibre rendering.
public enum BriefingGeoJsonBuilder {
    public static let emptyFeatureCollection = "{\"type\":\"FeatureCollection\",\"features\":[]}"

    public static func buildGeoJson(
        items: [BriefingAttentionItem],
        visibleGroups: Set<BriefingFilterGroup>
    ) -> String {
        var features: [[String: Any]] = []
        features.reserveCapacity(items.count)

        for item in items where visibleGroups.contains(item.category.filterGroup) {
            let kindStr: String = switch item.category {
            case .tfr: "tfr"
            case .closedUnsafeNotam: "closed_notam"
            case .notam: "notam"
            case .weatherAdvisory: "wx"
            case .metar: "metar"
            case .taf: "taf"
            case .pirep: "pirep"
            }

            if let ring = item.geometry?.closedPolygonRingLonLat() {
                features.append([
                    "type": "Feature",
                    "geometry": [
                        "type": "Polygon",
                        "coordinates": [ring],
                    ],
                    "properties": [
                        "kind": "\(kindStr)_area",
                        "hazard_group": kindStr,
                        "severity": item.severity.rawValue,
                        "label": item.title,
                    ],
                ])
            }

            if let lat = item.latitudeDeg, let lon = item.longitudeDeg {
                var props: [String: Any] = [
                    "kind": "\(kindStr)_point",
                    "hazard_group": kindStr,
                    "severity": item.severity.rawValue,
                    "label": item.category == .metar
                        ? "\(item.code) \(item.flightCategory ?? "")".trimmingCharacters(in: .whitespaces)
                        : item.code,
                ]
                if let cat = item.flightCategory {
                    props["flight_cat"] = cat
                }
                features.append([
                    "type": "Feature",
                    "geometry": [
                        "type": "Point",
                        "coordinates": [lon, lat],
                    ],
                    "properties": props,
                ])
            }
        }

        let collection: [String: Any] = [
            "type": "FeatureCollection",
            "features": features,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: collection),
              let str = String(data: data, encoding: .utf8) else {
            return emptyFeatureCollection
        }
        return str
    }
}
