import CompositorServices
import CoreGraphics
import CoreText
import FlightDeckKit
import IOSurface
import IndicateAppleDisplay
import Metal
import QuartzCore
import UIKit
import simd

/// IOSurface-backed `1200x600` RGBA8 sRGB canvas shared zero-copy between CoreGraphics and Metal.
private final class XrHudSurface {
    enum Failure: Error { case allocation }
    static let width = 1200
    static let height = 600
    static let rowBytes = 1200 * 4

    let surface: IOSurfaceRef
    let texture: MTLTexture
    private(set) var context: CGContext

    init(device: MTLDevice) throws {
        let properties: [CFString: Any] = [
            kIOSurfaceWidth: Self.width,
            kIOSurfaceHeight: Self.height,
            kIOSurfaceBytesPerElement: 4,
            kIOSurfaceBytesPerRow: Self.rowBytes,
            kIOSurfaceAllocSize: Self.rowBytes * Self.height,
            kIOSurfacePixelFormat: UInt32(0x5247_4241), // 'RGBA'
        ]
        guard let surface = IOSurfaceCreate(properties as CFDictionary),
              let context = Self.makeContext(surface)
        else {
            throw Failure.allocation
        }
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba8Unorm_srgb,
            width: Self.width,
            height: Self.height,
            mipmapped: false
        )
        descriptor.storageMode = .shared
        descriptor.usage = .shaderRead
        guard let texture = device.makeTexture(descriptor: descriptor, iosurface: surface, plane: 0) else {
            throw Failure.allocation
        }
        texture.label = "XR HWD Indicate Surface"
        self.surface = surface
        self.context = context
        self.texture = texture
    }

    func begin() { IOSurfaceLock(surface, [], nil) }
    func end() { IOSurfaceUnlock(surface, [], nil) }

    func resetContext() -> Bool {
        guard let fresh = Self.makeContext(surface) else { return false }
        context = fresh
        return true
    }

    func clearPixels() {
        memset(IOSurfaceGetBaseAddress(surface), 0, Self.rowBytes * Self.height)
    }

    private static func makeContext(_ surface: IOSurfaceRef) -> CGContext? {
        CGContext(
            data: IOSurfaceGetBaseAddress(surface),
            width: width,
            height: height,
            bitsPerComponent: 8,
            bytesPerRow: rowBytes,
            space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
        )
    }
}

/// Stereo Metal Pass 3 renderer combining:
/// 1. Triple-buffered Rust `Indicate` 2D `hwdOverlayScene` projected at optical infinity (`w = 0`),
///    smoothly switching between forward HUD and unobtrusive side-window compact corner readout.
/// 2. Direct capsule-stroked 3D conformal lines (halo + core): `hwd3dStrokesEnu`, cabin-fixed `-W-`
///    waterline, 3D runway outlines/centerlines/`3°` HITS gates, ADS-B traffic chevrons/velocity
///    vectors/co-altitude stems/off-boresight arrows, and `PANEL_GLYPHS` traffic data blocks.
final class XrHwdMetalRenderer {
    struct SymbologyLimits: Sendable {
        var airspaceMainMaxRangeNm: Float = 15.0
        var airspaceMainMaxVerticalFt: Float = 5_000.0
        var trafficMainMaxRangeNm: Float = 10.0
        var trafficMainMaxVerticalFt: Float = 3_000.0
        var trafficMainMaxCount: Int = 12
        var runwayMaxCount: Int = 8
        var offAxisCueMinThreat: Int = 1
        var offAxisCueRingNdcRadius: Float = 0.78
        var offAxisCueSizePx: Float = 14.0
        var offAxisCueMaxCount: Int = 3
    }

    private struct HudVertex {
        var position: SIMD4<Float>
        var uv: SIMD2<Float>
    }

    private struct LineVertex {
        var position: SIMD4<Float>
        var color: SIMD4<Float>
        var capsule: SIMD4<Float>
    }

    private struct FillVertex {
        var position: SIMD4<Float>
        var color: SIMD4<Float>
    }

    private struct GlyphVertex {
        var position: SIMD4<Float>
        var uv: SIMD2<Float>
        var color: SIMD4<Float>
    }

    /// Optical-infinity HUD quad extents `(left, right, bottom, top, z)`.
    private struct HudQuadBounds {
        var left: Float
        var right: Float
        var bottom: Float
        var top: Float
        var depth: Float
    }

    private static let forwardBounds = HudQuadBounds(left: -1.18, right: 1.18, bottom: -0.59, top: 0.59, depth: -2.0)
    // Full-screen canvas matching the original `indicate-instrument-hmd` compact HWD (with miniature
    // attitude indicator) so it renders crisp and legible instead of tiny in the upper-right corner.
    private static let compactBounds = XrHwdMetalRenderer.forwardBounds
    private static let maxFillVertices = 2_048 * 3
    private static let maxLineVertices = 8_192 * 6
    private static let maxGlyphVertices = 4_096 * 6
    private static let hudMinRefreshInterval: CFTimeInterval = 1.0 / 30.0

    private let device: MTLDevice
    private let glyphAtlas: InstrumentGlyphAtlas
    private let sceneRenderer: SceneRenderer
    private let atlasTexture: InstrumentGlyphTexture?
    private let hudPipeline: MTLRenderPipelineState
    private let fillPipeline: MTLRenderPipelineState
    private let linePipeline: MTLRenderPipelineState
    private let glyphPipeline: MTLRenderPipelineState
    private let depthWriteAlwaysState: MTLDepthStencilState
    private var hudSlots: [XrHudSurface]
    private var hudSlot = 0
    private var fillBuffers: [[MTLBuffer]] = []
    private var lineBuffers: [[MTLBuffer]] = []
    private var glyphBuffers: [[MTLBuffer]] = []
    private var frameSlot = 0
    private var fillVertices: [FillVertex] = []
    private var lineVertices: [LineVertex] = []
    private var glyphVertices: [GlyphVertex] = []

    private var lastSceneBytes: [UInt8] = []
    private var lastCaption: String = ""
    private var lastHudCompact: Bool = false
    private var lastHudRasterTime: CFTimeInterval = -100.0
    private var currentBounds: HudQuadBounds = XrHwdMetalRenderer.forwardBounds

