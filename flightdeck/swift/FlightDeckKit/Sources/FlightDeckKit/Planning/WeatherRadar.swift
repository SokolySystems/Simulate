import CoreGraphics
import Foundation
import ImageIO
import Observation
import UniformTypeIdentifiers

/// Radar for one time over one area, ready for the map.
public struct RadarImage: Equatable, Sendable {
    public let validUnixMs: Int64
    public let fileUrl: URL
    /// Longitude and latitude of the north-west, north-east, south-east and south-west corners.
    public let corners: [Double]
    /// True when some of the area could not be downloaded. Those parts are not free of rain.
    public let isPartial: Bool
}

/// Geographic area in degrees.
public struct MapArea: Decodable, Equatable, Sendable {
    public var west: Double
    public var south: Double
    public var east: Double
    public var north: Double

    public init(west: Double, south: Double, east: Double, north: Double) {
        self.west = west
        self.south = south
        self.east = east
        self.north = north
    }

    /// The part both have in common.
    func intersection(_ other: MapArea) -> MapArea? {
        let common = MapArea(
            west: max(west, other.west), south: max(south, other.south),
            east: min(east, other.east), north: min(north, other.north)
        )
        return common.west < common.east && common.south < common.north ? common : nil
    }

    func contains(_ other: MapArea) -> Bool {
        west <= other.west && south <= other.south && east >= other.east && north >= other.north
    }
}

/// A block of map tiles covering an area.
struct RadarTileBlock: Equatable, Sendable {
    /// The mosaic has cells of about one kilometre; closer zooms add requests but no detail.
    static let maxZoom = 8
    private static let minZoom = 3
    private static let maxTiles = 24

    let zoom: Int
    let columns: ClosedRange<Int>
    let rows: ClosedRange<Int>

    /// The most detailed block with a reasonable number of tiles. `nil` for areas across 180°.
    init?(covering area: MapArea) {
        guard area.west < area.east, area.south < area.north else { return nil }
        for zoom in (Self.minZoom...Self.maxZoom).reversed() {
            let topLeft = RouteTerrain.locate(area.north, area.west, zoom: zoom).tile
            let bottomRight = RouteTerrain.locate(area.south, area.east, zoom: zoom).tile
            guard topLeft.x <= bottomRight.x, topLeft.y <= bottomRight.y else { return nil }
            let columns = topLeft.x...bottomRight.x
            let rows = topLeft.y...bottomRight.y
            if columns.count * rows.count <= Self.maxTiles {
                self.zoom = zoom
                self.columns = columns
                self.rows = rows
                return
            }
        }
        return nil
    }

    var area: MapArea {
        MapArea(
            west: Self.longitude(columns.lowerBound, zoom),
            south: Self.latitude(rows.upperBound + 1, zoom),
            east: Self.longitude(columns.upperBound + 1, zoom),
            north: Self.latitude(rows.lowerBound, zoom)
        )
    }

    var corners: [Double] {
        let area = area
        return [area.west, area.north, area.east, area.north, area.east, area.south, area.west, area.south]
    }

    private static func longitude(_ x: Int, _ zoom: Int) -> Double {
        Double(x) / Double(1 << zoom) * 360 - 180
    }

    private static func latitude(_ y: Int, _ zoom: Int) -> Double {
        atan(sinh(.pi * (1 - 2 * Double(y) / Double(1 << zoom)))) * 180 / .pi
    }
}

