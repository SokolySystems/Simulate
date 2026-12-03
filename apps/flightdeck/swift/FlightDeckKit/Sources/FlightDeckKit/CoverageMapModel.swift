import Foundation

/// Installation state of a downloadable coverage item shown on the subscription globe.
public enum CoverageMapState: String, Sendable, Equatable, Hashable {
    case available
    case downloading
    case installed
    case failed
}

/// One published product or chart-set member displayed on the `maplibre-rs` coverage map.
public struct CoverageMapItem: Identifiable, Sendable, Equatable, Hashable {
    public let area: CoverageArea
    public let title: String
    public let state: CoverageMapState

    public var id: String { area.id }

    public init(area: CoverageArea, title: String? = nil, state: CoverageMapState) {
        self.area = area
        self.title = title ?? area.id
        self.state = state
    }
}

/// Pure-Swift GeoJSON, camera framing, and MapLibre v8 style builders shared by the interactive
/// coverage globe and row thumbnails.
public enum CoverageMapModel {
    /// Builds a closed-ring GeoJSON `FeatureCollection` containing Polygon outlines (per
    /// `CoverageBox`) and centroid label Points (per localized `CoverageArea`).
    public static func geoJson(items: [CoverageMapItem], selectedIds: Set<String>) -> String {
        var features: [[String: Any]] = []
        features.reserveCapacity(items.count * 2)

        for item in items {
            let isSelected = selectedIds.contains(item.id)
            for box in item.area.boxes {
                let rawRing = box.ring(maxStep: 5)
                var coords = rawRing.map { [$0.longitude, $0.latitude] }
                if let first = coords.first {
                    coords.append(first)
                }
                features.append([
                    "type": "Feature",
                    "properties": [
                        "id": item.id,
                        "title": item.title,
                        "state": item.state.rawValue,
                        "selected": isSelected,
                    ],
                    "geometry": [
                        "type": "Polygon",
                        "coordinates": [coords],
                    ],
                ])
            }

            if item.area.isLocalized, let env = item.area.envelope {
                features.append([
                    "type": "Feature",
                    "properties": [
                        "id": item.id,
                        "title": item.title,
                        "state": item.state.rawValue,
                        "selected": isSelected,
                    ],
                    "geometry": [
                        "type": "Point",
                        "coordinates": [
                            (env.west + env.east) * 0.5,
                            (env.south + env.north) * 0.5,
                        ],
                    ],
                ])
            }
        }

        let collection: [String: Any] = [
            "type": "FeatureCollection",
            "features": features,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: collection),
              let json = String(data: data, encoding: .utf8) else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        return json
    }

    /// Computes a MapLibre vertical-perspective camera `(latitude, longitude, zoom)` framing `areas`.
    public static func orbitCamera(
        fitting areas: [CoverageArea],
        minZoom: Double = 0.65,
        maxZoom: Double = 6.8,
        zoomBias: Double = 0.0
    ) -> (latitude: Double, longitude: Double, zoom: Double) {
        let localized = areas.filter(\.isLocalized)
        let targetBoxes = (localized.isEmpty ? areas : localized).flatMap(\.boxes)
        guard let frame = CoverageArea.frame(of: targetBoxes) else {
            return (latitude: 38.0, longitude: -96.0, zoom: 1.4)
        }
        if localized.isEmpty || frame.longitudeSpan >= 280.0 {
            return (
                latitude: max(min(frame.latitude, 65.0), -65.0),
                longitude: frame.longitude,
                zoom: min(max(0.7 + zoomBias, minZoom), maxZoom)
            )
        }
        let spanDeg = max(frame.longitudeSpan, frame.latitudeSpan * 1.35, 1.5)
        let rawZoom = log2(360.0 / (spanDeg * 1.45)) + zoomBias
        let zoom = min(max(rawZoom, minZoom), maxZoom)
        return (latitude: frame.latitude, longitude: frame.longitude, zoom: zoom)
    }