    private static let shaderSource = """
    #include <metal_stdlib>
    using namespace metal;

    struct XrHudVertex {
        float4 position;
        float2 uv;
    };

    struct XrHudFragment {
        float4 position [[position]];
        float2 uv;
    };

    vertex XrHudFragment xrHudVertex(
        uint id [[vertex_id]],
        constant XrHudVertex *vertices [[buffer(0)]]
    ) {
        return { vertices[id].position, vertices[id].uv };
    }

    fragment float4 xrHudFragment(
        XrHudFragment in [[stage_in]],
        texture2d<float> hudTexture [[texture(0)]]
    ) {
        constexpr sampler linearSampler(filter::linear, address::clamp_to_edge);
        const float4 color = hudTexture.sample(linearSampler, in.uv);
        if (color.a < 0.002f) {
            discard_fragment();
        }
        return color;
    }

    struct XrLineVertex {
        float4 position;
        float4 color;
        float4 capsule;
    };

    struct XrLineFragment {
        float4 position [[position]];
        float4 color;
        float4 capsule [[center_no_perspective]];
    };

    vertex XrLineFragment xrLineVertex(
        uint id [[vertex_id]],
        constant XrLineVertex *vertices [[buffer(0)]]
    ) {
        return { vertices[id].position, vertices[id].color, vertices[id].capsule };
    }

    fragment float4 xrLineFragment(
        XrLineFragment in [[stage_in]],
        constant uint &pass [[buffer(0)]]
    ) {
        const float2 delta = float2(
            in.capsule.x - clamp(in.capsule.x, 0.0f, in.capsule.z),
            in.capsule.y
        );
        const float isHalo = (pass == 0u) ? 1.0f : 0.0f;
        const float radius = isHalo > 0.5f ? (in.capsule.w + 0.9f) : max(in.capsule.w * 0.55f, 0.85f);
        const float dist = length(delta) - radius;
        const float coverage = 1.0f - smoothstep(-0.75f, 0.75f, dist);
        const float alpha = coverage * (isHalo > 0.5f ? (in.color.a * 0.78f) : in.color.a);
        if (alpha < 0.002f) {
            discard_fragment();
        }
        const float3 rgb = isHalo > 0.5f ? float3(0.0f, 0.025f, 0.01f) : in.color.rgb;
        return float4(rgb * alpha, alpha);
    }

    struct XrGlyphVertex {
        float4 position;
        float2 uv;
        float4 color;
    };

    struct XrGlyphFragment {
        float4 position [[position]];
        float2 uv;
        float4 color;
    };

    vertex XrGlyphFragment xrGlyphVertex(
        uint id [[vertex_id]],
        constant XrGlyphVertex *vertices [[buffer(0)]]
    ) {
        return { vertices[id].position, vertices[id].uv, vertices[id].color };
    }

    fragment float4 xrGlyphFragment(
        XrGlyphFragment in [[stage_in]],
        texture2d<float> atlasTexture [[texture(0)]]
    ) {
        constexpr sampler nearestSampler(filter::nearest, address::clamp_to_edge);
        const float mask = atlasTexture.sample(nearestSampler, in.uv).r;
        if (mask < 0.01f) {
            discard_fragment();
        }
        const float alpha = mask * in.color.a;
        return float4(in.color.rgb * alpha, alpha);
    }

    struct XrFillVertex {
        float4 position;
        float4 color;
    };

    struct XrFillFragment {
        float4 position [[position]];
        float4 color;
    };

    vertex XrFillFragment xrFillVertex(
        uint id [[vertex_id]],
        constant XrFillVertex *vertices [[buffer(0)]]
    ) {
        return { vertices[id].position, vertices[id].color };
    }

    fragment float4 xrFillFragment(XrFillFragment in [[stage_in]]) {
        const float alpha = in.color.a;
        if (alpha < 0.002f) {
            discard_fragment();
        }
        return float4(in.color.rgb * alpha, alpha);
    }
    """

    init(
        device: MTLDevice,
        glyphAtlas: InstrumentGlyphAtlas,
        colorFormat: MTLPixelFormat = .bgra8Unorm_srgb,
        depthFormat: MTLPixelFormat = .depth32Float
    ) throws {
        enum SetupError: Error { case bufferAllocation, depthState }
        let library = try device.makeLibrary(source: Self.shaderSource, options: nil)
        self.device = device
        self.glyphAtlas = glyphAtlas
        self.sceneRenderer = SceneRenderer(atlas: glyphAtlas)
        self.atlasTexture = InstrumentGlyphTexture(device: device, atlas: glyphAtlas)

        func makePremultipliedPipeline(vertex: String, fragment: String) throws -> MTLRenderPipelineState {
            let desc = MTLRenderPipelineDescriptor()
            desc.vertexFunction = library.makeFunction(name: vertex)
            desc.fragmentFunction = library.makeFunction(name: fragment)
            desc.depthAttachmentPixelFormat = depthFormat
            let color = desc.colorAttachments[0]
            color?.pixelFormat = colorFormat
            color?.isBlendingEnabled = true
            color?.sourceRGBBlendFactor = .one
            color?.destinationRGBBlendFactor = .oneMinusSourceAlpha
            color?.sourceAlphaBlendFactor = .one
            color?.destinationAlphaBlendFactor = .oneMinusSourceAlpha
            return try device.makeRenderPipelineState(descriptor: desc)
        }

        let depthDesc = MTLDepthStencilDescriptor()
        depthDesc.depthCompareFunction = .always
        depthDesc.isDepthWriteEnabled = true
        guard let depthState = device.makeDepthStencilState(descriptor: depthDesc) else {
            throw SetupError.depthState
        }
        self.depthWriteAlwaysState = depthState

        self.hudPipeline = try makePremultipliedPipeline(vertex: "xrHudVertex", fragment: "xrHudFragment")
        self.fillPipeline = try makePremultipliedPipeline(vertex: "xrFillVertex", fragment: "xrFillFragment")
        self.linePipeline = try makePremultipliedPipeline(vertex: "xrLineVertex", fragment: "xrLineFragment")
        self.glyphPipeline = try makePremultipliedPipeline(vertex: "xrGlyphVertex", fragment: "xrGlyphFragment")
        self.hudSlots = try (0..<3).map { _ in try XrHudSurface(device: device) }

        self.fillBuffers = try (0..<3).map { _ in
            try (0..<2).map { _ in
                guard let b = device.makeBuffer(
                    length: Self.maxFillVertices * MemoryLayout<FillVertex>.stride,
                    options: .storageModeShared
                ) else { throw SetupError.bufferAllocation }
                return b
            }
        }
        self.lineBuffers = try (0..<3).map { _ in
            try (0..<2).map { _ in
                guard let b = device.makeBuffer(
                    length: Self.maxLineVertices * MemoryLayout<LineVertex>.stride,
                    options: .storageModeShared
                ) else { throw SetupError.bufferAllocation }
                return b
            }
        }
        self.glyphBuffers = try (0..<3).map { _ in
            try (0..<2).map { _ in
                guard let b = device.makeBuffer(
                    length: Self.maxGlyphVertices * MemoryLayout<GlyphVertex>.stride,
                    options: .storageModeShared
                ) else { throw SetupError.bufferAllocation }
                return b
            }
        }
        self.fillVertices.reserveCapacity(512 * 3)
        self.lineVertices.reserveCapacity(1_024 * 6)
        self.glyphVertices.reserveCapacity(512 * 6)
    }

    func advanceFrame(deltaTime: Float, compactMode: Bool) {
        frameSlot = (frameSlot + 1) % 3
        let target = compactMode ? Self.compactBounds : Self.forwardBounds
        let clampedDt = min(max(deltaTime, 0.0), 0.1)
        let alpha = 1.0 - exp(-10.0 * clampedDt)
        currentBounds.left += (target.left - currentBounds.left) * alpha
        currentBounds.right += (target.right - currentBounds.right) * alpha
        currentBounds.bottom += (target.bottom - currentBounds.bottom) * alpha
        currentBounds.top += (target.top - currentBounds.top) * alpha
        currentBounds.depth += (target.depth - currentBounds.depth) * alpha
    }

