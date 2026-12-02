import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Offline terrain", .serialized)
struct TerrainTilesTests {
    /// A PMTiles v3 archive holding one uncompressed z0 tile, `payload`, and zooms 0...`maxZoom`.
    private static func pack(maxZoom: UInt8, payload: Data) throws -> String {
        func varint(_ value: UInt64, into buffer: inout Data) {
            var rest = value
            repeat {
                var byte = UInt8(rest & 0x7F)
                rest >>= 7
                if rest != 0 { byte |= 0x80 }
                buffer.append(byte)
            } while rest != 0
        }
        var root = Data()
        for value in [1, 0, 1, UInt64(payload.count), 1] as [UInt64] { varint(value, into: &root) }
        var header = Data(count: 127)
        header.replaceSubrange(0..<7, with: Data("PMTiles".utf8))
        header[7] = 3
        func u64(_ value: UInt64, at offset: Int) {
            for i in 0..<8 { header[offset + i] = UInt8((value >> (8 * UInt64(i))) & 0xFF) }
        }
        u64(127, at: 8)
        u64(UInt64(root.count), at: 16)
        u64(UInt64(127 + root.count), at: 56)
        header[97] = 1
        header[98] = 1
        header[101] = maxZoom
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("dem-\(UUID().uuidString).pmtiles")
        try (header + root + payload).write(to: url)
        return url.path
    }

    @Test("The most detailed pack that holds a tile serves it")
    func detailedPackWins() throws {
        let global = try Self.pack(maxZoom: 8, payload: Data("global".utf8))
        let region = try Self.pack(maxZoom: 12, payload: Data("region".utf8))
        defer { for path in [global, region] { try? FileManager.default.removeItem(atPath: path) } }
        let tiles = TerrainTiles()
        #expect(tiles.isEmpty && tiles.maxZoom == nil)
        tiles.configure(paths: [global, region])
        #expect(tiles.tileData(z: 0, x: 0, y: 0) == Data("region".utf8))
        #expect(tiles.maxZoom == 12)
        #expect(tiles.tileData(z: 3, x: 1, y: 1) == nil)
        tiles.configure(paths: [global])
        #expect(tiles.tileData(z: 0, x: 0, y: 0) == Data("global".utf8))
    }

    /// A 64 px Terrarium tile whose elevation rises 10 m per pixel eastward from 1000 m.
    private static func ramp() -> TerrainElevationGrid {
        TerrainElevationGrid(width: 64, height: 64, metres: (0..<64 * 64).map { Float(1000 + ($0 % 64) * 10) })
    }

    @Test("Terrarium PNG encoding keeps elevation to within 1/256 m")
    func terrariumRoundTrip() throws {
        let grid = TerrainElevationGrid(width: 4, height: 1, metres: [-410.25, 0, 1234.5, 8848.75])
        let png = try #require(grid.terrariumPng())
        let decoded = try #require(TerrainElevationGrid(terrariumImage: png))
        for (a, b) in zip(grid.metres, decoded.metres) { #expect(abs(a - b) <= 1.0 / 256) }
    }

    @Test("Upsampling interpolates elevation smoothly: a ramp stays a ramp, continuous across sibling tiles")
    func upsampleIsSmooth() {
        let ramp = Self.ramp()
        let west = ramp.upsampled(depth: 1, childX: 0, childY: 0)
        let east = ramp.upsampled(depth: 1, childX: 1, childY: 0)
        // Each child pixel is half an ancestor pixel: 5 m apart, away from the clamped outer edges.
        #expect(abs(west.metres[11] - west.metres[10] - 5) < 0.01)
        #expect(abs(east.metres[20] - east.metres[19] - 5) < 0.01)
        // The east child continues where the west one ends, without a step.
        #expect(abs(east.metres[0] - west.metres[63] - 5) < 0.01)
        #expect(west.metres[0] >= 1000 && east.metres[63] <= 1630)
    }

    @Test("Offline, the proxy serves installed terrain, upsamples a held ancestor, and answers 404 past it")
    func proxyServesOfflineTerrain() async throws {
        let tile = try #require(Self.ramp().terrariumPng())
        let region = try Self.pack(maxZoom: 10, payload: tile)
        let proxy = AeroChartTileProxy.shared
        proxy.setNetworkReachableOverrideForTesting(false)
        proxy.terrainTiles.configure(paths: [region])
        defer {
            proxy.terrainTiles.configure(paths: [])
            proxy.setNetworkReachableOverrideForTesting(nil)
            try? FileManager.default.removeItem(atPath: region)
        }
        let template = try #require(proxy.terrainTileTemplateUrl())
        #expect(proxy.terrainMaxZoom() == 10)
        func get(_ z: Int, _ x: Int, _ y: Int) async throws -> (Int, Data) {
            let text = template.replacingOccurrences(of: "{z}", with: "\(z)")
                .replacingOccurrences(of: "{x}", with: "\(x)").replacingOccurrences(of: "{y}", with: "\(y)")
            let (data, response) = try await URLSession.shared.data(from: try #require(URL(string: text)))
            return ((response as? HTTPURLResponse)?.statusCode ?? 0, data)
        }
        let hit = try await get(0, 0, 0)
        #expect(hit.0 == 200 && hit.1 == tile)
        let upsampled = try await get(2, 3, 1)
        #expect(upsampled.0 == 200)
        let grid = try #require(TerrainElevationGrid(terrariumImage: upsampled.1))
        // Tile x = 3 of 4 at z2 is the east quarter of the ramp: 1480 m to 1630 m.
        #expect((grid.metres.min() ?? 0) >= 1475 && (grid.metres.max() ?? 0) <= 1631)
        let miss = try await get(9, 100, 200)
        #expect(miss.0 == 404)
    }
}
