import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Terrain for tiles no installed pack holds: offline outside the downloaded regions, or deeper
/// than the most detailed pack. Without this the map shows a hole or a step at a region's edge.
/// The nearest ancestor tile a pack holds is upsampled by bilinear interpolation of decoded
/// elevation (metres, not Terrarium bytes, whose carries would interpolate into steps), then
/// re-encoded as a Terrarium PNG.
extension TerrainTiles {
    /// Deepest ancestor gap filled; at 4 levels a 512 px ancestor gives 32 px of real data per tile.
    public static let maxUpsampleDepth = 6

    /// A Terrarium PNG for `(z, x, y)` upsampled from its nearest held ancestor, or `nil` when no
    /// pack holds one within ``maxUpsampleDepth`` levels.
    public func upsampledTile(z: Int, x: Int, y: Int) -> Data? {
        guard z > 0 else { return nil }
        for depth in 1...min(Self.maxUpsampleDepth, z) {
            let ancestorX = x >> depth, ancestorY = y >> depth
            guard let bytes = tileData(z: z - depth, x: ancestorX, y: ancestorY) else { continue }
            guard let grid = TerrainElevationGrid(terrariumImage: bytes) else { return nil }
            let child = grid.upsampled(
                depth: depth,
                childX: x - (ancestorX << depth),
                childY: y - (ancestorY << depth)
            )
            return child.terrariumPng()
        }
        return nil
    }
}

/// Elevation samples of one tile, in metres, row-major from the top-left.
struct TerrainElevationGrid {
    let width: Int
    let height: Int
    let metres: [Float]

    /// Decodes a Terrarium tile (any format ImageIO reads, such as WebP or PNG).
    init?(terrariumImage data: Data) {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              let rgba = Self.rgbaPixels(of: image) else { return nil }
        width = image.width
        height = image.height
        metres = stride(from: 0, to: rgba.count, by: 4).map { i in
            Float(rgba[i]) * 256 + Float(rgba[i + 1]) + Float(rgba[i + 2]) / 256 - 32768
        }
    }

    init(width: Int, height: Int, metres: [Float]) {
        self.width = width
        self.height = height
        self.metres = metres
    }

    /// The sub-tile `(childX, childY)` of this tile `depth` levels down, at this tile's size.
    /// Pixel centres map onto the ancestor's pixel centres, clamped at its edges.
    func upsampled(depth: Int, childX: Int, childY: Int) -> TerrainElevationGrid {
        let span = 1 << depth
        let scaleX = Float(width) / Float(span * width)
        let scaleY = Float(height) / Float(span * height)
        let originX = Float(childX * width) / Float(span)
        let originY = Float(childY * height) / Float(span)
        var out = [Float](repeating: 0, count: width * height)
        for row in 0..<height {
            let sy = min(max(originY + (Float(row) + 0.5) * scaleY - 0.5, 0), Float(height - 1))
            let y0 = Int(sy), y1 = min(y0 + 1, height - 1), fy = sy - Float(y0)
            for col in 0..<width {
                let sx = min(max(originX + (Float(col) + 0.5) * scaleX - 0.5, 0), Float(width - 1))
                let x0 = Int(sx), x1 = min(x0 + 1, width - 1), fx = sx - Float(x0)
                let top = metres[y0 * width + x0] * (1 - fx) + metres[y0 * width + x1] * fx
                let bottom = metres[y1 * width + x0] * (1 - fx) + metres[y1 * width + x1] * fx
                out[row * width + col] = top * (1 - fy) + bottom * fy
            }
        }
        return TerrainElevationGrid(width: width, height: height, metres: out)
    }

    /// The grid as a Terrarium PNG: `R*256 + G + B/256 - 32768` metres.
    func terrariumPng() -> Data? {
        var bytes = [UInt8](repeating: 255, count: width * height * 4)
        for (i, value) in metres.enumerated() {
            let shifted = min(max(Double(value) + 32768, 0), 65535.996)
            let whole = shifted.rounded(.down)
            bytes[i * 4] = UInt8(Int(whole) >> 8)
            bytes[i * 4 + 1] = UInt8(Int(whole) & 0xFF)
            bytes[i * 4 + 2] = UInt8(min(((shifted - whole) * 256).rounded(), 255))
        }
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let provider = CGDataProvider(data: Data(bytes) as CFData),
              let image = CGImage(
                  width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                  bytesPerRow: width * 4, space: space,
                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent
              ) else { return nil }
        let out = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(out, UTType.png.identifier as CFString, 1, nil)
        else { return nil }
        CGImageDestinationAddImage(destination, image, nil)
        return CGImageDestinationFinalize(destination) ? out as Data : nil
    }

    /// RGBA8 pixels exactly as stored: drawn in the image's own RGB colour space, so no colour
    /// conversion alters the encoded elevation.
    private static func rgbaPixels(of image: CGImage) -> [UInt8]? {
        let space = image.colorSpace.flatMap { $0.model == .rgb ? $0 : nil }
            ?? CGColorSpace(name: CGColorSpace.sRGB)
        guard let space else { return nil }
        var pixels = [UInt8](repeating: 0, count: image.width * image.height * 4)
        let drawn = pixels.withUnsafeMutableBytes { buffer -> Bool in
            guard let context = CGContext(
                data: buffer.baseAddress, width: image.width, height: image.height, bitsPerComponent: 8,
                bytesPerRow: image.width * 4, space: space,
                bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
            ) else { return false }
            context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
            return true
        }
        return drawn ? pixels : nil
    }
}