    func prepareHud(
        sceneBytes: [UInt8],
        compactMode: Bool,
        statusCaption: String?,
        showStatusAlertStyle: Bool,
        nowTime: CFTimeInterval
    ) {
        let urgent = (compactMode != lastHudCompact) || (statusCaption ?? "") != lastCaption
        guard urgent || (nowTime - lastHudRasterTime) >= Self.hudMinRefreshInterval else { return }
        let caption = statusCaption ?? ""
        guard urgent || sceneBytes != lastSceneBytes else { return }

        hudSlot = (hudSlot + 1) % hudSlots.count
        let surface = hudSlots[hudSlot]
        surface.begin()
        defer { surface.end() }

        var ctx = surface.context
        ctx.clear(CGRect(x: 0, y: 0, width: XrHudSurface.width, height: XrHudSurface.height))
        ctx.saveGState()
        ctx.translateBy(x: 0, y: CGFloat(XrHudSurface.height))
        ctx.scaleBy(x: 1, y: -1)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)
        ctx.setShadow(offset: .zero, blur: 2.5, color: CGColor(gray: 0, alpha: 0.95))

        if !sceneBytes.isEmpty && !showStatusAlertStyle {
            do {
                _ = try sceneRenderer.render(sceneBytes, into: ctx)
            } catch {
                if surface.resetContext() {
                    ctx = surface.context
                    ctx.saveGState()
                    ctx.translateBy(x: 0, y: CGFloat(XrHudSurface.height))
                    ctx.scaleBy(x: 1, y: -1)
                } else {
                    surface.clearPixels()
                    return
                }
            }
        }
        if !caption.isEmpty {
            drawStatusCaption(caption, isAlert: showStatusAlertStyle, context: ctx)
        }
        ctx.restoreGState()

