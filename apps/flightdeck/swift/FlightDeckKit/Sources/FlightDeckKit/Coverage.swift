import Foundation

/// One latitude/longitude rectangle a published item covers, never crossing the antimeridian.
public struct CoverageBox: Sendable, Equatable, Hashable {
    public let west: Double
    public let south: Double
    public let east: Double
    public let north: Double

    public init(west: Double, south: Double, east: Double, north: Double) {
        self.west = west
        self.south = south
        self.east = east
        self.north = north
    }

    /// Boxes for a published `[west, south, east, north]`. A box whose west edge lies east of its
    /// east edge crosses the antimeridian and is split in two; malformed input gives none.
    public static func boxes(from values: [Double]) -> [CoverageBox] {
        guard values.count == 4, values.allSatisfy(\.isFinite) else { return [] }
        let (west, south, east, north) = (values[0], max(values[1], -90), values[2], min(values[3], 90))
        guard south < north, (-180...180).contains(west), (-180...180).contains(east) else { return [] }
        if west < east { return [CoverageBox(west: west, south: south, east: east, north: north)] }
        guard west > east else { return [] }
        return [
            CoverageBox(west: west, south: south, east: 180, north: north),
            CoverageBox(west: -180, south: south, east: east, north: north),
        ].filter { $0.west < $0.east }
    }

    /// Whether the box spans (nearly) every longitude, which says nothing about where an item is.
    public var spansAllLongitudes: Bool { east - west >= 350 }

    /// Whether the point lies in the box, edges included.
    public func contains(latitude: Double, longitude: Double) -> Bool {
        (south...north).contains(latitude) && (west...east).contains(longitude)
    }

    /// Area on the sphere, in steradians: used to prefer the smallest box under a tap.
    public var solidAngle: Double {
        let radians = Double.pi / 180
        return (east - west) * radians * (sin(north * radians) - sin(south * radians))
    }

    /// The outline as `(latitude, longitude)` points, counter-clockwise from the south-west
    /// corner, with no edge longer than `maxStep` degrees, so a renderer drawing straight
    /// segments follows parallels and meridians instead of cutting across the globe.
    public func ring(maxStep: Double = 5) -> [(latitude: Double, longitude: Double)] {
        func steps(_ span: Double) -> Int { max(1, Int((span / maxStep).rounded(.up))) }
        let along = steps(east - west), up = steps(north - south)
        var points: [(latitude: Double, longitude: Double)] = []
        for i in 0..<along { points.append((south, west + (east - west) * Double(i) / Double(along))) }
        for i in 0..<up { points.append((south + (north - south) * Double(i) / Double(up), east)) }
        for i in 0..<along { points.append((north, east - (east - west) * Double(i) / Double(along))) }
        for i in 0..<up { points.append((north - (north - south) * Double(i) / Double(up), west)) }
        return points
    }
}

/// Where a published item is, for drawing it on a map and finding it under a tap.
public struct CoverageArea: Sendable, Equatable, Hashable, Identifiable {
    public let id: String
    public let boxes: [CoverageBox]

    public init(id: String, boxes: [CoverageBox]) {
        self.id = id
        self.boxes = boxes
    }

    /// The area of an item from its published `coverage` boxes, else its `bounds`; `nil` when
    /// neither gives a usable box.
    public init?(id: String, bounds: [Double]?, coverage: [[Double]]?) {
        let fine = (coverage ?? []).flatMap(CoverageBox.boxes(from:))
        let boxes = fine.isEmpty ? CoverageBox.boxes(from: bounds ?? []) : fine
        guard !boxes.isEmpty else { return nil }
        self.init(id: id, boxes: boxes)
    }

    /// Whether the area says where the item is, rather than "everywhere".
    public var isLocalized: Bool { !boxes.contains(where: \.spansAllLongitudes) }

    public var solidAngle: Double { boxes.reduce(0) { $0 + $1.solidAngle } }

    /// The smallest bounding box, `nil` for an empty area.
    public var envelope: CoverageBox? {
        guard let first = boxes.first else { return nil }
        return boxes.dropFirst().reduce(first) {
            CoverageBox(west: min($0.west, $1.west), south: min($0.south, $1.south),
                        east: max($0.east, $1.east), north: max($0.north, $1.north))
        }
    }

    /// The view that frames every box: centre and spans in degrees, taking the shorter way
    /// round, so sheets either side of the antimeridian frame the Pacific, not the whole world.
    public static func frame(of boxes: [CoverageBox]) -> (latitude: Double, longitude: Double,
                                                          latitudeSpan: Double, longitudeSpan: Double)? {
        guard !boxes.isEmpty else { return nil }
        let south = boxes.map(\.south).min() ?? 0, north = boxes.map(\.north).max() ?? 0
        // Merge the longitude intervals, then leave out the widest gap between them.
        let sorted = boxes.map { ($0.west, $0.east) }.sorted { $0.0 < $1.0 }
        var merged: [(Double, Double)] = []
        for interval in sorted {
            if let last = merged.last, interval.0 <= last.1 {
                merged[merged.count - 1].1 = max(last.1, interval.1)
            } else {
                merged.append(interval)
            }
        }
        var gapStart = merged[merged.count - 1].1, gapWidth = merged[0].0 + 360 - gapStart
        for (left, right) in zip(merged, merged.dropFirst()) where right.0 - left.1 > gapWidth {
            gapStart = left.1
            gapWidth = right.0 - left.1
        }
        let span = 360 - gapWidth
        var center = gapStart + gapWidth + span / 2
        while center > 180 { center -= 360 }
        return ((south + north) / 2, center, north - south, span)
    }

    /// The id of the smallest area containing the point, so a small region inside a larger
    /// one stays reachable.
    public static func hit(_ areas: [CoverageArea], latitude: Double, longitude: Double) -> String? {
        let longitude = longitude > 180 ? longitude - 360 : (longitude < -180 ? longitude + 360 : longitude)
        return areas
            .filter { $0.boxes.contains { $0.contains(latitude: latitude, longitude: longitude) } }
            .min { $0.solidAngle < $1.solidAngle }?
            .id
    }

    /// Whether the areas tell the items apart: at least two, and not all the same.
    public static func distinguish(_ areas: [CoverageArea]) -> Bool {
        guard let first = areas.first, areas.count > 1 else { return false }
        return areas.contains { $0.boxes != first.boxes }
    }
}
