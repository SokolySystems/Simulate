import Foundation
import IndicateAppleDisplay
import simd

private typealias Point = SIMD2<Float>
private typealias Quad = SIMD4<Float>

private extension Rgba8 {
    var paint: Quad { Quad(Float(red), Float(green), Float(blue), Float(alpha)) / 255 }
}

/// Quads in local, y-down pixel coordinates. A clip retains the transform at its
/// creation, so a subsequent pitch-ladder rotation cannot turn the aperture.
struct HudGeometry {
    private struct State {
        var origin = Point.zero
        var axis = Point(1, 0)
        var fill = Quad(repeating: 1)
        var stroke = Quad(repeating: 1)
        var width: Float = 1
        var clip: UInt32 = 0
        var depth = 0

        func rotate(_ p: Point) -> Point { axis * p.x + Point(-axis.y, axis.x) * p.y }
    }

    private let slot: HudSlot
    private let atlas: InstrumentGlyphTexture
    private let scale: Float
    private let center: Point
    private let halfRoom: Point
    private var state = State()
    private var stack = [State]()

    init(slot: HudSlot, atlas: InstrumentGlyphTexture, canvas: CGSize, room: CGSize) {
        self.slot = slot
        self.atlas = atlas
        let frame = HudRegistration.designFrame
        scale = Float(min(room.width / frame.width, room.height / frame.height))
        center = Point(Float(canvas.width), Float(canvas.height)) / 2
        halfRoom = Point(Float(room.width), Float(room.height)) / 2
        state.origin = center - Point(Float(frame.width), Float(frame.height)) * (scale / 2)
        state.width = scale
        stack.reserveCapacity(SceneBudget.maxStackDepth + 1)
    }

    mutating func build(_ bytes: [UInt8]) throws {
        guard scale.isFinite, scale > 0 else { throw SceneRenderError.nonFiniteValue }
        try quad(0, -halfRoom, halfRoom, .zero, origin: center)
        state.clip = UInt32(slot.used)
        var decoder = try SceneDecoder(bytes)
        while let command = try decoder.next() {
            try emit(command)
        }
    }

    private mutating func emit(_ command: SceneCommand) throws {
        switch command {
        case .beginLayer, .save:
            stack.append(state)
        case .endLayer, .restore:
            guard let saved = stack.popLast() else { throw SceneRenderError.contextUnavailable }
            state = saved
        case let .translate(x, y):
            state.origin += state.rotate(Point(x, y) * scale)
        case let .rotate(radians):
            state.axis = state.rotate(Point(cos(radians), sin(radians)))
        case let .fillColor(color):
            state.fill = color.paint
        case let .stroke(color, width):
            guard width.isFinite, width > 0 else { throw SceneRenderError.nonFiniteValue }
            state.stroke = color.paint
            state.width = width * scale
        case let .clipRect(x, y, width, height):
            guard state.depth < SceneBudget.maxStackDepth else { throw SceneRenderError.contextUnavailable }
            state.depth += 1
            try quad(0, Point(x, y) * scale, Point(x + width, y + height) * scale, .zero)
            state.clip = UInt32(slot.used)
        case let .line(x, y, u, v):
            try segment(Point(x, y) * scale, Point(u, v) * scale)
        case let .rect(mode, x, y, width, height):
            let a = Point(x, y) * scale, b = Point(x + width, y + height) * scale
            if mode != .stroke { try quad(1, a, b, state.fill) }
            if mode != .fill {
                try path(4, mode: .stroke, closed: true) { i in
                    Point(i == 1 || i == 2 ? b.x : a.x, i < 2 ? a.y : b.y)
                }
            }
        case let .polygon(mode, points):
            try list(points, mode: mode, closed: true)
        case let .polyline(points):
            try list(points, mode: .stroke, closed: false)
        case let .circle(mode, x, y, radius):
            try circle(mode, Point(x, y) * scale, radius * scale, 0, .pi * 2)
        case let .arc(x, y, radius, start, sweep):
            try circle(.stroke, Point(x, y) * scale, radius * scale, start, sweep)
        case let .text(x, y, size, anchor, bytes):
            try text(Point(x, y) * scale, size * scale, anchor, bytes)
        case .attribute: break
        case .unknown: throw SceneRenderError.contextUnavailable
        }
        guard state.origin.x.isFinite, state.origin.y.isFinite, state.axis.x.isFinite, state.axis.y.isFinite else {
            throw SceneRenderError.nonFiniteValue
        }
    }

    private func quad(
        _ kind: UInt32, _ a: Point, _ b: Point, _ paint: Quad,
        origin: Point? = nil, axis: Point? = nil, parameters: Quad = .zero, first: Int = 0, count: Int = 0
    ) throws {
        let position = origin ?? state.origin
        let unit = axis ?? state.axis
        let transform = Quad(position.x, position.y, unit.x, unit.y)
        let bounds = Quad(a.x, a.y, b.x, b.y)
        guard (0..<4).allSatisfy({ bounds[$0].isFinite && transform[$0].isFinite && parameters[$0].isFinite }) else {
            throw SceneRenderError.nonFiniteValue
        }
        try slot.append(HudItem(
            transform: transform, bounds: bounds, color: paint, parameters: parameters,
            kind: kind, clip: state.clip, first: UInt32(first), count: UInt32(count)
        ))
    }