        lastSceneBytes = sceneBytes
        lastCaption = caption
        lastHudCompact = compactMode
        lastHudRasterTime = nowTime
    }

    func encodeEye(
        index: Int,
        drawable: LayerRenderer.Drawable,
        headFromOriginMatrix head: simd_float4x4,
        headInv3x3: simd_float3x3,
        qArkitFromCabin: simd_quatf,
        qArkitFromScene: simd_quatf,
        frame: FlightDeckFrame?,
        trackingDegraded: Bool,
        designatedTrackId: UInt64?,
        showCoAltitudeStems: Bool,
        showOffAxisCues: Bool,
        declutterMode: TrafficXrDeclutterMode,
        pass1MapActive: Bool = false,
        limits: SymbologyLimits = SymbologyLimits(),
        encoder: MTLRenderCommandEncoder
    ) {
        guard index < 2 else { return }
        let view = drawable.views[index]
        let map = view.textureMap
        let tex = drawable.colorTextures[map.textureIndex]
        let vpW = map.viewport.width > 0 ? Float(map.viewport.width) : Float(tex.width)
        let vpH = map.viewport.height > 0 ? Float(map.viewport.height) : Float(tex.height)
        let viewport = SIMD2<Float>(vpW, vpH)
        if map.viewport.width > 0 && map.viewport.height > 0 {
            encoder.setViewport(map.viewport)
        }
        let projection = drawable.computeProjection(viewIndex: index)
        let viewFromWorld = simd_inverse(head * view.transform)
        let vpWorld = projection * viewFromWorld

        fillVertices.removeAll(keepingCapacity: true)
        lineVertices.removeAll(keepingCapacity: true)
        glyphVertices.removeAll(keepingCapacity: true)

        let opacity = frame?.blend.symbologyOpacity ?? 0.9
        let green = Self.rgb(AvionicsColorSystem.active, alpha: min(max(opacity * 0.92, 0.35), 0.98))

        // 1. Degraded-tracking / no-strokes fallback `-W-` nose waterline only.
        // Live flight frames already draw the single `-W-` inside `hwd3dStrokesEnu`, and compact
        // off-axis mode intentionally suppresses the forward waterline.
        let cabinOrigin = SIMD3<Float>(head.columns.3.x, head.columns.3.y, head.columns.3.z)
        let cabinMat = Self.translationMatrix(cabinOrigin) * simd_float4x4(qArkitFromCabin)
        let vpCabin = vpWorld * cabinMat
        let isCompact = frame?.instruments.hwdCompactMode ?? false
        if !isCompact && (trackingDegraded || (frame?.instruments.hwd3dStrokesEnu.isEmpty ?? true)) {
            appendCabinWaterline(vpCabin: vpCabin, viewport: viewport, color: green)
        }

        // 2. Outside conformal 3D elements (ONLY when tracking is healthy & live frame exists).
        if !trackingDegraded, let frame {
            let sceneMat = simd_float4x4(qArkitFromScene)
            let sceneFromEnu = Self.sceneFromEnuMatrix
            let vpEnuCollimated = vpWorld * sceneMat * sceneFromEnu
            let vpEnuAtEye = vpWorld * Self.translationMatrix(cabinOrigin) * sceneMat * sceneFromEnu

            // 2a. Collimated HWD 3D unit-sphere strokes (horizon line, pitch ladder, flight path cues)
            // Keep finite non-zero reversed-Z depth (`0.001 * w` ≈ 100 m) for hardware depth-tile retention.
            for (a, b) in frame.instruments.hwd3dStrokesEnu {
                var ca = vpEnuCollimated * SIMD4<Float>(a, 0.0)
                var cb = vpEnuCollimated * SIMD4<Float>(b, 0.0)
                ca.z = 0.001 * max(ca.w, 0.0)
                cb.z = 0.001 * max(cb.w, 0.0)
                appendSegment(ca, cb, width: 2.8, color: green, viewport: viewport)
            }

            // 2b. 3D runway outlines, flat extended centerlines, and active-approach-only 3° HITS gates
            appendRunways(frame.terrain.runways, vp: vpEnuAtEye, viewport: viewport, opacity: opacity, maxRunways: limits.runwayMaxCount)

            // 2b-2. Conformal 3D airspace rim fallback (only when Pass 1 MapLibre airspace is inactive).
            if !pass1MapActive {
                appendAirspaceVolumes(frame.airspaces, vp: vpEnuAtEye, viewport: viewport, opacity: opacity, limits: limits)
            }

            // 2c. Conformal 3D ADS-B traffic targets (RTCA DO-317B / AC 25-11B) + peripheral chevrons
            appendTraffic(
                frame.traffic,
                vpEnuAtEye: vpEnuAtEye,
                vpCabin: vpCabin,
                headForwardWorld: simd_normalize(SIMD3<Float>(-head.columns.2.x, -head.columns.2.y, -head.columns.2.z)),
                headInv3x3: headInv3x3,
                qArkitFromScene: qArkitFromScene,
                viewport: viewport,
                designatedTrackId: designatedTrackId,
                showCoAltitudeStems: showCoAltitudeStems,
                showOffAxisCues: showOffAxisCues,
                declutterMode: declutterMode,
                opacity: opacity,
                limits: limits
            )
        }

        // Encode solid filled symbols + capsule lines with finite non-zero reversed-Z depth write
        // so Vision Pro hardware depth-tile culling never drops above-horizon symbology.
        encoder.setDepthStencilState(depthWriteAlwaysState)
        if !fillVertices.isEmpty && fillVertices.count <= Self.maxFillVertices {
            let buf = fillBuffers[frameSlot][index]
            fillVertices.withUnsafeBytes { raw in
                if let base = raw.baseAddress {
                    buf.contents().copyMemory(from: base, byteCount: raw.count)
                }
            }
            encoder.setRenderPipelineState(fillPipeline)
            encoder.setVertexBuffer(buf, offset: 0, index: 0)
            encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: fillVertices.count)
        }
        if !lineVertices.isEmpty && lineVertices.count <= Self.maxLineVertices {
            let buf = lineBuffers[frameSlot][index]
            lineVertices.withUnsafeBytes { raw in
                if let base = raw.baseAddress {
                    buf.contents().copyMemory(from: base, byteCount: raw.count)
                }
            }
            encoder.setRenderPipelineState(linePipeline)
            encoder.setVertexBuffer(buf, offset: 0, index: 0)
            for passIdx: UInt32 in [0, 1] {
                var p = passIdx
                encoder.setFragmentBytes(&p, length: MemoryLayout<UInt32>.size, index: 0)
                encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: lineVertices.count)
            }
        }

        // Encode billboarded PANEL_GLYPHS text labels.
        if let atlasTexture, !glyphVertices.isEmpty && glyphVertices.count <= Self.maxGlyphVertices {
            let buf = glyphBuffers[frameSlot][index]
            glyphVertices.withUnsafeBytes { raw in
                if let base = raw.baseAddress {
                    buf.contents().copyMemory(from: base, byteCount: raw.count)
                }
            }
            encoder.setRenderPipelineState(glyphPipeline)
            encoder.setVertexBuffer(buf, offset: 0, index: 0)
            encoder.setFragmentTexture(atlasTexture.texture, index: 0)
            encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: glyphVertices.count)
        }

        // 3. Collimated optical-infinity Indicate 2D HUD quad (w = 0, locked to eye direction).
        let vpHud = vpWorld * head
        let b = currentBounds
        let corners: [(SIMD4<Float>, SIMD2<Float>)] = [
            (SIMD4<Float>(b.left, b.top, b.depth, 0), SIMD2<Float>(0, 0)),
            (SIMD4<Float>(b.left, b.bottom, b.depth, 0), SIMD2<Float>(0, 1)),
            (SIMD4<Float>(b.right, b.top, b.depth, 0), SIMD2<Float>(1, 0)),
            (SIMD4<Float>(b.right, b.top, b.depth, 0), SIMD2<Float>(1, 0)),
            (SIMD4<Float>(b.left, b.bottom, b.depth, 0), SIMD2<Float>(0, 1)),
            (SIMD4<Float>(b.right, b.bottom, b.depth, 0), SIMD2<Float>(1, 1)),
        ]
        let hudVerts = corners.map { corner -> HudVertex in
            var pos = vpHud * corner.0
            pos.z = 0.001 * max(pos.w, 0.0)
            return HudVertex(position: pos, uv: corner.1)
        }
        encoder.setRenderPipelineState(hudPipeline)
        hudVerts.withUnsafeBytes { raw in
            if let base = raw.baseAddress {
                encoder.setVertexBytes(base, length: raw.count, index: 0)
            }
        }
        encoder.setFragmentTexture(hudSlots[hudSlot].texture, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: hudVerts.count)
    }

    private func appendCabinWaterline(vpCabin: simd_float4x4, viewport: SIMD2<Float>, color: SIMD4<Float>) {
        let z: Float = -2.4
        let segs: [(SIMD3<Float>, SIMD3<Float>)] = [
            (SIMD3(-0.078, 0.0, z), SIMD3(-0.028, 0.0, z)),
            (SIMD3(-0.028, 0.0, z), SIMD3(-0.014, -0.015, z)),
            (SIMD3(-0.014, -0.015, z), SIMD3(0.0, -0.004, z)),
            (SIMD3(0.0, -0.004, z), SIMD3(0.014, -0.015, z)),
            (SIMD3(0.014, -0.015, z), SIMD3(0.028, 0.0, z)),
            (SIMD3(0.028, 0.0, z), SIMD3(0.078, 0.0, z)),
        ]
        for (a, b) in segs {
            var ca = vpCabin * SIMD4<Float>(a, 0.0)
            var cb = vpCabin * SIMD4<Float>(b, 0.0)
            ca.z = 0.001 * max(ca.w, 0.0)
            cb.z = 0.001 * max(cb.w, 0.0)
            appendSegment(ca, cb, width: 3.2, color: color, viewport: viewport)
        }
    }

    private func appendAirspaceVolumes(
        _ airspaces: [AirspaceVolumeMesh],
        vp: simd_float4x4,
        viewport: SIMD2<Float>,
        opacity: Float,
        limits: SymbologyLimits
    ) {
        guard !airspaces.isEmpty else { return }
        let maxDistM = limits.airspaceMainMaxRangeNm * 1_852.0
        let maxVertM = limits.airspaceMainMaxVerticalFt * 0.3048
        let filtered = airspaces.filter { vol in
            if vol.ownshipInside { return true }
            let hDist = hypotf(vol.labelAnchorEnuM.x, vol.labelAnchorEnuM.y)
            return hDist <= maxDistM && abs(vol.labelAnchorEnuM.z) <= maxVertM
        }
        let ordered = filtered.sorted { lhs, rhs in
            if lhs.ownshipInside != rhs.ownshipInside { return lhs.ownshipInside }
            if lhs.active != rhs.active { return lhs.active }
            return simd_length_squared(lhs.labelAnchorEnuM) < simd_length_squared(rhs.labelAnchorEnuM)
        }
        var emittedSegments = 0
        let maxSegments = 1_200
        var emittedLabels = 0
        let maxLabels = 8

        for vol in ordered {
            guard emittedSegments < maxSegments else { break }
            let prox: Float = min(max(vol.barrierProximity, 0.0), 1.0)
            let baseAlpha: Float = vol.ownshipInside ? 0.92 : (vol.active ? 0.56 : 0.30)
            let rawAlpha: Float = opacity * (baseAlpha + prox * 0.34)
            let alpha: Float = min(max(rawAlpha, 0.18), 0.96)
            let lineWidth: Float = vol.ownshipInside ? 2.8 : (1.8 + prox * 1.1)
            let warnRgb = SIMD3<Float>(1.0, 0.68, 0.16)
            let tinted = simd_mix(vol.rgb, warnRgb, SIMD3<Float>(repeating: prox * 0.65))
            let color = SIMD4<Float>(tinted.x, tinted.y, tinted.z, alpha)
            for (a, b) in vol.rimSegmentsEnuM {
                guard emittedSegments < maxSegments else { break }
                let ca = vp * SIMD4<Float>(a, 1.0)
                let cb = vp * SIMD4<Float>(b, 1.0)
                appendSegment(ca, cb, width: lineWidth, color: color, viewport: viewport)
                emittedSegments += 1
            }

            if emittedLabels < maxLabels && !vol.label.isEmpty {
                let clip = vp * SIMD4<Float>(vol.labelAnchorEnuM, 1.0)
                if clip.w > 1.0 {
                    let ndc = SIMD2<Float>(clip.x / clip.w, clip.y / clip.w)
                    if abs(ndc.x) <= 0.92 && abs(ndc.y) <= 0.92 {
                        let scale: Float = vol.ownshipInside ? 1.8 : 1.5
                        let labelColor = SIMD4<Float>(vol.rgb.x, vol.rgb.y, vol.rgb.z, min(alpha + 0.15, 0.98))
                        appendGlyphString(vol.label, startNdc: ndc, pixelScale: scale, color: labelColor, viewport: viewport)
                        emittedLabels += 1
                    }
                }
            }
        }
    }

    private func appendRunways(
        _ runways: [RunwayOverlay3D],
        vp: simd_float4x4,
        viewport: SIMD2<Float>,
        opacity: Float,
        maxRunways: Int
    ) {
        let edgeColor = Self.rgb(AvionicsColorSystem.commanded, alpha: min(max(opacity * 0.88, 0.28), 0.95))
        let centerColor = SIMD4<Float>(1.0, 1.0, 1.0, min(max(opacity * 0.66, 0.20), 0.78))
        let gateColor = Self.rgb(AvionicsColorSystem.plan, alpha: min(max(opacity * 0.78, 0.25), 0.90))

        for runway in runways.prefix(max(maxRunways, 0)) {
            let corners = runway.cornersEnuM
            if corners.count >= 4 {
                for i in 0..<corners.count {
                    let a = vp * SIMD4<Float>(corners[i], 1.0)
                    let b = vp * SIMD4<Float>(corners[(i + 1) % corners.count], 1.0)
                    appendSegment(a, b, width: runway.isActiveApproach ? 2.8 : 2.1, color: edgeColor, viewport: viewport)
                }
            }
            // AC 20-167B / DO-315 / Garmin SVT declutter: draw dashed extended centerline + 1 NM
            // cross-ticks strictly for the active approach / VTF runway end.
            let cl = runway.centerlineEnuM
            if runway.isActiveApproach, cl.count >= 2 {
                let pStart = cl[0]
                let pEnd = cl[cl.count - 1]
                let delta = pEnd - pStart
                let totalLen = simd_length(delta)
                if totalLen > 100.0 && totalLen.isFinite {
                    let dir = delta / totalLen
                    let dashM: Float = 260.0
                    let gapM: Float = 200.0
                    var dist: Float = 0.0
                    while dist < totalLen {
                        let segEnd = min(dist + dashM, totalLen)
                        let a = vp * SIMD4<Float>(pStart + dir * dist, 1.0)
                        let b = vp * SIMD4<Float>(pStart + dir * segEnd, 1.0)
                        appendSegment(a, b, width: 1.8, color: centerColor, viewport: viewport)
                        dist += dashM + gapM
                    }
                    // Subtle 1 NM cross-ticks along final approach course.
                    let right = simd_normalize(SIMD3<Float>(dir.y, -dir.x, 0.0))
                    for nm in 1...3 {
                        let backM = Float(nm) * 1_852.0
                        guard backM < totalLen else { break }
                        let tickPt = pEnd - dir * backM
                        let a = vp * SIMD4<Float>(tickPt - right * 140.0, 1.0)
                        let b = vp * SIMD4<Float>(tickPt + right * 140.0, 1.0)
                        appendSegment(a, b, width: 1.5, color: centerColor, viewport: viewport)
                    }
                }
            }
            if !runway.glideslopeGatesEnuM.isEmpty {
                for gate in runway.glideslopeGatesEnuM.prefix(10) where gate.count >= 4 {
                    for i in 0..<gate.count {
                        let a = vp * SIMD4<Float>(gate[i], 1.0)
                        let b = vp * SIMD4<Float>(gate[(i + 1) % gate.count], 1.0)
                        appendSegment(a, b, width: 2.2, color: gateColor, viewport: viewport)
                    }
                }
            }
        }
    }

    private func appendTraffic(
        _ targets: [TrafficTarget],
        vpEnuAtEye: simd_float4x4,
        vpCabin: simd_float4x4,
        headForwardWorld: SIMD3<Float>,
        headInv3x3: simd_float3x3,
        qArkitFromScene: simd_quatf,
        viewport: SIMD2<Float>,
        designatedTrackId: UInt64?,
        showCoAltitudeStems: Bool,
        showOffAxisCues: Bool,
        declutterMode: TrafficXrDeclutterMode,
        opacity: Float,
        limits: SymbologyLimits
    ) {
        let maxVertHundreds = Int((limits.trafficMainMaxVerticalFt / 100.0).rounded())
        let filtered = targets.filter { t in
            guard !t.ownshipShadow, t.active else { return false }
            let isAlertOrDesignated = (t.threat >= .proximate) || (designatedTrackId == t.trackId)
            switch declutterMode {
            case .all:
                return true
            case .relevant:
                return (!t.onGround && Float(t.slantRangeNm) <= limits.trafficMainMaxRangeNm && abs(t.relAltitudeHundredsFt) <= maxVertHundreds) || isAlertOrDesignated
            case .threatsOnly:
                return isAlertOrDesignated
            }
        }
        // Panel ADS-B & higher threat prioritized cleanly.
        let ordered = filtered.sorted { lhs, rhs in
            if lhs.threat != rhs.threat { return lhs.threat > rhs.threat }
            let lhsPanel = (lhs.sourceMask & TrafficTarget.sourceMaskPanel) != 0
            let rhsPanel = (rhs.sourceMask & TrafficTarget.sourceMaskPanel) != 0
            if lhsPanel != rhsPanel { return lhsPanel }
            return lhs.slantRangeNm < rhs.slantRangeNm
        }

        let enuToWorld = simd_float3x3(qArkitFromScene) * Self.sceneFromEnu3x3
        let horizonRollRad = XrProjectionMath.headHorizonRollRad(enuToWorld: enuToWorld, headInv3x3: headInv3x3)
        var offAxisCandidates: [(dot: Float, placement: XrTrafficLabelLayout.OffAxisCuePlacement, color: SIMD4<Float>, threat: TrafficThreatLevel, altTag: String?)] = []

        for target in ordered.prefix(max(limits.trafficMainMaxCount, 1)) {
            let posEnu = target.offsetEnuM
            let distM = simd_length(posEnu)
            guard distM.isFinite && distM > 15.0 else { continue }
            let dirEnu = posEnu / distM
            let clip = vpEnuAtEye * SIMD4<Float>(dirEnu, 0.0)
            let isDesignated = designatedTrackId == target.trackId
            let color = Self.trafficColor(threat: target.threat, isDesignated: isDesignated, opacity: opacity)

            let worldDir = simd_normalize(enuToWorld * dirEnu)
            let forwardDot = simd_dot(worldDir, headForwardWorld)
            let altTag = target.altitudeTag

            if clip.w > 0.001 {
                let ndc = SIMD2<Float>(clip.x / clip.w, clip.y / clip.w)
                if abs(ndc.x) <= 1.05 && abs(ndc.y) <= 1.05 {
                    let symbolHalfPx = Self.trafficSymbolRadiusPx(threat: target.threat)
                    let halfVp = viewport * 0.5
                    let centerPx = ndc * halfVp
                    var velDirScreen: SIMD2<Float>?

                    // Draw velocity vector (15s) and optional co-altitude stem BEHIND the reticle icon.
                    if simd_length_squared(target.velocityEnuMps) > 4.0 {
                        let tipEnu = posEnu + target.velocityEnuMps * 15.0
                        let tipClip = vpEnuAtEye * SIMD4<Float>(tipEnu, 1.0)
                        if tipClip.w > 0.001 {
                            let tipPx = SIMD2<Float>(tipClip.x / tipClip.w, tipClip.y / tipClip.w) * halfVp
                            let deltaPx = tipPx - centerPx
                            let vecLenPx = simd_length(deltaPx)
                            if vecLenPx.isFinite && vecLenPx > symbolHalfPx + 5.0 {
                                let vDir = deltaPx / vecLenPx
                                velDirScreen = vDir
                                let startPx = centerPx + vDir * (symbolHalfPx + 3.0)
                                let startClip = SIMD4<Float>(startPx.x / halfVp.x, startPx.y / halfVp.y, 0.001, 1.0)
                                let endClip = SIMD4<Float>(tipPx.x / halfVp.x, tipPx.y / halfVp.y, 0.001, 1.0)
                                appendSegment(startClip, endClip, width: 2.2, color: color, viewport: viewport)
                            }
                        }
                    }

                    if showCoAltitudeStems && abs(posEnu.z) > 25.0 {
                        let groundEnu = SIMD3<Float>(posEnu.x, posEnu.y, 0.0)
                        let groundClip = vpEnuAtEye * SIMD4<Float>(groundEnu, 1.0)
                        if groundClip.w > 0.001 {
                            let groundPx = SIMD2<Float>(groundClip.x / groundClip.w, groundClip.y / groundClip.w) * halfVp
                            let stemDelta = groundPx - centerPx
                            let stemLen = simd_length(stemDelta)
                            if stemLen.isFinite && stemLen > symbolHalfPx + 4.0 {
                                let stemStartPx = centerPx + (stemDelta / stemLen) * (symbolHalfPx + 3.0)
                                appendSegment(
                                    SIMD4<Float>(stemStartPx.x / halfVp.x, stemStartPx.y / halfVp.y, 0.001, 1.0),
                                    SIMD4<Float>(groundPx.x / halfVp.x, groundPx.y / halfVp.y, 0.001, 1.0),
                                    width: 1.5,
                                    color: SIMD4<Float>(color.x, color.y, color.z, color.w * 0.55),
                                    viewport: viewport
                                )
                            }
                        }
                    }

                    // Hollow optical-acquisition reticle draws ON TOP of velocity bar & stem.
                    _ = appendDo317bTrafficSymbol(
                        centerNdc: ndc,
                        threat: target.threat,
                        color: color,
                        viewport: viewport
                    )
                    if isDesignated {
                        appendNdcDiamond(centerNdc: ndc, halfSizePx: symbolHalfPx + 5.0, width: 2.2, color: color, viewport: viewport)
                    }

                    // Crisp two-line PANEL_GLYPHS label kept horizon-level under head roll.
                    let line1 = target.callsign.isEmpty ? target.addressHex : target.callsign
                    let line2 = altTag
                    let scale1: Float = 2.2
                    let scale2: Float = 2.0
                    let lineH = Float(glyphAtlas.cellHeight) * scale1
                    let lineGap = Float(3) * scale1
                    let w1 = glyphStringWidthPx(line1, pixelScale: scale1)
                    let w2 = glyphStringWidthPx(line2, pixelScale: scale2)
                    let placement = XrTrafficLabelLayout.inFovTagPlacement(
                        centerPx: centerPx,
                        clearRadiusPx: symbolHalfPx,
                        velDirScreen: velDirScreen,
                        line1WidthPx: w1,
                        line2WidthPx: w2,
                        lineHeightPx: lineH,
                        lineSpacingPx: lineGap
                    )
                    appendSegment(
                        SIMD4<Float>(placement.leaderStartPx.x / halfVp.x, placement.leaderStartPx.y / halfVp.y, 0.001, 1.0),
                        SIMD4<Float>(placement.leaderEndPx.x / halfVp.x, placement.leaderEndPx.y / halfVp.y, 0.001, 1.0),
                        width: 1.3,
                        color: SIMD4<Float>(color.x, color.y, color.z, color.w * 0.65),
                        viewport: viewport
                    )
                    let line1Ndc = SIMD2<Float>(placement.line1OriginPx.x / halfVp.x, placement.line1OriginPx.y / halfVp.y)
                    let line2Offset = SIMD2<Float>(sinf(horizonRollRad), -cosf(horizonRollRad)) * (lineH + lineGap)
                    let line2OriginPx = placement.line1OriginPx + line2Offset
                    let line2Ndc = SIMD2<Float>(line2OriginPx.x / halfVp.x, line2OriginPx.y / halfVp.y)
                    appendGlyphString(line1, startNdc: line1Ndc, pixelScale: scale1, color: color, viewport: viewport, rollRad: horizonRollRad)
                    appendGlyphString(line2, startNdc: line2Ndc, pixelScale: scale2, color: color, viewport: viewport, rollRad: horizonRollRad)
                }
            }

            // AC 25-11B / DO-317B / DOT/FAA/AM-25/07: strictly gate off-FOV cues to TA/RA/designated
            // or close Proximate (< 2.0 NM & ±500 ft). Never emit peripheral cues for routine Other traffic.
            let threatInt: Int = {
                switch target.threat {
                case .other: return 0
                case .proximate: return 1
                case .trafficAdvisory: return 2
                case .resolutionAdvisory: return 3
                }
            }()
            let closeProximate = target.threat == .proximate
                && target.slantRangeNm <= 2.0
                && abs(target.relAltitudeHundredsFt) <= 5
            if showOffAxisCues && (threatInt >= limits.offAxisCueMinThreat || closeProximate || isDesignated) && forwardDot < cosf(28.0 * .pi / 180.0) {
                let cuePlacement = XrTrafficLabelLayout.offAxisHorizonCaretPlacement(
                    worldDir: worldDir,
                    headInv3x3: headInv3x3,
                    ringNdcRadius: limits.offAxisCueRingNdcRadius
                )
                let showTag = (target.threat >= .trafficAdvisory || isDesignated)
                    ? "\(altTag) \(cuePlacement.offBoresightDeg)°"
                    : nil
                offAxisCandidates.append((forwardDot, cuePlacement, color, target.threat, showTag))
            }
        }

        // Compact horizon-anchored peripheral chevrons (11 px default) with inward non-overlapping tags.
        if showOffAxisCues && !offAxisCandidates.isEmpty {
            let topCues = offAxisCandidates.sorted {
                if $0.threat != $1.threat { return $0.threat > $1.threat }
                return $0.dot > $1.dot
            }.prefix(max(limits.offAxisCueMaxCount, 0))
            let lenPx = max(limits.offAxisCueSizePx, 8.0)
            let halfWingPx = lenPx * 0.64
            let halfVp = viewport * 0.5
            for cue in topCues {
                let dir = cue.placement.dir
                let perp = SIMD2<Float>(-dir.y, dir.x)
                let tipNdc = cue.placement.tipNdc
                let tipPx = SIMD2<Float>(tipNdc.x * halfVp.x, tipNdc.y * halfVp.y)
                let wingLPx = tipPx - dir * lenPx + perp * halfWingPx
                let wingRPx = tipPx - dir * lenPx - perp * halfWingPx
                let tipClip = SIMD4<Float>(tipNdc.x, tipNdc.y, 0.001, 1.0)
                let wingLClip = SIMD4<Float>(wingLPx.x / halfVp.x, wingLPx.y / halfVp.y, 0.001, 1.0)
                let wingRClip = SIMD4<Float>(wingRPx.x / halfVp.x, wingRPx.y / halfVp.y, 0.001, 1.0)
                appendSegment(wingLClip, tipClip, width: 2.0, color: cue.color, viewport: viewport)
                appendSegment(wingRClip, tipClip, width: 2.0, color: cue.color, viewport: viewport)
                if let tag = cue.altTag {
                    let cueScale: Float = 1.7
                    let tagW = glyphStringWidthPx(tag, pixelScale: cueScale)
                    let tagH = Float(glyphAtlas.cellHeight) * cueScale
                    let originPx = XrTrafficLabelLayout.offAxisChevronTagOriginPx(
                        tipPx: tipPx,
                        dir: dir,
                        chevronLenPx: lenPx,
                        tagWidthPx: tagW,
                        tagHeightPx: tagH
                    )
                    let tagNdc = SIMD2<Float>(originPx.x / halfVp.x, originPx.y / halfVp.y)
                    appendGlyphString(tag, startNdc: tagNdc, pixelScale: cueScale, color: cue.color, viewport: viewport)
                }
            }
        }
        _ = vpCabin
    }

    private static func trafficSymbolRadiusPx(threat: TrafficThreatLevel) -> Float {
        switch threat {
        case .other: return 12.0
        case .proximate: return 13.0
        case .trafficAdvisory: return 14.0
        case .resolutionAdvisory: return 15.0
        }
    }

    /// Open/hollow optical-acquisition RTCA DO-317B / AC 25-11B reticles keeping an unobstructed
    /// inner clear aperture (`>= 12 px`) for real-world sight, 3D aircraft models, and CV dual ID.
    private func appendDo317bTrafficSymbol(
        centerNdc c: SIMD2<Float>,
        threat: TrafficThreatLevel,
        color: SIMD4<Float>,
        viewport: SIMD2<Float>
    ) -> Float {
        let halo = SIMD4<Float>(0.02, 0.04, 0.06, 0.72 * color.w)
        switch threat {
        case .other:
            let r: Float = 12.0
            appendNdcDiamond(centerNdc: c, halfSizePx: r, width: 2.0, color: color, viewport: viewport)
            return r
        case .proximate:
            let r: Float = 13.0
            appendNdcDiamond(centerNdc: c, halfSizePx: r, width: 4.8, color: halo, viewport: viewport)
            appendNdcDiamond(centerNdc: c, halfSizePx: r, width: 2.6, color: color, viewport: viewport)
            return r
        case .trafficAdvisory:
            let r: Float = 14.0
            appendNdcHollowCircle(centerNdc: c, radiusPx: r, segs: 20, width: 5.2, color: halo, viewport: viewport)
            appendNdcHollowCircle(centerNdc: c, radiusPx: r, segs: 20, width: 3.0, color: color, viewport: viewport)
            return r
        case .resolutionAdvisory:
            let r: Float = 15.0
            appendNdcHollowSquare(centerNdc: c, halfSizePx: r, width: 5.4, color: halo, viewport: viewport)
            appendNdcHollowSquare(centerNdc: c, halfSizePx: r, width: 3.2, color: color, viewport: viewport)
            return r
        }
    }

    private func glyphStringWidthPx(_ text: String, pixelScale: Float) -> Float {
        let count = text.unicodeScalars.count
        guard count > 0 else { return 0 }
        let adv = Float(atlasTexture?.advance ?? glyphAtlas.advance) * pixelScale
        let cellW = Float(atlasTexture?.cellWidth ?? glyphAtlas.cellWidth) * pixelScale
        return Float(count - 1) * adv + cellW
    }

    private func appendNdcHollowSquare(centerNdc c: SIMD2<Float>, halfSizePx r: Float, width: Float, color: SIMD4<Float>, viewport: SIMD2<Float>) {
        let dx = r * 2.0 / viewport.x
        let dy = r * 2.0 / viewport.y
        let tl = SIMD4<Float>(c.x - dx, c.y + dy, 0.001, 1.0)
        let tr = SIMD4<Float>(c.x + dx, c.y + dy, 0.001, 1.0)
        let br = SIMD4<Float>(c.x + dx, c.y - dy, 0.001, 1.0)
        let bl = SIMD4<Float>(c.x - dx, c.y - dy, 0.001, 1.0)
        appendSegment(tl, tr, width: width, color: color, viewport: viewport)
        appendSegment(tr, br, width: width, color: color, viewport: viewport)
        appendSegment(br, bl, width: width, color: color, viewport: viewport)
        appendSegment(bl, tl, width: width, color: color, viewport: viewport)
    }

    private func appendNdcHollowCircle(centerNdc c: SIMD2<Float>, radiusPx r: Float, segs: Int, width: Float, color: SIMD4<Float>, viewport: SIMD2<Float>) {
        let dx = r * 2.0 / viewport.x
        let dy = r * 2.0 / viewport.y
        for i in 0..<segs {
            let a0 = Float(i) / Float(segs) * 2.0 * .pi
            let a1 = Float(i + 1) / Float(segs) * 2.0 * .pi
            let p0 = SIMD4<Float>(c.x + cosf(a0) * dx, c.y + sinf(a0) * dy, 0.001, 1.0)
            let p1 = SIMD4<Float>(c.x + cosf(a1) * dx, c.y + sinf(a1) * dy, 0.001, 1.0)
            appendSegment(p0, p1, width: width, color: color, viewport: viewport)
        }
    }

    private func appendNdcDiamond(centerNdc c: SIMD2<Float>, halfSizePx r: Float, width: Float = 2.8, color: SIMD4<Float>, viewport: SIMD2<Float>) {
        let dx = r * 2.0 / viewport.x
        let dy = r * 2.0 / viewport.y
        let n = SIMD4<Float>(c.x, c.y + dy, 0.001, 1.0)
        let e = SIMD4<Float>(c.x + dx, c.y, 0.001, 1.0)
        let s = SIMD4<Float>(c.x, c.y - dy, 0.001, 1.0)
        let w = SIMD4<Float>(c.x - dx, c.y, 0.001, 1.0)
        appendSegment(n, e, width: width, color: color, viewport: viewport)
        appendSegment(e, s, width: width, color: color, viewport: viewport)
        appendSegment(s, w, width: width, color: color, viewport: viewport)
        appendSegment(w, n, width: width, color: color, viewport: viewport)
    }

    private func appendGlyphString(
        _ text: String,
        startNdc: SIMD2<Float>,
        pixelScale: Float,
        color: SIMD4<Float>,
        viewport: SIMD2<Float>,
        rollRad: Float = 0.0
    ) {
        guard let atlasTexture else { return }
        let halfVp = viewport * 0.5
        let gwPx = Float(atlasTexture.cellWidth) * pixelScale
        let ghPx = Float(atlasTexture.cellHeight) * pixelScale
        let advPx = Float(atlasTexture.advance) * pixelScale
        let c = cosf(rollRad)
        let s = sinf(rollRad)
        let xAxis = SIMD2<Float>(c, s)
        let yAxis = SIMD2<Float>(-s, c)
        let anchorPx = startNdc * halfVp
        var cursorX: Float = 0.0
        for scalar in text.unicodeScalars {
            guard glyphVertices.count + 6 <= Self.maxGlyphVertices else { return }
            guard let entry = atlasTexture.entry(for: scalar.value) else {
                cursorX += advPx
                continue
            }
            let x0 = cursorX
            let x1 = cursorX + gwPx
            let y1 = ghPx * 0.5
            let y0 = -ghPx * 0.5
            let tl = (anchorPx + xAxis * x0 + yAxis * y1) / halfVp
            let bl = (anchorPx + xAxis * x0 + yAxis * y0) / halfVp
            let tr = (anchorPx + xAxis * x1 + yAxis * y1) / halfVp
            let br = (anchorPx + xAxis * x1 + yAxis * y0) / halfVp
            glyphVertices.append(GlyphVertex(position: SIMD4(tl.x, tl.y, 0.001, 1), uv: SIMD2(entry.u0, entry.v0), color: color))
            glyphVertices.append(GlyphVertex(position: SIMD4(bl.x, bl.y, 0.001, 1), uv: SIMD2(entry.u0, entry.v1), color: color))
            glyphVertices.append(GlyphVertex(position: SIMD4(tr.x, tr.y, 0.001, 1), uv: SIMD2(entry.u1, entry.v0), color: color))
            glyphVertices.append(GlyphVertex(position: SIMD4(tr.x, tr.y, 0.001, 1), uv: SIMD2(entry.u1, entry.v0), color: color))
            glyphVertices.append(GlyphVertex(position: SIMD4(bl.x, bl.y, 0.001, 1), uv: SIMD2(entry.u0, entry.v1), color: color))
            glyphVertices.append(GlyphVertex(position: SIMD4(br.x, br.y, 0.001, 1), uv: SIMD2(entry.u1, entry.v1), color: color))
            cursorX += advPx
        }
    }

    private func appendSegment(
        _ start: SIMD4<Float>,
        _ end: SIMD4<Float>,
        width: Float,
        color: SIMD4<Float>,
        viewport: SIMD2<Float>
    ) {
        guard lineVertices.count + 6 <= Self.maxLineVertices else { return }
        guard width > 0, width.isFinite, viewport.x > 0, viewport.y > 0,
              (0..<4).allSatisfy({ start[$0].isFinite && end[$0].isFinite })
        else { return }
        var a = start
        var b = end
        // Reversed-Z Metal depth clipping (0 <= z <= w).
        let planes = [SIMD4<Float>(0, 0, 1, 0), SIMD4<Float>(0, 0, -1, 1), SIMD4<Float>(0, 0, 0, 1)]
        for plane in planes {
            let epsilon: Float = (plane.w == 1 && plane.z == 0) ? 0.001 : 0
            let da = simd_dot(a, plane) - epsilon
            let db = simd_dot(b, plane) - epsilon
            if da < 0 && db < 0 { return }
            if da < 0 { a = simd_mix(a, b, SIMD4(repeating: da / (da - db))) }
            else if db < 0 { b = simd_mix(a, b, SIMD4(repeating: da / (da - db))) }
        }
        let delta = (SIMD2(b.x, b.y) / b.w - SIMD2(a.x, a.y) / a.w) * viewport * 0.5
        guard let segment = InstrumentSegment(delta: delta, width: width) else { return }
        let length = segment.length
        let radius = segment.radius
        let extent = radius + 1.0
        for index in 0..<6 {
            let isEnd = index == 1 || index == 4 || index == 5
            let isAbove = index == 2 || index == 3 || index == 5
            let p = SIMD2(isEnd ? length + extent : -extent, isAbove ? extent : -extent)
            var base = p.x < 0 ? a : b
            // Enforce finite non-zero reversed-Z depth (`>= 0.001 * w`) so distant segments keep
            // Vision Pro hardware depth-tiles alive.
            base.z = max(base.z, 0.001 * base.w)
            let offset = segment.offset(along: p.x < 0 ? p.x : p.x - length, across: p.y) * 2.0 / viewport
            lineVertices.append(
                LineVertex(
                    position: base + SIMD4(offset.x * base.w, offset.y * base.w, 0, 0),
                    color: color,
                    capsule: SIMD4(p.x, p.y, length, radius)
                )
            )
        }
    }

    private func drawStatusCaption(_ text: String, isAlert: Bool, context: CGContext) {
        let font = CTFontCreateWithName("Menlo-Bold" as CFString, isAlert ? 22 : 16, nil)
        let color = isAlert
            ? CGColor(red: 1.0, green: 0.72, blue: 0.14, alpha: 1.0)
            : CGColor(red: 0.35, green: 0.95, blue: 0.55, alpha: 0.95)
        let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attrs))
        let width = CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil))
        let x = max((CGFloat(XrHudSurface.width) - width) * 0.5, 24.0)
        let y: CGFloat = isAlert ? 290.0 : 576.0

        let padX: CGFloat = isAlert ? 18 : 14
        let padY: CGFloat = isAlert ? 10 : 6
        let boxH: CGFloat = isAlert ? 34 : 22
        let boxY: CGFloat = isAlert ? (y - 26 - padY) : (y - 17 - padY)
        let box = CGRect(x: x - padX, y: boxY, width: width + padX * 2, height: boxH + padY * 2)
        context.saveGState()
        context.setShadow(offset: .zero, blur: 0, color: nil)
        context.setFillColor(
            isAlert
                ? CGColor(red: 0.08, green: 0.05, blue: 0.0, alpha: 0.78)
                : CGColor(red: 0.02, green: 0.06, blue: 0.04, alpha: 0.72)
        )
        context.setStrokeColor(color)
        context.setLineWidth(isAlert ? 2.0 : 1.0)
        let path = CGPath(roundedRect: box, cornerWidth: isAlert ? 10 : 8, cornerHeight: isAlert ? 10 : 8, transform: nil)
        context.addPath(path)
        context.drawPath(using: .fillStroke)
        context.restoreGState()

        context.saveGState()
        context.translateBy(x: x, y: y)
        context.scaleBy(x: 1, y: -1)
        context.textPosition = .zero
        CTLineDraw(line, context)
        context.restoreGState()
    }

    private static let sceneFromEnuMatrix = simd_float4x4(columns: (
        SIMD4<Float>(1, 0, 0, 0),
        SIMD4<Float>(0, 0, -1, 0),
        SIMD4<Float>(0, 1, 0, 0),
        SIMD4<Float>(0, 0, 0, 1)
    ))

    private static let sceneFromEnu3x3 = simd_float3x3(columns: (
        SIMD3<Float>(1, 0, 0),
        SIMD3<Float>(0, 0, -1),
        SIMD3<Float>(0, 1, 0)
    ))

    private static func translationMatrix(_ t: SIMD3<Float>) -> simd_float4x4 {
        var m = matrix_identity_float4x4
        m.columns.3 = SIMD4<Float>(t.x, t.y, t.z, 1.0)
        return m
    }

    private static func rgb(_ token: AvionicsRgb, alpha: Float) -> SIMD4<Float> {
        SIMD4<Float>(Float(token.redUnit), Float(token.greenUnit), Float(token.blueUnit), alpha)
    }

    private static func trafficColor(threat: TrafficThreatLevel, isDesignated: Bool, opacity: Float) -> SIMD4<Float> {
        let alpha = min(max(opacity * 0.96, 0.45), 1.0)
        if isDesignated { return rgb(AvionicsColorSystem.active, alpha: alpha) }
        switch threat {
        case .other: return rgb(AvionicsColorSystem.value, alpha: alpha)
        case .proximate: return rgb(AvionicsColorSystem.commanded, alpha: alpha)
        case .trafficAdvisory: return rgb(AvionicsColorSystem.caution, alpha: alpha)
        case .resolutionAdvisory: return rgb(AvionicsColorSystem.warning, alpha: alpha)
        }
    }
}
