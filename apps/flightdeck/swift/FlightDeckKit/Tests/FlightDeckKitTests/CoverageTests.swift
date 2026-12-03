import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Coverage areas")
struct CoverageTests {
    @Test("A box across the antimeridian splits in two, and malformed boxes are dropped")
    func antimeridianSplit() {
        let split = CoverageBox.boxes(from: [170, 50, -170, 60])
        #expect(split == [
            CoverageBox(west: 170, south: 50, east: 180, north: 60),
            CoverageBox(west: -180, south: 50, east: -170, north: 60),
        ])
        #expect(CoverageBox.boxes(from: [0, 10, 5]).isEmpty)
        #expect(CoverageBox.boxes(from: [0, 10, 5, 10]).isEmpty)
        #expect(CoverageBox.boxes(from: [0, .nan, 5, 20]).isEmpty)
    }

    @Test("Published coverage wins over bounds; world-wide bounds say nothing about where")
    func coveragePreferred() throws {
        let fine = try #require(CoverageArea(id: "ak", bounds: [-180, 17, -64, 72], coverage: [[-170, 51, -129, 72]]))
        #expect(fine.boxes == [CoverageBox(west: -170, south: 51, east: -129, north: 72)])
        #expect(fine.isLocalized)
        let world = try #require(CoverageArea(id: "cifp", bounds: [-180, -14.6, 180, 71.4], coverage: nil))
        #expect(!world.isLocalized)
        #expect(CoverageArea(id: "none", bounds: nil, coverage: nil) == nil)
    }

    @Test("A tap finds the smallest area under it, across the antimeridian too")
    func hitTesting() {
        let areas = [
            CoverageArea(id: "big", boxes: [CoverageBox(west: -130, south: 20, east: -60, north: 50)]),
            CoverageArea(id: "small", boxes: [CoverageBox(west: -125, south: 32, east: -115, north: 40)]),
            CoverageArea(id: "aleutians", boxes: CoverageBox.boxes(from: [170, 50, -165, 56])),
        ]
        #expect(CoverageArea.hit(areas, latitude: 35, longitude: -120) == "small")
        #expect(CoverageArea.hit(areas, latitude: 45, longitude: -90) == "big")
        #expect(CoverageArea.hit(areas, latitude: 52, longitude: 175) == "aleutians")
        #expect(CoverageArea.hit(areas, latitude: 52, longitude: -168) == "aleutians")
        #expect(CoverageArea.hit(areas, latitude: 52, longitude: 190) == "aleutians")
        #expect(CoverageArea.hit(areas, latitude: 0, longitude: 0) == nil)
    }

    @Test("Outlines follow parallels: no edge longer than the step, closing at the start")
    func ringIsDense() {
        let box = CoverageBox(west: -180, south: -85, east: 180, north: 85)
        let ring = box.ring(maxStep: 5)
        #expect(ring.count == 2 * (72 + 34))
        for (a, b) in zip(ring, ring.dropFirst() + [ring[0]]) {
            #expect(abs(a.longitude - b.longitude) <= 5.0001 && abs(a.latitude - b.latitude) <= 5.0001)
        }
    }

    @Test("Identical areas cannot tell items apart; differing ones can")
    func distinguishing() {
        let us = [-179.9, 17.5, -64.0, 71.6]
        let same = (0..<3).compactMap { CoverageArea(id: "\($0)", bounds: us, coverage: nil) }
        #expect(!CoverageArea.distinguish(same))
        let differ = same + [CoverageArea(id: "x", boxes: [CoverageBox(west: 0, south: 0, east: 1, north: 1)])]
        #expect(CoverageArea.distinguish(differ))
    }

    @Test("Framing takes the short way round the antimeridian")
    func framing() throws {
        let alaska = CoverageBox.boxes(from: [172, 50, -165, 56]) + [CoverageBox(west: -170, south: 54, east: -130, north: 72)]
        let view = try #require(CoverageArea.frame(of: alaska))
        #expect(abs(view.longitudeSpan - 58) < 1e-9)
        #expect(abs(view.longitude - (-159)) < 1e-9)
        let conus = try #require(CoverageArea.frame(of: [CoverageBox(west: -125, south: 24, east: -66, north: 50)]))
        #expect(abs(conus.longitude - (-95.5)) < 1e-9 && abs(conus.longitudeSpan - 59) < 1e-9)
    }

    @Test("CoverageMapModel emits closed GeoJSON polygons, centroid labels, orbit camera, and MapLibre style")
    func coverageMapModelBuilders() throws {
        let dc = CoverageArea(id: "washington", boxes: [CoverageBox(west: -79, south: 36, east: -72, north: 40)])
        let ny = CoverageArea(id: "new-york", boxes: [CoverageBox(west: -77, south: 40, east: -71, north: 44)])
        let items = [
            CoverageMapItem(area: dc, title: "Washington", state: .installed),
            CoverageMapItem(area: ny, title: "New York", state: .available),
        ]

        let geoJson = CoverageMapModel.geoJson(items: items, selectedIds: ["new-york"])
        let parsed = try #require(JSONSerialization.jsonObject(with: Data(geoJson.utf8)) as? [String: Any])
        let features = try #require(parsed["features"] as? [[String: Any]])
        // 2 polygons + 2 centroid points
        #expect(features.count == 4)

        let polys = features.filter { (($0["geometry"] as? [String: Any])?["type"] as? String) == "Polygon" }
        #expect(polys.count == 2)
        for poly in polys {
            let ring = try #require(((poly["geometry"] as? [String: Any])?["coordinates"] as? [[[Double]]])?.first)
            #expect(ring.first == ring.last)
        }

        let nyPoly = try #require(polys.first { (($0["properties"] as? [String: Any])?["id"] as? String) == "new-york" })
        #expect((nyPoly["properties"] as? [String: Any])?["selected"] as? Bool == true)

        let cam = CoverageMapModel.orbitCamera(fitting: [dc, ny])
        #expect(abs(cam.latitude - 40.0) < 1e-6)
        #expect(abs(cam.longitude - (-75.0)) < 1e-6)
        #expect(cam.zoom >= 3.0 && cam.zoom <= 6.8)

        let styleJson = CoverageMapModel.buildStyleJson(
            basemapTileUrl: "http://127.0.0.1:9999/basemap/{z}/{x}/{y}",
            basemapMaxZoom: 5,
            glyphsUrl: "http://127.0.0.1:9999/fonts/{fontstack}/{range}.pbf",
            initialGeoJson: geoJson,
            includeLabels: true
        )
        let style = try #require(JSONSerialization.jsonObject(with: Data(styleJson.utf8)) as? [String: Any])
        #expect((style["projection"] as? [String: Any])?["type"] as? String == "vertical-perspective")
        let sources = try #require(style["sources"] as? [String: Any])
        #expect(sources["coverage_areas"] != nil)
        #expect(sources["openmaptiles"] != nil)
        let layers = try #require(style["layers"] as? [[String: Any]])
        let bg = try #require(layers.first { ($0["id"] as? String) == "coverage-background" })
        let water = try #require(layers.first { ($0["id"] as? String) == "coverage-water" })
        #expect((bg["paint"] as? [String: Any])?["background-color"] as? String == "#2a3e54")
        #expect((water["paint"] as? [String: Any])?["fill-color"] as? String == "#081324")
        // Regression guard: never stroke the tiled OpenMapTiles "water" polygon layer, which
        // draws a vertical seam along the 180° antimeridian tile edge.
        #expect(!layers.contains {
            ($0["type"] as? String) == "line" && ($0["source-layer"] as? String) == "water"
        })
        #expect(layers.contains { ($0["id"] as? String) == "coverage-state-borders" })

        let directStyleJson = CoverageMapModel.buildStyleJson(
            basemapTileUrl: "pmtiles://file:///bundle/world_basemap.pmtiles",
            basemapMaxZoom: 5,
            glyphsUrl: nil,
            initialGeoJson: geoJson,
            includeLabels: false
        )
        let directStyle = try #require(JSONSerialization.jsonObject(with: Data(directStyleJson.utf8)) as? [String: Any])
        let directSources = try #require(directStyle["sources"] as? [String: Any])
        let omt = try #require(directSources["openmaptiles"] as? [String: Any])
        #expect(omt["url"] as? String == "pmtiles://file:///bundle/world_basemap.pmtiles")
        #expect(omt["tiles"] == nil)
    }
}