    private func segment(_ a: Point, _ b: Point) throws {
        guard let line = InstrumentSegment(delta: b - a, width: state.width) else {
            if simd_length(b - a) <= 0.001 { return }
            throw SceneRenderError.nonFiniteValue
        }
        // SceneRenderer uses the CoreGraphics default butt cap. Each dash is its own stroke.
        try quad(1, Point(0, -line.radius), Point(line.length, line.radius), state.stroke,
                 origin: state.origin + state.rotate(a), axis: state.rotate(line.tangent))
    }

    private func list(_ points: PointsRef, mode: PaintMode, closed: Bool) throws {
        try path(points.count, mode: mode, closed: closed) { index in
            let p = points[index]
            return Point(p.x, p.y) * scale
        }
    }

    private func path(_ count: Int, mode: PaintMode, closed: Bool, at: (Int) -> Point) throws {
        guard count > 1 else { return }
        if mode != .stroke { try polygon(count, state.fill, at: at) }
        guard mode != .fill else { return }
        for i in 0..<(closed ? count : count - 1) {
            let a = at(i), b = at((i + 1) % count)
            try segment(a, b)
            if closed || i + 2 < count {
                try join(a, b, at((i + 2) % count))
            }
        }
    }

    private func join(_ a: Point, _ b: Point, _ c: Point) throws {
        guard let left = InstrumentSegment(delta: b - a, width: state.width),
              let right = InstrumentSegment(delta: c - b, width: state.width) else { return }
        let turn = simd_dot(left.normal, right.tangent)
        guard abs(turn) > 0.0001 else { return }
        let radius = turn > 0 ? -left.radius : left.radius
        let p = left.normal * radius, q = right.normal * radius
        let divisor = 1 + simd_dot(left.tangent, right.tangent)
        // Miter limit 10, then bevel.
        let miter = divisor >= 0.02 ? (p + q) / divisor : (p + q) / 2
        try polygon(4, state.stroke) { i in
            switch i {
            case 0: b
            case 1: b + p
            case 2: b + miter
            default: b + q
            }
        }
    }

    private func polygon(_ count: Int, _ paint: Quad, at: (Int) -> Point) throws {
        guard count >= 3 else { return }
        let first = slot.vertices
        var lo = at(0), hi = lo
        for i in 0..<count {
            let p = at(i)
            guard p.x.isFinite, p.y.isFinite else { throw SceneRenderError.nonFiniteValue }
            lo = simd_min(lo, p)
            hi = simd_max(hi, p)
            try slot.point(p)
        }
        try quad(4, lo, hi, paint, first: first, count: count)
    }

    private func circle(_ mode: PaintMode, _ p: Point, _ radius: Float, _ start: Float, _ sweep: Float) throws {
        guard radius.isFinite, radius >= 0, sweep.isFinite else { throw SceneRenderError.nonFiniteValue }
        let origin = state.origin + state.rotate(p)
        let angle = sweep < 0 ? sweep.truncatingRemainder(dividingBy: 2 * .pi) + 2 * .pi : sweep
        if mode != .stroke {
            let extent = Point(repeating: radius)
            try quad(2, -extent, extent, state.fill, origin: origin, parameters: Quad(0, radius, start, angle))
        }
        if mode != .fill {
            let outer = radius + state.width / 2
            let extent = Point(repeating: outer)
            try quad(2, -extent, extent, state.stroke, origin: origin,
                     parameters: Quad(max(0, radius - state.width / 2), outer, start, angle))
        }
    }

    private func text(_ p: Point, _ size: Float, _ anchor: Anchor, _ bytes: [UInt8]) throws {
        guard size.isFinite, p.x.isFinite, p.y.isFinite else { throw SceneRenderError.nonFiniteValue }
        guard size > 0 else { return }
        let scalars = String(decoding: bytes, as: UTF8.self).unicodeScalars
        let step = size * Float(atlas.advance) / Float(atlas.cellHeight)
        let width = step * Float(scalars.count)
        let cell = Point(size * Float(atlas.cellWidth) / Float(atlas.cellHeight), size)
        var pen = p
        switch anchor.horizontal {
        case .left: break
        case .center: pen.x -= width / 2
        case .right: pen.x -= width
        }
        switch anchor.vertical {
        case .top: break
        case .middle: pen.y -= size / 2
        case .baseline, .bottom: pen.y -= size
        }
        for scalar in scalars {
            guard let uv = atlas.exact(scalar.value) else { throw SceneRenderError.missingGlyph(scalar) }
            try quad(3, pen, pen + cell, state.fill, parameters: Quad(uv.u0, uv.v0, uv.u1, uv.v1))
            pen.x += step
        }
    }
}