/// Downloads radar tiles and joins them into one image per frame.
///
/// One image is swapped into the running map without rebuilding its style, which is what lets the
/// loop play.
actor RadarImageBuilder {
    private struct Tile {
        let image: CGImage?
        let expires: Date
    }

    private static let tileSize = 256
    private static let maxTiles = 600
    /// Regions outside the contiguous states are scanned later and are blank until then.
    private static let settledAfter: TimeInterval = 20 * 60

    private let directory: URL
    private let transport: FlightWeatherLoader.Transport
    private var tiles: [String: Tile] = [:]

    init(
        directory: URL = FileManager.default.temporaryDirectory.appendingPathComponent("Radar", isDirectory: true),
        transport: @escaping FlightWeatherLoader.Transport = FlightWeatherLoader.live
    ) {
        self.directory = directory
        self.transport = transport
    }

    func image(
        validUnixMs: Int64, block: RadarTileBlock, origin: WeatherOrigin,
        authorizer: (any RelayAuthorizationProvider)?
    ) async -> RadarImage? {
        let size = CGSize(width: block.columns.count * Self.tileSize, height: block.rows.count * Self.tileSize)
        guard let context = CGContext(
            data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return nil }
        let places = block.rows.flatMap { row in block.columns.map { (column: $0, row: row) } }
        let loaded = await withTaskGroup(of: (Int, Int, CGImage?).self) { group in
            for place in places {
                group.addTask {
                    (place.column, place.row, await self.tile(
                        validUnixMs: validUnixMs, zoom: block.zoom, column: place.column, row: place.row,
                        origin: origin, authorizer: authorizer
                    ))
                }
            }
            var images: [(Int, Int, CGImage)] = []
            for await (column, row, image) in group {
                if let image { images.append((column, row, image)) }
            }
            return images
        }
        guard !Task.isCancelled, !loaded.isEmpty else { return nil }
        for (column, row, image) in loaded {
            context.draw(image, in: CGRect(
                x: (column - block.columns.lowerBound) * Self.tileSize,
                y: (block.rows.upperBound - row) * Self.tileSize,
                width: Self.tileSize, height: Self.tileSize
            ))
        }
        let isPartial = loaded.count < places.count
        guard let joined = context.makeImage(),
              let file = write(joined, name: Self.name(validUnixMs, block, parts: loaded.count)) else { return nil }
        return RadarImage(validUnixMs: validUnixMs, fileUrl: file, corners: block.corners, isPartial: isPartial)
    }

    /// Removes the images of earlier runs.
    func removeFiles() {
        try? FileManager.default.removeItem(at: directory)
    }

    private func tile(
        validUnixMs: Int64, zoom: Int, column: Int, row: Int, origin: WeatherOrigin,
        authorizer: (any RelayAuthorizationProvider)?
    ) async -> CGImage? {
        let key = "\(validUnixMs)/\(zoom)/\(column)/\(row)"
        if let held = tiles[key], held.expires > Date() { return held.image }
        for source in origin == .government ? [origin] : [origin, .government] {
            guard let wanted = try? PlanningBridge.radarTileRequest(
                source, validUnixMs: validUnixMs, z: zoom, x: column, y: row
            ), let url = URL(string: wanted.url) else { continue }
            var request = URLRequest(url: url)
            request.timeoutInterval = 15
            request.setValue("FlightPlanning/1.0", forHTTPHeaderField: "User-Agent")
            if wanted.needsSession {
                guard let authorizer, (try? await authorizer.authorize(&request)) != nil else { continue }
            }
            guard let (data, response) = try? await transport(request),
                  (response as? HTTPURLResponse)?.statusCode == 200,
                  let decoded = CGImageSourceCreateWithData(data as CFData, nil),
                  let image = CGImageSourceCreateImageAtIndex(decoded, 0, nil) else { continue }
            let age = Date().timeIntervalSince1970 - Double(validUnixMs) / 1_000
            keep(Tile(image: image, expires: Date().addingTimeInterval(age > Self.settledAfter ? 7_200 : 60)), key)
            return image
        }
        return nil
    }

    private func keep(_ tile: Tile, _ key: String) {
        if tiles.count >= Self.maxTiles {
            let oldest = tiles.sorted { $0.value.expires < $1.value.expires }.prefix(Self.maxTiles / 4)
            for entry in oldest { tiles[entry.key] = nil }
        }
        tiles[key] = tile
    }

    private static func name(_ validUnixMs: Int64, _ block: RadarTileBlock, parts: Int) -> String {
        "\(validUnixMs)-\(block.zoom)-\(block.columns.lowerBound)-\(block.rows.lowerBound)"
            + "-\(block.columns.count)x\(block.rows.count)-\(parts)-\(Int(Date().timeIntervalSince1970) / 60).png"
    }

    private func write(_ image: CGImage, name: String) -> URL? {
        let file = directory.appendingPathComponent(name)
        if FileManager.default.fileExists(atPath: file.path) { return file }
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        guard let destination = CGImageDestinationCreateWithURL(
            file as CFURL, UTType.png.identifier as CFString, 1, nil
        ) else { return nil }
        CGImageDestinationAddImage(destination, image, nil)
        return CGImageDestinationFinalize(destination) ? file : nil
    }
}

