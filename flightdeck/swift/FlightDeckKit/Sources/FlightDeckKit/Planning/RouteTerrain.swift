import Foundation

/// Reads the ground along a route from the elevation tiles, whatever the map is showing.
struct RouteTerrain: Sendable {
    struct Point: Equatable, Sendable {
        let distanceNm: Double
        let latitudeDeg: Double
        let longitudeDeg: Double
    }

    struct Tile: Hashable, Sendable {
        let z: Int
        let x: Int
        let y: Int
    }

    /// Ground this far to either side is under the path, because aircraft do not fly the drawn
    /// line exactly.
    static let pathHalfWidthNm = 1.0
    private static let maxTiles = 48
    private static let metresToFeet = 3.280_84

    /// Terrarium tile bytes, from a pack or the network.
    let tileData: @Sendable (Tile) async -> Data?

    /// Highest ground around each point, under the path and in the whole corridor.
    ///
    /// A sample covers the ground up to the points before and after it, so that a peak between two
    /// points raises both. Points for which a tile is missing are left out, so that a gap reads as
    /// unknown and not as low ground.
    func highest(along points: [Point], corridorHalfWidthNm: Double) async -> [PlanTerrainSample] {
        let rungs = Rung.across(points, halfWidthNm: max(corridorHalfWidthNm, Self.pathHalfWidthNm))
        let sections = zip(rungs, rungs.dropFirst()).map { Section(start: $0, end: $1) }
        guard let zoom = Self.zoom(for: sections) else { return [] }
        let grids = await withTaskGroup(of: (Tile, TerrainElevationGrid?).self) { group in
            for tile in Self.tiles(under: sections, zoom: zoom) {
                group.addTask { (tile, await tileData(tile).flatMap(TerrainElevationGrid.init(terrariumImage:))) }
            }
            return await group.reduce(into: [Tile: TerrainElevationGrid]()) { $0[$1.0] = $1.1 }
        }
        guard !grids.isEmpty else { return [] }
        let heights = sections.map { $0.highest(in: grids, zoom: zoom) }
        return points.indices.compactMap { index in
            let around = [index - 1, index].filter(heights.indices.contains).map { heights[$0] }
            let known = around.compactMap { $0 }
            guard known.count == around.count, let path = known.map(\.pathM).max(),
                  let corridor = known.map(\.corridorM).max() else { return nil }
            return PlanTerrainSample(
                distanceNm: points[index].distanceNm, elevationFt: path * Self.metresToFeet,
                corridorFt: corridor * Self.metresToFeet
            )
        }
    }

    /// Points on the great circles that are flown, further apart on long routes.
    static func points(along fixes: [PlanFix]) -> [Point] {
        let legs = zip(fixes, fixes.dropFirst()).map { from, to in
            (from: from, to: to, lengthNm: RouteLegMetrics.between(
                lat1Deg: from.latitudeDeg, lon1Deg: from.longitudeDeg,
                lat2Deg: to.latitudeDeg, lon2Deg: to.longitudeDeg
            ).distanceNauticalMiles)
        }.filter { $0.lengthNm > 0 }
        let total = legs.map(\.lengthNm).reduce(0, +)
        guard total > 0.1 else { return [] }
        let spacing = max(total / 400, 0.25)
        var points: [Point] = []
        var start = 0.0
        for leg in legs {
            let steps = max(Int((leg.lengthNm / spacing).rounded(.up)), 1)
            let places = RouteLegMetrics.greatCircleSamples(
                fromLatDeg: leg.from.latitudeDeg, fromLonDeg: leg.from.longitudeDeg,
                toLatDeg: leg.to.latitudeDeg, toLonDeg: leg.to.longitudeDeg,
                radiusMeters: RouteLegMetrics.earthRadiusMeters, stepNauticalMiles: spacing, minSteps: steps, maxSteps: steps
            )
            let lastPlace = Double(max(places.count - 1, 1))
            for (index, place) in places.enumerated().dropFirst(points.isEmpty ? 0 : 1) {
                points.append(Point(
                    distanceNm: start + leg.lengthNm * Double(index) / lastPlace,
                    latitudeDeg: place.latDeg, longitudeDeg: place.lonDeg
                ))
            }
            start += leg.lengthNm
        }
        return points
    }

    /// Most detailed zoom that needs no more than ``maxTiles`` tiles.
    private static func zoom(for sections: [Section]) -> Int? {
        guard !sections.isEmpty else { return nil }
        return (6...10).reversed().first { tiles(under: sections, zoom: $0).count <= maxTiles }
    }

    private static func tiles(under sections: [Section], zoom: Int) -> Set<Tile> {
        sections.reduce(into: []) { tiles, section in
            let corners = section.corners.map { locate($0.latitudeDeg, $0.longitudeDeg, zoom: zoom).tile }
            guard let west = corners.map(\.x).min(), let east = corners.map(\.x).max(),
                  let north = corners.map(\.y).min(), let south = corners.map(\.y).max() else { return }
            for x in west...east { for y in north...south { tiles.insert(Tile(z: zoom, x: x, y: y)) } }
        }
    }

