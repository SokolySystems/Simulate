import CoreGraphics
import CryptoKit
import Foundation
import ImageIO
import Testing
import UniformTypeIdentifiers
@testable import FlightDeckKit

@Suite("AeroChartTileProxy opaque white collar sanitization")
struct AeroChartTileProxyWhiteCollarTests {
    private static func makeJpeg(
        width: Int = 256,
        height: Int = 256,
        pixel: (Int, Int) -> (UInt8, UInt8, UInt8)
    ) throws -> Data {
        var rgba = [UInt8](repeating: 255, count: width * height * 4)
        for y in 0..<height {
            for x in 0..<width {
                let (r, g, b) = pixel(x, y)
                let p = (y * width + x) * 4
                rgba[p] = r
                rgba[p + 1] = g
                rgba[p + 2] = b
                rgba[p + 3] = 255
            }
        }
        let cs = CGColorSpaceCreateDeviceRGB()
        let provider = try #require(CGDataProvider(data: Data(rgba) as CFData))
        let img = try #require(
            CGImage(
                width: width,
                height: height,
                bitsPerComponent: 8,
                bitsPerPixel: 32,
                bytesPerRow: width * 4,
                space: cs,
                bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                provider: provider,
                decode: nil,
                shouldInterpolate: false,
                intent: .defaultIntent
            )
        )
        let out = NSMutableData()
        let dest = try #require(CGImageDestinationCreateWithData(out, UTType.jpeg.identifier as CFString, 1, nil))
        let options: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: 0.9]
        CGImageDestinationAddImage(dest, img, options as CFDictionary)
        #expect(CGImageDestinationFinalize(dest))
        return out as Data
    }

    private static func decodeStraightRgba(_ data: Data) throws -> (width: Int, height: Int, pixels: [UInt8]) {
        let src = try #require(CGImageSourceCreateWithData(data as CFData, nil))
        let img = try #require(CGImageSourceCreateImageAtIndex(src, 0, nil))
        let w = img.width
        let h = img.height
        let providerData = try #require(img.dataProvider?.data) as Data
        let bytesPerRow = img.bytesPerRow
        if img.alphaInfo == .last && bytesPerRow == w * 4 && providerData.count >= w * h * 4 {
            return (w, h, [UInt8](providerData.prefix(w * h * 4)))
        }
        var rgba = [UInt8](repeating: 0, count: w * h * 4)
        let cs = CGColorSpaceCreateDeviceRGB()
        let ctx = try #require(
            CGContext(
                data: &rgba,
                width: w,
                height: h,
                bitsPerComponent: 8,
                bytesPerRow: w * 4,
                space: cs,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
        )
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
        return (w, h, rgba)
    }

    private static func sha256Hex(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    @Test("VFR Terminal PMTiles blank white JPEGs return 404 and neatline edge JPEGs become transparent PNGs")
    func terminalPmtilesSanitizesBlankAndNeatlineTilesEndToEnd() async throws {
        // Reproduces the 2026-12-24 FAA VFR_Terminal ArcGIS JPEG switch around the NY TAC NW corner:
        // (10,299,383) interior chart, (10,298,383) west neatline sliver, (10,299,382) north neatline
        // sliver, (10,298,382) NW corner 16x16 sliver, (10,299,381) & (10,295,376) wholly blank #FDFDFD.
        let interiorJpeg = try Self.makeJpeg { x, y in
            // Include an interior white frequency box (CTC NEW YORK APP) plus a small 40px white
            // border patch simulating Anchorage PANC white terrain so false positives would fail.
            if (80...160).contains(x) && (100...130).contains(y) {
                return (255, 255, 255)
            }
            if x < 40 && (100..<140).contains(y) {
                return (255, 255, 255)
            }
            return (175, 198, 162)
        }
        let westEdgeJpeg = try Self.makeJpeg { x, _ in
            if x < 240 { return (253, 253, 253) }
            if x == 240 { return (30, 35, 32) }
            return (170, 195, 158)
        }
        let northEdgeJpeg = try Self.makeJpeg { _, y in
            if y < 240 { return (253, 253, 253) }
            if y == 240 { return (28, 34, 30) }
            return (170, 195, 158)
        }
        let nwCornerJpeg = try Self.makeJpeg { x, y in
            if x >= 240 && y >= 240 { return (140, 175, 160) }
            return (253, 253, 253)
        }
        let blankJpeg = try Self.makeJpeg { _, _ in (253, 253, 253) }

        let tilesByCoord: [Tile: Data] = [
            Tile(z: 10, x: 299, y: 383): interiorJpeg,
            Tile(z: 10, x: 298, y: 383): westEdgeJpeg,
            Tile(z: 10, x: 299, y: 382): northEdgeJpeg,
            Tile(z: 10, x: 298, y: 382): nwCornerJpeg,
            Tile(z: 10, x: 299, y: 381): blankJpeg,
            Tile(z: 10, x: 295, y: 376): blankJpeg,
        ]
        let archiveData = TestArchive.make(Array(tilesByCoord.keys), zooms: 10...12) { tilesByCoord[$0] ?? blankJpeg }

        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("proxy-white-collar-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)

        let tacUrl = tmpDir.appendingPathComponent("vfr_terminal.pmtiles")
        try archiveData.write(to: tacUrl)

        let effFrom = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-24T09:01:00Z"))
        let effUntil = try #require(AiracCycleGrid.parseIso8601Utc("2027-02-18T09:01:00Z"))
        let evalUtc = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-31T22:57:00Z"))

        let tacPack = InstalledAeroPack(
            authority: .faaVfrTerminal,
            airacCode: "2613",
            effectiveDate: "2026-12-24",
            expiresDate: "2027-02-18",
            effectiveFromUtc: effFrom,
            effectiveUntilUtc: effUntil,
            sha256Hex: Self.sha256Hex(archiveData),
            sizeBytes: Int64(archiveData.count),
            minZoom: 10,
            maxZoom: 12,
            bounds: [-180.0, 17.3, -63.98, 71.64],
            filePath: tacUrl.path,
            isBundledSeed: false
        )

        let proxy = AeroChartTileProxy(
            cacheRootDirectory: tmpDir.appendingPathComponent("cache"),
            enableUpstreamFetch: false
        )
        proxy.setNetworkReachableOverrideForTesting(false)
        proxy.configureActivePacks(
            ResolvedAeroPackSet(
                airspace: nil,
                waypoints: nil,
                vfrSectional: nil,
                vfrTerminal: tacPack,
                ifrLow: nil,
                ifrHigh: nil
            ),
            referenceUtcOverride: evalUtc
        )
        let port = try #require(proxy.startIfNeeded())
        let base = "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrTerminal.rawValue)/2026-12-24"

        // 1. Blank outside-TAC tiles return 404 (first from PMTiles, then from memory negative cache).
        let blankUrl = try #require(URL(string: "\(base)/10/299/381"))
        let (_, rBlank1) = try await URLSession.shared.data(from: blankUrl)
        let httpBlank1 = try #require(rBlank1 as? HTTPURLResponse)
        #expect(httpBlank1.statusCode == 404)
        #expect(httpBlank1.value(forHTTPHeaderField: "X-Sokoly-Tile-Tier") == "pmtiles-blank")

        let (_, rBlank2) = try await URLSession.shared.data(from: blankUrl)
        let httpBlank2 = try #require(rBlank2 as? HTTPURLResponse)
        #expect(httpBlank2.statusCode == 404)
        #expect(httpBlank2.value(forHTTPHeaderField: "X-Sokoly-Tile-Tier") == "mem-blank")

        // Second distinct outside-TAC tile hits knownBlankJpegs fast path and also returns 404.
        let syrUrl = try #require(URL(string: "\(base)/10/295/376"))
        let (_, rSyr) = try await URLSession.shared.data(from: syrUrl)
        #expect((rSyr as? HTTPURLResponse)?.statusCode == 404)

        // 2. West neatline edge tile converts exterior white collar to alpha=0 PNG while keeping chart opaque.
        let westUrl = try #require(URL(string: "\(base)/10/298/383"))
        let (westBody, rWest) = try await URLSession.shared.data(from: westUrl)
        let httpWest = try #require(rWest as? HTTPURLResponse)
        #expect(httpWest.statusCode == 200)
        #expect(httpWest.value(forHTTPHeaderField: "Content-Type") == "image/png")
        let westDecoded = try Self.decodeStraightRgba(westBody)
        #expect(westDecoded.width == 256 && westDecoded.height == 256)
        // Exterior west pixel (10, 128) is transparent; interior east pixel (248, 128) is opaque chart.
        #expect(westDecoded.pixels[(128 * 256 + 10) * 4 + 3] == 0)
        #expect(westDecoded.pixels[(128 * 256 + 248) * 4 + 3] == 255)

        // 3. North neatline edge tile & NW corner 16x16 sliver keep chart pixels opaque and exterior alpha=0.
        let northUrl = try #require(URL(string: "\(base)/10/299/382"))
        let (northBody, rNorth) = try await URLSession.shared.data(from: northUrl)
        #expect((rNorth as? HTTPURLResponse)?.statusCode == 200)
        #expect((rNorth as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Type") == "image/png")
        let northDecoded = try Self.decodeStraightRgba(northBody)
        #expect(northDecoded.pixels[(10 * 256 + 128) * 4 + 3] == 0)
        #expect(northDecoded.pixels[(248 * 256 + 128) * 4 + 3] == 255)

        let cornerUrl = try #require(URL(string: "\(base)/10/298/382"))
        let (cornerBody, rCorner) = try await URLSession.shared.data(from: cornerUrl)
        #expect((rCorner as? HTTPURLResponse)?.statusCode == 200)
        #expect((rCorner as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Type") == "image/png")
        let cornerDecoded = try Self.decodeStraightRgba(cornerBody)
        #expect(cornerDecoded.pixels[(10 * 256 + 10) * 4 + 3] == 0)
        #expect(cornerDecoded.pixels[(250 * 256 + 250) * 4 + 3] == 255)

        // 4. Interior chart tile (with internal white box and 40px white border feature) stays untouched JPEG.
        let intUrl = try #require(URL(string: "\(base)/10/299/383"))
        let (intBody, rInt) = try await URLSession.shared.data(from: intUrl)
        let httpInt = try #require(rInt as? HTTPURLResponse)
        #expect(httpInt.statusCode == 200)
        #expect(httpInt.value(forHTTPHeaderField: "Content-Type") == "image/jpeg")
        #expect(intBody == interiorJpeg)
    }

    @Test("Authority rules preserve IFR white paper, Sectional partial white features, and PNGs")
    func authoritySanitizationRulesAreScopedSafely() throws {
        let blankJpeg = try Self.makeJpeg { _, _ in (253, 253, 253) }
        let halfWhiteJpeg = try Self.makeJpeg { x, _ in
            x < 128 ? (253, 253, 253) : (165, 195, 155)
        }

        // IFR Low and IFR High have legitimate white paper backgrounds and must never be modified.
        #expect(
            AeroChartTileProxy.sanitizeChartTile(blankJpeg, contentType: "image/jpeg", authority: .faaIfrLow)
                == .tile(blankJpeg, contentType: "image/jpeg")
        )
        #expect(
            AeroChartTileProxy.sanitizeChartTile(blankJpeg, contentType: "image/jpeg", authority: .faaIfrHigh)
                == .tile(blankJpeg, contentType: "image/jpeg")
        )

        // VFR Sectional drops 100% solid outside-coverage blank tiles, but never alters partial white regions.
        #expect(
            AeroChartTileProxy.sanitizeChartTile(blankJpeg, contentType: "image/jpeg", authority: .faaVfrSectional)
                == .blank
        )
        #expect(
            AeroChartTileProxy.sanitizeChartTile(halfWhiteJpeg, contentType: "image/jpeg", authority: .faaVfrSectional)
                == .tile(halfWhiteJpeg, contentType: "image/jpeg")
        )

        // Already-PNG tiles bypass JPEG collar stripping untouched.
        let fakePng = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x00])
        #expect(
            AeroChartTileProxy.sanitizeChartTile(fakePng, contentType: "image/png", authority: .faaVfrTerminal)
                == .tile(fakePng, contentType: "image/png")
        )
    }

    @Test("Tier 2 disk cache heals previously persisted blank and collar JPEGs")
    func diskCacheSanitizesStaleBlankAndCollarTiles() async throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("proxy-disk-collar-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        let cacheRoot = tmpDir.appendingPathComponent("cache", isDirectory: true)
        let sentinelUrl = tmpDir.appendingPathComponent("offline_tile_cache.json")
        try FileManager.default.createDirectory(at: cacheRoot, withIntermediateDirectories: true)
        try Data("{}".utf8).write(to: sentinelUrl)

        let effFrom = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-24T09:01:00Z"))
        let effUntil = try #require(AiracCycleGrid.parseIso8601Utc("2027-02-18T09:01:00Z"))
        let evalUtc = try #require(AiracCycleGrid.parseIso8601Utc("2026-12-31T22:57:00Z"))

        let tacSentinel = InstalledAeroPack(
            authority: .faaVfrTerminal,
            airacCode: "2613",
            effectiveDate: "2026-12-24",
            expiresDate: "2027-02-18",
            effectiveFromUtc: effFrom,
            effectiveUntilUtc: effUntil,
            sha256Hex: "00",
            sizeBytes: 2,
            minZoom: 10,
            maxZoom: 12,
            bounds: [-180.0, 17.3, -63.98, 71.64],
            filePath: sentinelUrl.path,
            isBundledSeed: false
        )

        let blankDir = cacheRoot
            .appendingPathComponent(AeroDataAuthority.faaVfrTerminal.rawValue, isDirectory: true)
            .appendingPathComponent("2026-12-24/10/297", isDirectory: true)
        let edgeDir = cacheRoot
            .appendingPathComponent(AeroDataAuthority.faaVfrTerminal.rawValue, isDirectory: true)
            .appendingPathComponent("2026-12-24/10/298", isDirectory: true)
        try FileManager.default.createDirectory(at: blankDir, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: edgeDir, withIntermediateDirectories: true)

        let blankTileFile = blankDir.appendingPathComponent("384.tile")
        let blankMissFile = blankDir.appendingPathComponent("384.miss")
        let edgeTileFile = edgeDir.appendingPathComponent("384.tile")
        try Self.makeJpeg { _, _ in (253, 253, 253) }.write(to: blankTileFile)
        try Self.makeJpeg { x, _ in x < 235 ? (253, 253, 253) : (150, 185, 140) }.write(to: edgeTileFile)

        let proxy = AeroChartTileProxy(cacheRootDirectory: cacheRoot, enableUpstreamFetch: false)
        proxy.setNetworkReachableOverrideForTesting(false)
        proxy.configureActivePacks(
            ResolvedAeroPackSet(
                airspace: nil,
                waypoints: nil,
                vfrSectional: nil,
                vfrTerminal: tacSentinel,
                ifrLow: nil,
                ifrHigh: nil
            ),
            referenceUtcOverride: evalUtc
        )
        let port = try #require(proxy.startIfNeeded())
        let base = "http://127.0.0.1:\(port)/tiles/\(AeroDataAuthority.faaVfrTerminal.rawValue)/2026-12-24"

        let (_, blankResp) = try await URLSession.shared.data(from: try #require(URL(string: "\(base)/10/297/384")))
        let httpBlank = try #require(blankResp as? HTTPURLResponse)
        #expect(httpBlank.statusCode == 404)
        #expect(httpBlank.value(forHTTPHeaderField: "X-Sokoly-Tile-Tier") == "disk-blank")
        #expect(!FileManager.default.fileExists(atPath: blankTileFile.path))
        #expect(FileManager.default.fileExists(atPath: blankMissFile.path))

        let (edgeData, edgeResp) = try await URLSession.shared.data(from: try #require(URL(string: "\(base)/10/298/384")))
        let httpEdge = try #require(edgeResp as? HTTPURLResponse)
        #expect(httpEdge.statusCode == 200)
        #expect(httpEdge.value(forHTTPHeaderField: "Content-Type") == "image/png")
        let upgradedDiskBytes = try Data(contentsOf: edgeTileFile)
        #expect(upgradedDiskBytes.starts(with: [0x89, 0x50, 0x4E, 0x47]))
        #expect(upgradedDiskBytes == edgeData)
    }
}