/// Radar shown on the map: which frames exist, which one is shown, and the loop.
@MainActor
@Observable
public final class WeatherRadarModel {
    /// Spacing of loop frames; closer ones are not visibly different.
    private static let frameSpacingMs: Int64 = 9 * 60 * 1_000
    private static let loopLengthMs: Int64 = 61 * 60 * 1_000
    private static let listMaxAge: TimeInterval = 120
    /// Where the mosaic has data: the states with their neighbouring waters, and Guam.
    private static let coverage = [
        MapArea(west: -176, south: 14, east: -60, north: 72), MapArea(west: 140, south: 9, east: 150, north: 18),
    ]
    private static let frameTime = Duration.milliseconds(450)
    private static let lastFrameTime = Duration.milliseconds(1_400)

    /// Loop frames, oldest first, in Unix milliseconds.
    public private(set) var frames: [Int64] = []
    public private(set) var selected: Int64?
    public private(set) var isPlaying = false
    public private(set) var isLoading = false
    /// Why there is no radar, in words for the pilot.
    public private(set) var problem: String?
    /// Image for the map.
    public private(set) var image: RadarImage?

    @ObservationIgnored private let builder: RadarImageBuilder
    @ObservationIgnored private let transport: FlightWeatherLoader.Transport
    @ObservationIgnored private var images: [Int64: RadarImage] = [:]
    @ObservationIgnored private var block: RadarTileBlock?
    @ObservationIgnored private var listedAt: Date = .distantPast
    @ObservationIgnored private var loadTask: Task<Void, Never>?
    @ObservationIgnored private var playTask: Task<Void, Never>?
    @ObservationIgnored private var access: (origin: WeatherOrigin, authorizer: (any RelayAuthorizationProvider)?) =
        (.government, nil)

    init(transport: @escaping FlightWeatherLoader.Transport = FlightWeatherLoader.live) {
        self.transport = transport
        builder = RadarImageBuilder(transport: transport)
        Task { [builder] in await builder.removeFiles() }
    }

    /// Age of the shown frame.
    public func age(now: Date = Date()) -> TimeInterval? {
        selected.map { now.timeIntervalSince1970 - Double($0) / 1_000 }
    }

    /// Shows radar for the visible map. Cheap to call for every map movement.
    func show(_ area: MapArea, origin: WeatherOrigin, authorizer: (any RelayAuthorizationProvider)?) {
        access = (origin, authorizer)
        guard let area = Self.covered(area) else {
            problem = "There is no radar for this area."
            image = nil
            block = nil
            return
        }
        let listIsOld = Date().timeIntervalSince(listedAt) > Self.listMaxAge
        let wanted = RadarTileBlock(covering: area)
        let moved = wanted?.zoom != block?.zoom || !(block?.area.contains(area) ?? false)
        guard listIsOld || moved else { return }
        guard let wanted else {
            problem = "Zoom in to see radar."
            return
        }
        if moved {
            block = wanted
            images = [:]
        }
        load(listing: listIsOld)
    }

    /// The part of an area that the mosaic has data for.
    static func covered(_ area: MapArea) -> MapArea? {
        coverage.lazy.compactMap { $0.intersection(area) }.first
    }

    public func hide() {
        loadTask?.cancel()
        stop()
        image = nil
        block = nil
        images = [:]
        isLoading = false
    }

