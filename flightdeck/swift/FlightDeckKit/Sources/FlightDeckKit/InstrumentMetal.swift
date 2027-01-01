import Metal
import simd

/// GPU bitmap atlas packed from Rust `PANEL_GLYPHS` (`InstrumentGlyphAtlas`) for crisp 90 Hz traffic labels.
public final class InstrumentGlyphTexture {
    public struct Entry {
        public let u0: Float
        public let v0: Float
        public let u1: Float
        public let v1: Float
    }

    public let texture: MTLTexture
    public let cellWidth: Int
    public let cellHeight: Int
    public let advance: Int
    private let entries: [UInt32: Entry]

    public init?(device: MTLDevice, atlas: InstrumentGlyphAtlas) {
        self.cellWidth = max(atlas.cellWidth, 5)
        self.cellHeight = max(atlas.cellHeight, 7)
        self.advance = max(atlas.advance, 6)

        let present = atlas.coveredScalars
        let cols = 16
        let rows = max((present.count + cols - 1) / cols, 1)
        let pad = 1
        let strideW = cellWidth + pad * 2
        let strideH = cellHeight + pad * 2
        let texW = cols * strideW
        let texH = rows * strideH
        var pixels = [UInt8](repeating: 0, count: texW * texH)
        var map: [UInt32: Entry] = [:]
        map.reserveCapacity(present.count)

        for (idx, scalar) in present.enumerated() {
            guard let glyphRows = atlas.rows(for: scalar) else { continue }
            let col = idx % cols
            let row = idx / cols
            let ox = col * strideW + pad
            let oy = row * strideH + pad
            for ry in 0..<min(glyphRows.count, cellHeight) {
                let bits = glyphRows[ry]
                for rx in 0..<cellWidth {
                    let on = (bits & (1 << (cellWidth - 1 - rx))) != 0
                    if on {
                        pixels[(oy + ry) * texW + (ox + rx)] = 255
                    }
                }
            }
            map[scalar] = Entry(
                u0: Float(ox) / Float(texW),
                v0: Float(oy) / Float(texH),
                u1: Float(ox + cellWidth) / Float(texW),
                v1: Float(oy + cellHeight) / Float(texH)
            )
        }

        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .r8Unorm,
            width: texW,
            height: texH,
            mipmapped: false
        )
        desc.storageMode = .shared
        desc.usage = .shaderRead
        guard let tex = device.makeTexture(descriptor: desc) else { return nil }
        tex.label = "XR PANEL_GLYPHS Atlas"
        pixels.withUnsafeBytes { raw in
            if let base = raw.baseAddress {
                tex.replace(
                    region: MTLRegionMake2D(0, 0, texW, texH),
                    mipmapLevel: 0,
                    withBytes: base,
                    bytesPerRow: texW
                )
            }
        }
        self.texture = tex
        self.entries = map
    }

    /// The instrument scene must fail closed on a missing glyph.
    func exact(_ scalar: UInt32) -> Entry? { entries[scalar] }

    /// XR traffic label fallback for an unsupported character.
    public func entry(for scalar: UInt32) -> Entry? {
        entries[scalar] ?? entries[UInt32(Character("?").asciiValue ?? 63)]
    }
}

/// Screen-space stroke frame shared by stereo capsules and flat, butt-ended strokes.
public struct InstrumentSegment {
    public let length: Float
    public let radius: Float
    let tangent: SIMD2<Float>
    let normal: SIMD2<Float>

    public init?(delta: SIMD2<Float>, width: Float) {
        let length = simd_length(delta)
        guard length > 0.001, length.isFinite, width > 0, width.isFinite else { return nil }
        self.length = length
        radius = width * 0.5
        tangent = delta / length
        normal = SIMD2(-tangent.y, tangent.x)
    }

    public func offset(along: Float, across: Float) -> SIMD2<Float> {
        tangent * along + normal * across
    }
}
