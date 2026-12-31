import Foundation
import IndicateAppleDisplay
import Metal
import simd

/// A rigid transform, local quad and primitive parameters. Layout matches Item in the shader.
struct HudItem {
    var transform: SIMD4<Float>
    var bounds: SIMD4<Float>
    var color: SIMD4<Float>
    var parameters: SIMD4<Float>
    var kind: UInt32
    var clip: UInt32
    var first: UInt32 = 0
    var count: UInt32 = 0
}

/// Ownership passes to the command buffer until completion. A busy slot is never overwritten.
final class HudSlot: @unchecked Sendable {
    static let capacity = 16_384
    static let maxPoints = 32_768
    let items: MTLBuffer
    let points: MTLBuffer
    private let lock = NSLock()
    private var busy = false
    var used = 0
    var vertices = 0

    init(device: MTLDevice) throws {
        guard let items = device.makeBuffer(length: Self.capacity * MemoryLayout<HudItem>.stride, options: .storageModeShared),
              let points = device.makeBuffer(length: Self.maxPoints * MemoryLayout<SIMD2<Float>>.stride, options: .storageModeShared)
        else { throw SceneRenderError.contextUnavailable }
        self.items = items
        self.points = points
    }

    func acquire() -> Bool {
        lock.withLock {
            guard !busy else { return false }
            busy = true
            used = 0
            vertices = 0
            return true
        }
    }

    func release() { lock.withLock { busy = false } }

    func append(_ item: HudItem) throws {
        guard used < Self.capacity else { throw SceneRenderError.contextUnavailable }
        items.contents().assumingMemoryBound(to: HudItem.self)[used] = item
        used += 1
    }

    func point(_ p: SIMD2<Float>) throws {
        guard vertices < Self.maxPoints else { throw SceneRenderError.contextUnavailable }
        points.contents().assumingMemoryBound(to: SIMD2<Float>.self)[vertices] = p
        vertices += 1
    }
}

/// A busy GPU can defer an entire frame. Errors while building a scene still throw.
enum HudPaintResult { case encoded, skipped }

/// Encodes the current validated scene over the terrain blit, in producer order.
/// The pipelines and three bounded slots are built once on a background queue.
public final class PadHudPainter: @unchecked Sendable {
    private let slots: [HudSlot]
    private let atlas: InstrumentGlyphTexture
    private let pipeline: MTLRenderPipelineState

    public init(device: MTLDevice, atlas: InstrumentGlyphAtlas) throws {
        guard let texture = InstrumentGlyphTexture(device: device, atlas: atlas) else {
            throw SceneRenderError.textWithoutAtlas
        }
        self.atlas = texture
        slots = try (0..<3).map { _ in try HudSlot(device: device) }
        let library = try device.makeLibrary(source: Self.source, options: nil)
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = library.makeFunction(name: "hudVertex")
        descriptor.fragmentFunction = library.makeFunction(name: "hudFragment")
        guard let color = descriptor.colorAttachments[0] else { throw SceneRenderError.contextUnavailable }
        color.pixelFormat = .bgra8Unorm
        color.isBlendingEnabled = true
        color.sourceRGBBlendFactor = .sourceAlpha
        color.sourceAlphaBlendFactor = .one
        color.destinationRGBBlendFactor = .oneMinusSourceAlpha
        color.destinationAlphaBlendFactor = .oneMinusSourceAlpha
        pipeline = try device.makeRenderPipelineState(descriptor: descriptor)
    }

    func draw(
        _ bytes: [UInt8], into texture: MTLTexture, command: MTLCommandBuffer, room: CGSize, clear: Bool
    ) throws -> HudPaintResult {
        guard let slot = slots.first(where: { $0.acquire() }) else { return .skipped }
        do {
            let canvas = CGSize(width: texture.width, height: texture.height)
            var encoder = HudGeometry(slot: slot, atlas: atlas, canvas: canvas, room: room)
            try encoder.build(bytes)
            let pass = MTLRenderPassDescriptor()
            pass.colorAttachments[0].texture = texture
            pass.colorAttachments[0].loadAction = clear ? .clear : .load
            pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
            pass.colorAttachments[0].storeAction = .store
            guard let render = command.makeRenderCommandEncoder(descriptor: pass) else {
                throw SceneRenderError.contextUnavailable
            }
            var size = SIMD2(Float(texture.width), Float(texture.height))
            render.setRenderPipelineState(pipeline)
            render.setVertexBuffer(slot.items, offset: 0, index: 0)
            render.setVertexBytes(&size, length: MemoryLayout.size(ofValue: size), index: 1)
            render.setFragmentBuffer(slot.items, offset: 0, index: 0)
            render.setFragmentBuffer(slot.points, offset: 0, index: 1)
            render.setFragmentTexture(atlas.texture, index: 0)
            render.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: slot.used)
            render.endEncoding()
            command.addCompletedHandler { _ in slot.release() }
            return .encoded
        } catch {
            slot.release()
            throw error
        }
    }
}