    public func select(_ frame: Int64) {
        stop()
        selected = frame
        image = images[frame] ?? image
        if images[frame] == nil { load(listing: false) }
    }

    public func togglePlaying() {
        guard !isPlaying else { return stop() }
        isPlaying = true
        load(listing: false)
        playTask = Task { [weak self] in
            while !Task.isCancelled, let self {
                self.advance()
                try? await Task.sleep(for: self.selected == self.frames.last ? Self.lastFrameTime : Self.frameTime)
            }
        }
    }

    private func stop() {
        playTask?.cancel()
        playTask = nil
        isPlaying = false
    }

    /// Next frame that is downloaded, so the loop never shows one time under another's label.
    private func advance() {
        let ready = frames.filter { images[$0] != nil }
        guard !ready.isEmpty else { return }
        let next = ready.first { $0 > selected ?? .min } ?? ready[0]
        selected = next
        image = images[next]
    }

    private func load(listing: Bool) {
        loadTask?.cancel()
        isLoading = true
        loadTask = Task { [weak self] in
            if listing { await self?.listFrames() }
            await self?.loadImages()
            if !Task.isCancelled { self?.isLoading = false }
        }
    }

    private func listFrames() async {
        for origin in access.origin == .government ? [access.origin] : [access.origin, .government] {
            guard let wanted = try? PlanningBridge.radarFramesRequest(origin),
                  let url = URL(string: wanted.url) else { continue }
            var request = URLRequest(url: url)
            request.timeoutInterval = 15
            request.setValue("FlightPlanning/1.0", forHTTPHeaderField: "User-Agent")
            if wanted.needsSession {
                guard let authorizer = access.authorizer,
                      (try? await authorizer.authorize(&request)) != nil else { continue }
            }
            guard let (data, response) = try? await transport(request),
                  (response as? HTTPURLResponse)?.statusCode == 200,
                  let listed = try? PlanningBridge.radarFrames(data), !listed.isEmpty else { continue }
            guard !Task.isCancelled else { return }
            take(listed)
            return
        }
        guard !Task.isCancelled else { return }
        problem = "Radar is not available right now."
    }

    private func take(_ listed: [Int64]) {
        let wasNewest = selected == nil || selected == frames.last
        frames = Self.loop(of: listed)
        listedAt = Date()
        problem = nil
        images = images.filter { frames.contains($0.key) }
        if wasNewest || !frames.contains(selected ?? 0) { selected = frames.last }
    }

    /// The newest frame and earlier ones about ten minutes apart, for one hour.
    static func loop(of listed: [Int64]) -> [Int64] {
        guard let newest = listed.max() else { return [] }
        var chosen = [newest]
        for frame in listed.sorted(by: >) where newest - frame <= loopLengthMs {
            if let last = chosen.last, last - frame >= frameSpacingMs { chosen.append(frame) }
        }
        return chosen.reversed()
    }

    /// Loads the shown frame first; the rest only for the loop.
    private func loadImages() async {
        guard let block, let selected else { return }
        let rest = isPlaying ? frames.reversed().filter { $0 != selected } : []
        for frame in [selected] + rest where images[frame] == nil || images[frame]?.isPartial == true {
            let built = await builder.image(
                validUnixMs: frame, block: block, origin: access.origin, authorizer: access.authorizer
            )
            guard !Task.isCancelled, self.block == block else { return }
            guard let built else {
                if frame == self.selected { problem = "Radar is not available right now." }
                continue
            }
            images[frame] = built
            if frame == self.selected { image = built }
        }
    }
}

extension FlightDeckController {
    /// Shows radar over the visible map.
    public func showRadar(over area: MapArea) async {
        let settings = briefingSettingsStore.loadSettings()
        let authorizer = try? briefingSettingsStore.makeAuthorizer(for: settings)
        let origin = await WeatherRelayProbe.shared.origin(for: authorizer == nil ? nil : settings.normalizedBaseURL)
        guard !Task.isCancelled else { return }
        radar.show(area, origin: origin, authorizer: authorizer)
    }
}
