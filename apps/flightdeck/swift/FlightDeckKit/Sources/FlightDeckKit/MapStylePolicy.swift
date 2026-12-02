import CoreFoundation
import Foundation

/// Idempotent MapLibre v8 default place & boundary policy applied before handing style objects to the renderer.
public enum MapStylePolicy {
    /// Place filter clauses retaining `"Autonomous Republic of Crimea"` while excluding `"Republic of Crimea"` and `"Республика Крым"`.
    public static var placeFilterClauses: [[Any]] {
        [
            ["!=", ["get", "name:en"], "Republic of Crimea"],
            ["!=", ["get", "name_en"], "Republic of Crimea"],
            ["!=", ["get", "name"], "Республика Крым"],
        ]
    }

    /// Disputed boundary filter clause suppressing disputed lines claimed by `"RU"` or `"UA"`.
    public static var disputedBoundaryFilterClauses: [[Any]] {
        [
            ["!", ["in", ["get", "claimed_by"], ["literal", ["RU", "UA"]]]],
        ]
    }

    /// Regular (non-disputed) boundary filter clauses suppressing maritime, disputed, and claimed-by lines.
    public static var regularBoundaryFilterClauses: [[Any]] {
        [
            ["!=", ["get", "maritime"], 1],
            ["!=", ["get", "disputed"], 1],
            ["!", ["has", "claimed_by"]],
        ]
    }

    /// GeoJSON source ID for the internationally recognized Ukraine–Russia Kerch Strait boundary overlay.
    public static let kerchBorderSourceId = "policy-ua-ru-kerch-border"

    /// Layer ID for the injected Kerch Strait international country boundary line.
    public static let kerchBorderLayerId = "policy-ua-ru-kerch-border-line"

    /// GeoJSON source providing the internationally recognized Ukraine–Russia Kerch Strait international border.
    public static var kerchBorderGeoJsonSource: [String: Any] {
        [
            "type": "geojson",
            "maxzoom": 12,
            "data": [
                "type": "FeatureCollection",
                "features": [
                    [
                        "type": "Feature",
                        "id": 900_001,
                        "properties": [
                            "admin_level": 2,
                            "adm0_l": "UKR",
                            "adm0_r": "RUS",
                            "disputed": 0,
                            "maritime": 0,
                        ] as [String: Any],
                        "geometry": [
                            "type": "LineString",
                            "coordinates": [
                                [36.66859, 45.62652],
                                [36.68159, 45.45661],
                                [36.66352, 45.35993],
                                [36.62275, 45.32801],
                                [36.60301, 45.30939],
                                [36.59370, 45.28238],
                                [36.59417, 45.25253],
                                [36.58593, 45.24416],
                                [36.55426, 45.22171],
                                [36.53057, 45.19922],
                                [36.53400, 45.17526],
                                [36.54293, 45.13410],
                                [36.56799, 45.05073],
                                [36.59821, 44.96844],
                                [36.60988, 44.94074],
                            ],
                        ] as [String: Any],
                    ] as [String: Any],
                ],
            ] as [String: Any],
        ]
    }

    private static var disputedPredicate: [Any] {
        ["==", ["get", "disputed"], 1]
    }

    private static var adminLevel2Predicates: [[Any]] {
        [
            ["==", ["get", "admin_level"], 2],
            ["==", "admin_level", 2],
        ]
    }

    /// Combines an existing MapLibre filter expression with `extra` clauses using flat `"all"` merging and structural deduplication.
    public static func andFilter(_ existing: Any?, extra: [[Any]]) -> Any? {
        var existingClauses: [Any] = []
        var isCompoundAll = false
        if let arr = existing as? [Any], let head = arr.first as? String, head == "all" {
            isCompoundAll = true
            existingClauses = Array(arr.dropFirst())
        } else if let existing {
            existingClauses = [existing]
        }

        var missing: [[Any]] = []
        for clause in extra {
            let alreadyInExisting = existingClauses.contains { valuesStructurallyEqual($0, clause) }
            let alreadyInMissing = missing.contains { valuesStructurallyEqual($0, clause) }
            if !alreadyInExisting && !alreadyInMissing {
                missing.append(clause)
            }
        }

        guard let existing else {
            if missing.isEmpty { return nil }
            if missing.count == 1 { return missing[0] }
            var combined: [Any] = ["all"]
            combined.append(contentsOf: missing.map { $0 as Any })
            return combined
        }

        if missing.isEmpty {
            return existing
        }

        if isCompoundAll {
            var flat = existing as? [Any] ?? ["all"]
            flat.append(contentsOf: missing.map { $0 as Any })
            return flat
        }

        var wrapped: [Any] = ["all", existing]
        wrapped.append(contentsOf: missing.map { $0 as Any })
        return wrapped
    }

    /// Returns `true` when `layer` represents disputed boundaries (`id == "boundary_disputed"` or `filter` asserts `disputed == 1`).
    public static func isDisputedBoundaryLayer(_ layer: [String: Any]) -> Bool {
        if (layer["id"] as? String) == "boundary_disputed" {
            return true
        }
        guard let filter = layer["filter"] else {
            return false
        }
        let target = disputedPredicate
        if valuesStructurallyEqual(filter, target) {
            return true
        }
        if let arr = filter as? [Any], (arr.first as? String) == "all" {
            return arr.dropFirst().contains { valuesStructurallyEqual($0, target) }
        }
        return false
    }