    /// The tile holding a position and the position inside it, `0..<1` from its north-west corner.
    static func locate(_ latitudeDeg: Double, _ longitudeDeg: Double, zoom: Int) -> (tile: Tile, column: Double, row: Double) {
        let count = Double(1 << zoom)
        let latitude = min(max(latitudeDeg, -85.05), 85.05) * .pi / 180
        let x = min(max((longitudeDeg + 180) / 360 * count, 0), count - 1e-9)
        let y = min(max((1 - log(tan(latitude) + 1 / cos(latitude)) / .pi) / 2 * count, 0), count - 1e-9)
        return (Tile(z: zoom, x: Int(x), y: Int(y)), x - x.rounded(.down), y - y.rounded(.down))
    }
}

/// A position on the ground.
private struct Place {
    let latitudeDeg: Double
    let longitudeDeg: Double

    func toward(_ other: Place, _ part: Double) -> Place {
        Place(
            latitudeDeg: latitudeDeg + (other.latitudeDeg - latitudeDeg) * part,
            longitudeDeg: longitudeDeg + (other.longitudeDeg - longitudeDeg) * part
        )
    }

    func distanceNm(to other: Place) -> Double {
        RouteLegMetrics.between(
            lat1Deg: latitudeDeg, lon1Deg: longitudeDeg,
            lat2Deg: other.latitudeDeg, lon2Deg: other.longitudeDeg
        ).distanceNauticalMiles
    }
}

/// The line across the corridor at one point.
///
/// At a turn it lies between the two courses, so that the ground outside the turn is covered too.
private struct Rung {
    let left: Place
    let right: Place
    let halfWidthNm: Double

    static func across(_ points: [RouteTerrain.Point], halfWidthNm: Double) -> [Rung] {
        points.indices.map { index in
            let here = points[index]
            let next = points[min(index + 1, points.count - 1)]
            let previous = points[max(index - 1, 0)]
            let course = RouteLegMetrics.between(
                lat1Deg: previous.latitudeDeg, lon1Deg: previous.longitudeDeg,
                lat2Deg: next.latitudeDeg, lon2Deg: next.longitudeDeg
            ).initialBearingTrueDeg
            func place(_ rightNm: Double) -> Place {
                let place = FlightPlanRustBridge.destination(
                    fromLatDeg: here.latitudeDeg, fromLonDeg: here.longitudeDeg, bearingTrueDeg: course + 90,
                    distanceMeters: rightNm * 1_852, radiusMeters: RouteLegMetrics.earthRadiusMeters
                )
                return Place(latitudeDeg: place.latDeg, longitudeDeg: place.lonDeg)
            }
            return Rung(left: place(-halfWidthNm), right: place(halfWidthNm), halfWidthNm: halfWidthNm)
        }
    }
}

/// The part of the corridor between two points.
private struct Section {
    let start: Rung
    let end: Rung

    var corners: [Place] { [start.left, start.right, end.left, end.right] }

    /// Reads one place for every pixel of the tiles. `nil` when a tile is missing.
    func highest(
        in grids: [RouteTerrain.Tile: TerrainElevationGrid], zoom: Int
    ) -> (pathM: Double, corridorM: Double)? {
        let pixels = Double(grids.values.map(\.width).max() ?? 256)
        let pixelNm = 360 / Double(1 << zoom) * 60 * max(cos(start.left.latitudeDeg * .pi / 180), 0.05) / pixels
        let columns = max(Int((start.halfWidthNm * 2 / pixelNm).rounded(.up)), 2)
        let longest = max(start.left.distanceNm(to: end.left), start.right.distanceNm(to: end.right))
        let rows = max(Int((longest / pixelNm).rounded(.up)), 1)
        var path = -Double.infinity
        var corridor = -Double.infinity
        var held: (tile: RouteTerrain.Tile, grid: TerrainElevationGrid)?
        for column in 0...columns {
            let across = Double(column) / Double(columns)
            let isPath = abs(across * 2 - 1) * start.halfWidthNm <= RouteTerrain.pathHalfWidthNm + 1e-9
            let (from, to) = (start.left.toward(start.right, across), end.left.toward(end.right, across))
            for row in 0...rows {
                let place = from.toward(to, Double(row) / Double(rows))
                let (tile, x, y) = RouteTerrain.locate(place.latitudeDeg, place.longitudeDeg, zoom: zoom)
                if held?.tile != tile { held = grids[tile].map { (tile, $0) } }
                guard let metres = held?.grid.metre(column: x, row: y) else { return nil }
                corridor = max(corridor, metres)
                if isPath { path = max(path, metres) }
            }
        }
        return (path, corridor)
    }
}

extension TerrainElevationGrid {
    /// Elevation at a position inside the tile, `0..<1` from its north-west corner.
    func metre(column: Double, row: Double) -> Double? {
        let index = min(Int(row * Double(height)), height - 1) * width + min(Int(column * Double(width)), width - 1)
        return metres.indices.contains(index) ? Double(metres[index]) : nil
    }
}

extension AeroChartTileProxy {
    /// Elevation tile bytes: an installed pack, then the online source, then an upsampled pack tile.
    func terrainTileData(_ tile: RouteTerrain.Tile) async -> Data? {
        if let held = terrainTiles.tileData(z: tile.z, x: tile.x, y: tile.y) { return held }
        if isNetworkReachable, tile.z <= TerrainTiles.onlineMaxZoom,
           let url = TerrainTiles.onlineUrl(z: tile.z, x: tile.x, y: tile.y),
           let (data, response) = try? await urlSession.data(from: url),
           (response as? HTTPURLResponse)?.statusCode == 200, !data.isEmpty {
            return data
        }
        return terrainTiles.upsampledTile(z: tile.z, x: tile.x, y: tile.y)
    }
}