    /// Builds a self-contained dark MapLibre v8 globe style with OpenMapTiles land/water/borders
    /// and a `"coverage_areas"` GeoJSON source.
    public static func buildStyleJson(
        basemapTileUrl: String?,
        basemapMaxZoom: Int,
        glyphsUrl: String?,
        initialGeoJson: String,
        includeLabels: Bool
    ) -> String {
        let openMapTilesSource: [String: Any] = if let basemapTileUrl {
            if basemapTileUrl.hasPrefix("pmtiles://") {
                [
                    "type": "vector",
                    "url": basemapTileUrl,
                    "minzoom": 0,
                    "maxzoom": basemapMaxZoom,
                    "attribution": "OpenMapTiles",
                ]
            } else {
                [
                    "type": "vector",
                    "tiles": [basemapTileUrl],
                    "minzoom": 0,
                    "maxzoom": basemapMaxZoom,
                    "attribution": "OpenMapTiles",
                ]
            }
        } else {
            [
                "type": "geojson",
                "data": ["type": "FeatureCollection", "features": []],
            ]
        }

        let geoData = (initialGeoJson.data(using: .utf8).flatMap {
            try? JSONSerialization.jsonObject(with: $0)
        }) ?? ["type": "FeatureCollection", "features": []]

        // In OpenMapTiles, "background" is the landmass and "water" polygons carve oceans/lakes.
        // Keep strong contrast (#263649 land vs #091526 ocean) so continents are always distinct.
        var layers: [[String: Any]] = [
            [
                "id": "coverage-background",
                "type": "background",
                "paint": ["background-color": "#263649"],
            ],
        ]
        if basemapTileUrl != nil {
            layers.append(contentsOf: [
                [
                    "id": "coverage-land",
                    "type": "fill",
                    "source": "openmaptiles",
                    "source-layer": "landcover",
                    "paint": [
                        "fill-color": [
                            "match", ["get", "class"],
                            "ice", "#34485c",
                            "wood", "#253b46",
                            "forest", "#253b46",
                            "#2b3e52",
                        ],
                        "fill-opacity": 0.45,
                    ],
                ],
                [
                    "id": "coverage-water",
                    "type": "fill",
                    "source": "openmaptiles",
                    "source-layer": "water",
                    "paint": [
                        "fill-color": "#091526",
                    ],
                ],
                [
                    "id": "coverage-coastline",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "water",
                    "paint": [
                        "line-color": "#55799c",
                        "line-width": 0.9,
                        "line-opacity": 0.85,
                    ],
                ],
                [
                    "id": "coverage-borders",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "filter": ["all", ["==", ["get", "admin_level"], 2], ["!=", ["get", "maritime"], 1]],
                    "paint": [
                        "line-color": "#7595b5",
                        "line-width": 0.95,
                    ],
                ],
                [
                    "id": "coverage-state-borders",
                    "type": "line",
                    "source": "openmaptiles",
                    "source-layer": "boundary",
                    "minzoom": 2.5,
                    "filter": ["all", ["==", ["get", "admin_level"], 4], ["!=", ["get", "maritime"], 1]],
                    "paint": [
                        "line-color": "#45617d",
                        "line-width": 0.6,
                        "line-dasharray": [3, 2],
                        "line-opacity": 0.7,
                    ],
                ],
            ])
        }

        layers.append(contentsOf: [
            [
                "id": "coverage-fill",
                "type": "fill",
                "source": "coverage_areas",
                "filter": ["==", ["geometry-type"], "Polygon"],
                "paint": [
                    "fill-color": [
                        "case",
                        ["boolean", ["get", "selected"], false], "#facc15",
                        [
                            "match", ["get", "state"],
                            "downloading", "#3b82f6",
                            "installed", "#22c55e",
                            "failed", "#ef4444",
                            "#94a3b8",
                        ],
                    ],
                    "fill-opacity": [
                        "case",
                        ["boolean", ["get", "selected"], false], 0.42,
                        ["match", ["get", "state"], "available", 0.11, 0.34],
                    ],
                ],
            ],
            [
                "id": "coverage-outline",
                "type": "line",
                "source": "coverage_areas",
                "filter": ["all", ["==", ["geometry-type"], "Polygon"], ["!", ["boolean", ["get", "selected"], false]]],
                "paint": [
                    "line-color": [
                        "match", ["get", "state"],
                        "downloading", "#60a5fa",
                        "installed", "#4ade80",
                        "failed", "#f87171",
                        "#cbd5e1",
                    ],
                    "line-opacity": [
                        "match", ["get", "state"],
                        "available", 0.62,
                        0.95,
                    ],
                    "line-width": 1.15,
                ],
            ],
            [
                "id": "coverage-outline-selected",
                "type": "line",
                "source": "coverage_areas",
                "filter": ["all", ["==", ["geometry-type"], "Polygon"], ["boolean", ["get", "selected"], false]],
                "paint": [
                    "line-color": "#facc15",
                    "line-width": 2.8,
                ],
            ],
        ])

        if includeLabels {
            if basemapTileUrl != nil {
                layers.append([
                    "id": "coverage-country-labels",
                    "type": "symbol",
                    "source": "openmaptiles",
                    "source-layer": "place",
                    "minzoom": 0.5,
                    "maxzoom": 4.8,
                    "filter": ["==", ["get", "class"], "country"],
                    "layout": [
                        "text-field": ["coalesce", ["get", "name:en"], ["get", "name"]],
                        "text-font": ["Noto Sans Regular"],
                        "text-size": 10.5,
                        "text-allow-overlap": false,
                    ],
                    "paint": [
                        "text-color": "#a9c2db",
                        "text-halo-color": "#091322",
                        "text-halo-width": 1.3,
                    ],
                ])
            }
            layers.append([
                "id": "coverage-labels",
                "type": "symbol",
                "source": "coverage_areas",
                "filter": ["==", ["geometry-type"], "Point"],
                "minzoom": 2.0,
                "layout": [
                    "text-field": ["get", "title"],
                    "text-font": ["Noto Sans Regular"],
                    "text-size": 11.5,
                    "text-allow-overlap": false,
                    "text-ignore-placement": false,
                    "text-padding": 6,
                ],
                "paint": [
                    "text-color": [
                        "case",
                        ["boolean", ["get", "selected"], false], "#fef08a",
                        "#e2e8f0",
                    ],
                    "text-halo-color": "#070d16",
                    "text-halo-width": 1.4,
                ],
            ])
        }

        let root: [String: Any] = [
            "version": 8,
            "name": "FlightDeckCoverage",
            "projection": ["type": "vertical-perspective"],
            "glyphs": glyphsUrl ?? "https://tiles.openfreemap.org/fonts/{fontstack}/{range}.pbf",
            "sources": [
                "openmaptiles": openMapTilesSource,
                "coverage_areas": [
                    "type": "geojson",
                    "data": geoData,
                ],
            ],
            "layers": layers,
        ]
        guard let out = try? JSONSerialization.data(withJSONObject: root),
              let str = String(data: out, encoding: .utf8) else {
            return "{\"version\":8,\"sources\":{},\"layers\":[]}"
        }
        return str
    }
}