    /// Returns `true` when `layer` is a regular (non-disputed) `admin_level == 2` country boundary line layer.
    public static func isRegularCountryBoundaryLayer(_ layer: [String: Any]) -> Bool {
        guard (layer["source-layer"] as? String) == "boundary",
              (layer["type"] as? String) == "line",
              !isDisputedBoundaryLayer(layer),
              let filter = layer["filter"] else {
            return false
        }
        let matchesAdmin2: (Any) -> Bool = { clause in
            adminLevel2Predicates.contains { valuesStructurallyEqual(clause, $0) }
        }
        if matchesAdmin2(filter) {
            return true
        }
        if let arr = filter as? [Any], (arr.first as? String) == "all" {
            return arr.dropFirst().contains(where: matchesAdmin2)
        }
        return false
    }

    private static func numericValue(_ raw: Any?) -> Double? {
        guard let num = raw as? NSNumber,
              CFGetTypeID(num) != CFBooleanGetTypeID() else {
            return nil
        }
        return num.doubleValue
    }

    /// Applies the idempotent default place & boundary policy to a MapLibre style dictionary.
    public static func applyDefaultStylePolicy(_ styleObj: [String: Any]) -> [String: Any] {
        guard let rawLayers = styleObj["layers"] as? [[String: Any]] else {
            return styleObj
        }
        var updatedLayers: [[String: Any]] = rawLayers.compactMap { rawLayer in
            if (rawLayer["id"] as? String) == kerchBorderLayerId {
                return nil
            }
            var layer = rawLayer
            let sourceLayer = layer["source-layer"] as? String
            if sourceLayer == "place" {
                if let merged = andFilter(layer["filter"], extra: placeFilterClauses) {
                    layer["filter"] = merged
                }
            } else if sourceLayer == "boundary" {
                let extra = isDisputedBoundaryLayer(layer)
                    ? disputedBoundaryFilterClauses
                    : regularBoundaryFilterClauses
                if let merged = andFilter(layer["filter"], extra: extra) {
                    layer["filter"] = merged
                }
            }
            return layer
        }

        var out = styleObj
        let countryLayers = updatedLayers.enumerated().filter { isRegularCountryBoundaryLayer($0.element) }
        if let lastEntry = countryLayers.last {
            var sources = (out["sources"] as? [String: Any]) ?? [:]
            sources[kerchBorderSourceId] = kerchBorderGeoJsonSource
            out["sources"] = sources

            let template = lastEntry.element
            let defaultPaint: [String: Any] = [
                "line-color": "#526a87",
                "line-width": 1.0,
                "line-opacity": 0.8,
            ]
            let defaultLayout: [String: Any] = [
                "line-cap": "round",
                "line-join": "round",
            ]
            var borderLayer: [String: Any] = [
                "id": kerchBorderLayerId,
                "type": "line",
                "source": kerchBorderSourceId,
                "paint": template["paint"] ?? defaultPaint,
                "layout": template["layout"] ?? defaultLayout,
            ]

            let minZooms = countryLayers.compactMap { numericValue($0.element["minzoom"]) }
            if minZooms.count == countryLayers.count, let minZoom = minZooms.min() {
                borderLayer["minzoom"] = minZoom
            }
            let maxZooms = countryLayers.compactMap { numericValue($0.element["maxzoom"]) }
            if maxZooms.count == countryLayers.count, let maxZoom = maxZooms.max() {
                borderLayer["maxzoom"] = maxZoom
            }

            updatedLayers.insert(borderLayer, at: lastEntry.offset + 1)
        }

        out["layers"] = updatedLayers
        return out
    }

    /// Parses a UTF-8 style JSON string, applies `applyDefaultStylePolicy`, and re-encodes deterministically.
    public static func applyDefaultStylePolicy(json: String) -> String {
        guard let data = json.data(using: .utf8),
              let raw = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return json
        }
        let updated = applyDefaultStylePolicy(raw)
        guard let outData = try? JSONSerialization.data(withJSONObject: updated, options: [.sortedKeys]),
              let outStr = String(data: outData, encoding: .utf8) else {
            return json
        }
        return outStr
    }

    /// Deep structural JSON equality distinguishing booleans from numeric `NSNumber` values.
    public static func valuesStructurallyEqual(_ lhs: Any, _ rhs: Any) -> Bool {
        if lhs is NSNull && rhs is NSNull {
            return true
        }
        if let lStr = lhs as? String, let rStr = rhs as? String {
            return lStr == rStr
        }
        if let lNum = lhs as? NSNumber, let rNum = rhs as? NSNumber {
            let lIsBool = CFGetTypeID(lNum) == CFBooleanGetTypeID()
            let rIsBool = CFGetTypeID(rNum) == CFBooleanGetTypeID()
            if lIsBool != rIsBool {
                return false
            }
            if lIsBool {
                return lNum.boolValue == rNum.boolValue
            }
            return lNum.doubleValue == rNum.doubleValue
        }
        if let lArr = lhs as? [Any], let rArr = rhs as? [Any] {
            guard lArr.count == rArr.count else { return false }
            return zip(lArr, rArr).allSatisfy { valuesStructurallyEqual($0, $1) }
        }
        if let lDict = lhs as? [String: Any], let rDict = rhs as? [String: Any] {
            guard lDict.count == rDict.count else { return false }
            for (k, lv) in lDict {
                guard let rv = rDict[k], valuesStructurallyEqual(lv, rv) else {
                    return false
                }
            }
            return true
        }
        return false
    }
}
