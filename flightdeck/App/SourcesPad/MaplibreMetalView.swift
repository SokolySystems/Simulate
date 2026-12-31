import Foundation
import Metal
import MetalKit
import QuartzCore
import SwiftUI
import UIKit
import os
import FlightDeckKit
import simd

extension Notification.Name {
    /// Triggers a deterministic multi-step off-limb empty-space pan on the live Metal globe view.
    static let flightDeckSimulateOffLimbPan = Notification.Name("FlightDeckSimulateOffLimbPan")
}

private final class SendableSnapshotBox: @unchecked Sendable {
    let ptr: OpaquePointer
    init(_ ptr: OpaquePointer) { self.ptr = ptr }
    deinit { maplibre_visionos_free_geojson_snapshot(ptr) }
}

private final class SendablePreparedBox: @unchecked Sendable {
    let ptr: OpaquePointer
    init(_ ptr: OpaquePointer) { self.ptr = ptr }
    deinit { maplibre_visionos_free_prepared_geojson(ptr) }
}

private final class AsyncGeoJsonPipeline: @unchecked Sendable {
    struct AeroNavJob: Sendable {
        let generation: UInt64
        let pointsSnapshot: SendableSnapshotBox?
        let beaconsSnapshot: SendableSnapshotBox?
        let splitBeacons: Bool
        let beaconSplitTier: Int
        let query: @Sendable () -> String
        let splitFn: @Sendable (String, Int) -> (pointsGeoJson: String, beaconsGeoJson: String)
    }

    struct ReadyAeroNav: Sendable {
        let points: SendablePreparedBox?
        let pointsJson: String?
        let beacons: SendablePreparedBox?
        let beaconsJson: String?
    }

    struct RunwaysJob: Sendable {
        let generation: UInt64
        let snapshot: SendableSnapshotBox?
        let extractLabels: Bool
        let query: @Sendable () -> String
        let labelFn: @Sendable (String) -> [PadMapLabelAnchor]
    }

    struct ReadyRunways: Sendable {
        let runways: SendablePreparedBox?
        let runwaysJson: String?
        let labels: [PadMapLabelAnchor]?
    }

    struct AirwaysJob: Sendable {
        let generation: UInt64
        let snapshot: SendableSnapshotBox?
        let query: @Sendable () -> String
    }

    struct ReadyAirways: Sendable {
        let airways: SendablePreparedBox?
        let airwaysJson: String?
    }

    private let queue = DispatchQueue(
        label: "systems.sokoly.efb.geojson-prep",
        qos: .userInitiated
    )
    private let lock = NSLock()
    private var generation: UInt64 = 0
    private var lastPreparedBySource: [String: String] = [:]
    private var pendingAeroNav: AeroNavJob?
    private var aeroNavRunning = false
    private var readyAeroNav: (gen: UInt64, payload: ReadyAeroNav)?

    private var pendingRunways: RunwaysJob?
    private var runwaysRunning = false
    private var readyRunways: (gen: UInt64, payload: ReadyRunways)?

    private var pendingAirways: AirwaysJob?
    private var airwaysRunning = false
    private var readyAirways: (gen: UInt64, payload: ReadyAirways)?

    var hasActiveOrReadyWork: Bool {
        lock.lock()
        defer { lock.unlock() }
        return aeroNavRunning
            || runwaysRunning
            || airwaysRunning
            || pendingAeroNav != nil
            || pendingRunways != nil
            || pendingAirways != nil
            || readyAeroNav != nil
            || readyRunways != nil
            || readyAirways != nil
    }

    func reset(generation newGen: UInt64, initialJsonBySource: [String: String]) {
        lock.lock()
        generation = newGen
        lastPreparedBySource = initialJsonBySource
        pendingAeroNav = nil
        pendingRunways = nil
        pendingAirways = nil
        readyAeroNav = nil
        readyRunways = nil
        readyAirways = nil
        lock.unlock()
    }

    func invalidate(generation newGen: UInt64? = nil) {
        lock.lock()
        generation = newGen ?? (generation &+ 1)
        lastPreparedBySource.removeAll()
        pendingAeroNav = nil
        pendingRunways = nil
        pendingAirways = nil
        readyAeroNav = nil
        readyRunways = nil
        readyAirways = nil
        lock.unlock()
    }

    func enqueueAeroNav(_ job: AeroNavJob) {
        lock.lock()
        guard job.generation == generation else {
            lock.unlock()
            return
        }
        pendingAeroNav = job
        let shouldStart = !aeroNavRunning
        if shouldStart { aeroNavRunning = true }
        lock.unlock()
        if shouldStart {
            queue.async { [weak self] in self?.drainAeroNav() }
        }
    }

    func enqueueRunways(_ job: RunwaysJob) {
        lock.lock()
        guard job.generation == generation else {
            lock.unlock()
            return
        }
        pendingRunways = job
        let shouldStart = !runwaysRunning
        if shouldStart { runwaysRunning = true }
        lock.unlock()
        if shouldStart {
            queue.async { [weak self] in self?.drainRunways() }
        }
    }

    func enqueueAirways(_ job: AirwaysJob) {
        lock.lock()
        guard job.generation == generation else {
            lock.unlock()
            return
        }
        pendingAirways = job
        let shouldStart = !airwaysRunning
        if shouldStart { airwaysRunning = true }
        lock.unlock()
        if shouldStart {
            queue.async { [weak self] in self?.drainAirways() }
        }
    }

    func takeReady(
        generation expectedGen: UInt64,
        includeHeavySources: Bool = true
    ) -> (ReadyAeroNav?, ReadyRunways?, ReadyAirways?) {
        lock.lock()
        defer { lock.unlock() }
        let a = (readyAeroNav?.gen == expectedGen) ? readyAeroNav?.payload : nil
        readyAeroNav = nil
        let r: ReadyRunways?
        let w: ReadyAirways?
        if includeHeavySources {
            r = (readyRunways?.gen == expectedGen) ? readyRunways?.payload : nil
            readyRunways = nil
            w = (readyAirways?.gen == expectedGen) ? readyAirways?.payload : nil
            readyAirways = nil
        } else {
            r = nil
            w = nil
        }
        return (a, r, w)
    }

    private func prepareIfChanged(
        generation jobGen: UInt64,
        sourceName: String,
        snapshot: SendableSnapshotBox?,
        json: String
    ) -> (SendablePreparedBox?, String?) {
        guard let snapshot else { return (nil, nil) }
        lock.lock()
        let isSame = (generation == jobGen) && (lastPreparedBySource[sourceName] == json)
        lock.unlock()
        if isSame { return (nil, nil) }
        let raw = json.withCString { cStr in
            maplibre_visionos_prepare_geojson(snapshot.ptr, cStr)
        }
        guard let raw else { return (nil, nil) }
        return (SendablePreparedBox(raw), json)
    }

    private func drainAeroNav() {
        while true {
            lock.lock()
            guard let job = pendingAeroNav else {
                aeroNavRunning = false
                lock.unlock()
                return
            }
            pendingAeroNav = nil
            let curGen = generation
            lock.unlock()
            guard job.generation == curGen else { continue }

            let rawGeoJson = job.query()
            let (pointsJson, beaconsJson) = job.splitBeacons
                ? job.splitFn(rawGeoJson, job.beaconSplitTier)
                : (rawGeoJson, "{\"type\":\"FeatureCollection\",\"features\":[]}")
            let (pBox, pChangedJson) = prepareIfChanged(
                generation: job.generation,
                sourceName: "aero_nav_points",
                snapshot: job.pointsSnapshot,
                json: pointsJson
            )
            let (bBox, bChangedJson): (SendablePreparedBox?, String?) = job.beaconsSnapshot != nil
                ? prepareIfChanged(
                    generation: job.generation,
                    sourceName: "airport_beacons",
                    snapshot: job.beaconsSnapshot,
                    json: beaconsJson
                )
                : (nil, nil)

            lock.lock()
            if generation == job.generation && (pBox != nil || bBox != nil) {
                if let pChangedJson { lastPreparedBySource["aero_nav_points"] = pChangedJson }
                if let bChangedJson { lastPreparedBySource["airport_beacons"] = bChangedJson }
                readyAeroNav = (
                    job.generation,
                    ReadyAeroNav(
                        points: pBox,
                        pointsJson: pChangedJson,
                        beacons: bBox,
                        beaconsJson: bChangedJson
                    )
                )
            }
            lock.unlock()
        }
    }

    private func drainRunways() {
        while true {
            lock.lock()
            guard let job = pendingRunways else {
                runwaysRunning = false
                lock.unlock()
                return
            }
            pendingRunways = nil
            let curGen = generation
            lock.unlock()
            guard job.generation == curGen else { continue }

            let json = job.query()
            let (box, changedJson) = prepareIfChanged(
                generation: job.generation,
                sourceName: "airport_runways",
                snapshot: job.snapshot,
                json: json
            )
            let labels: [PadMapLabelAnchor]? = (changedJson != nil)
                ? (job.extractLabels ? job.labelFn(json) : [])
                : nil

            lock.lock()
            if generation == job.generation && (box != nil || labels != nil) {
                if let changedJson { lastPreparedBySource["airport_runways"] = changedJson }
                readyRunways = (
                    job.generation,
                    ReadyRunways(runways: box, runwaysJson: changedJson, labels: labels)
                )
            }
            lock.unlock()
        }
    }

    private func drainAirways() {
        while true {
            lock.lock()
            guard let job = pendingAirways else {
                airwaysRunning = false
                lock.unlock()
                return
            }
            pendingAirways = nil
            let curGen = generation
            lock.unlock()
            guard job.generation == curGen else { continue }

            let json = job.query()
            let (box, changedJson) = prepareIfChanged(
                generation: job.generation,
                sourceName: "enroute_airways",
                snapshot: job.snapshot,
                json: json
            )

            lock.lock()
            if generation == job.generation && box != nil {
                if let changedJson { lastPreparedBySource["enroute_airways"] = changedJson }
                readyAirways = (
                    job.generation,
                    ReadyAirways(airways: box, airwaysJson: changedJson)
                )
            }
            lock.unlock()
        }
    }
}

/// Live rubber-band route-leg drag HUD readout rendered beside the finger during drag.
struct RouteLegDragHudState: Equatable {
    var screenPoint: CGPoint
    var fromIdent: String
    var toIdent: String
    var deltaNm: Double
    var airspace: SpotAirspace?
}

/// `MTKView` subclass hosted inside `PadMapHostView` that keeps its `CAMetalLayer` strictly
/// un-animated (`bounds` animations stripped) and snaps subviews (like `PadTrafficOverlayUIView`)
/// to exact `bounds` without implicit CoreAnimation drift.
final class PadSyncResizeMTKView: MTKView {
    var onTouchDown: (() -> Void)?

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        onTouchDown?()
        super.touchesBegan(touches, with: event)
    }

    override init(frame frameRect: CGRect, device: (any MTLDevice)?) {
        super.init(frame: frameRect, device: device)
        configureResizeSafeLayer()
    }

    @available(*, unavailable)
    required init(coder: NSCoder) {
        super.init(coder: coder)
        configureResizeSafeLayer()
    }

    private func configureResizeSafeLayer() {
        contentMode = .center
        if let metalLayer = layer as? CAMetalLayer {
            metalLayer.contentsGravity = .center
        }
    }

    /// Removes every CoreAnimation bounds/size/transform animation (including `"bounds.size"`
    /// added by SwiftUI/UIKit layout transitions) from `targetLayer`.
    static func removeBoundsAnimations(from targetLayer: CALayer) {
        guard let keys = targetLayer.animationKeys() else { return }
        for key in keys where key.contains("bounds") || key.contains("size") || key.contains("transform") {
            targetLayer.removeAnimation(forKey: key)
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        UIView.performWithoutAnimation {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            Self.removeBoundsAnimations(from: layer)
            if let metalLayer = layer as? CAMetalLayer {
                metalLayer.contentsGravity = .center
            }
            for subview in subviews {
                if subview.frame != bounds {
                    subview.frame = bounds
                }
                Self.removeBoundsAnimations(from: subview.layer)
                subview.layer.removeAnimation(forKey: "position")
            }
            CATransaction.commit()
        }
    }
}

/// Clipped container hosting a centered `PadSyncResizeMTKView` whose `CAMetalLayer` is NEVER
/// allowed to animate its `bounds` out of sync with `drawableSize` (Apple Maps / `MKMapView`
/// overscan-canvas architecture).
///
/// During animated window transitions (rotation, Stage Manager / Split View snap, maximize/restore)
/// and interactive iPadOS corner-handle drags:
/// - The inner `MTKView` snaps without animation to a centered 1:1 overscan canvas strictly >= the
///   visible clip bounds (padded in bucket steps and capped to physical screen / memory limits).
/// - The outer `PadMapHostView` (`clipsToBounds = true`) crops/reveals the centered 1:1 Metal canvas,
///   eliminating aspect-ratio oval distortion on every frame and letting 90%+ of drag steps complete
///   in < 0.2 ms with zero `wgpu` attachment reallocation.
/// - After resizing and any ancestor `"bounds"` animation settle (~0.35 s), the inner `MTKView`
///   seamlessly snaps back to exact `bounds` inside a single disabled-action `CATransaction`.
final class PadMapHostView: UIView {
    let metalView: PadSyncResizeMTKView

    /// Invoked synchronously when the inner `MTKView` canvas size or display scale changes, or on
    /// initial layout / post-resize settle (`isSettleOrInitial == true`).
    var onCanvasResize: ((PadMapHostView, PadSyncResizeMTKView, Bool) -> Void)?

    /// Invoked when visible `bounds` changes while the existing overscan canvas already covers it
    /// (zero GPU attachment reallocation required).
    var onVisibleBoundsChange: ((PadMapHostView, PadSyncResizeMTKView) -> Void)?

    var onGeometry: ((UIWindowScene) -> Void)?

    private var lastHostBoundsSize: CGSize = .zero
    private var lastDisplayScale: CGFloat = 0.0
    private var activeCanvasSize: CGSize = .zero
    private var settleWorkItem: DispatchWorkItem?
    private var isOverscanActive: Bool = false

    /// Whether outward interactive drags jump straight to the current screen's safe extent
    /// (zero mid-drag bucket crossings and zero extra RAM over full-screen) instead of stepping
    /// in `overscanBucketPt` increments.
    private let expandToScreenOnDrag: Bool
    private let overscanBucketPt: CGFloat
    private let settleDelaySeconds: TimeInterval

    init(
        frame: CGRect = .zero,
        overscanBucketPt: CGFloat = 256.0,
        expandToScreenOnDrag: Bool = true,
        settleDelaySeconds: TimeInterval = 0.65
    ) {
        self.metalView = PadSyncResizeMTKView(frame: .zero, device: MTLCreateSystemDefaultDevice())
        self.overscanBucketPt = overscanBucketPt
        self.expandToScreenOnDrag = expandToScreenOnDrag
        self.settleDelaySeconds = settleDelaySeconds
        super.init(frame: frame)
        clipsToBounds = true
        isOpaque = true
        backgroundColor = .black
        addSubview(metalView)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        self.metalView = PadSyncResizeMTKView(frame: .zero, device: MTLCreateSystemDefaultDevice())
        self.overscanBucketPt = 256.0
        self.expandToScreenOnDrag = true
        self.settleDelaySeconds = 0.65
        super.init(coder: coder)
        clipsToBounds = true
        isOpaque = true
        backgroundColor = .black
        addSubview(metalView)
    }

    var isLiveResizingOrAnimating: Bool {
        isOverscanActive || hasActiveBoundsAnimation()
    }

    func cancelPendingSettle() {
        settleWorkItem?.cancel()
        settleWorkItem = nil
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if let scene = window?.windowScene { onGeometry?(scene) }
        updateCanvasLayout(forceNotifyIfScaleChanged: false)
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard let scene = window?.windowScene else { return }
        onGeometry?(scene)
        updateCanvasLayout(forceNotifyIfScaleChanged: true)
    }

    private func findActiveBoundsAnimation() -> CAAnimation? {
        var current: CALayer? = layer
        for _ in 0..<5 {
            guard let l = current else { break }
            if let keys = l.animationKeys() {
                for key in keys where key.contains("bounds") || key.contains("frame") {
                    if let anim = l.animation(forKey: key) {
                        return anim
                    }
                }
            }
            current = l.superlayer
        }
        return nil
    }

    func hasActiveBoundsAnimation() -> Bool {
        findActiveBoundsAnimation() != nil
    }

    private func effectiveDisplayScale() -> CGFloat {
        let raw = window?.windowScene?.screen.scale
            ?? window?.screen.scale
            ?? traitCollection.displayScale
        return raw > 0 ? raw : 2.0
    }

    private func maxLogicalOverscanExtent(for scale: CGFloat) -> CGFloat {
        let clampedScale = min(max(scale, 1.0), 2.0)
        let screen = window?.windowScene?.screen ?? window?.screen ?? UIScreen.main
        let screenMaxPt = max(screen.bounds.width, screen.bounds.height)
        // Protect 3–4 GB RAM iPads (e.g. 7th-gen iPad) from allocating oversized transient buffers.
        let maxPixelEdge: CGFloat = ProcessInfo.processInfo.physicalMemory < 4_500_000_000
            ? 2240.0
            : 2752.0
        return min(max(screenMaxPt, 320.0), maxPixelEdge / clampedScale)
    }

    private static func ceilToBucket(_ value: CGFloat, bucket: CGFloat) -> CGFloat {
        guard bucket > 1.0 else { return value.rounded(.up) }
        return (value / bucket).rounded(.up) * bucket
    }

    private func updateCanvasLayout(forceNotifyIfScaleChanged: Bool) {
        let hostSize = bounds.size
        guard hostSize.width > 1.0, hostSize.height > 1.0 else { return }

        let scale = effectiveDisplayScale()
        let hostChanged = abs(hostSize.width - lastHostBoundsSize.width) > 0.25
            || abs(hostSize.height - lastHostBoundsSize.height) > 0.25
        let scaleChanged = abs(scale - lastDisplayScale) > 0.01

        guard hostChanged || (forceNotifyIfScaleChanged && scaleChanged) || activeCanvasSize == .zero else {
            return
        }

        let previousHostSize = lastHostBoundsSize
        lastHostBoundsSize = hostSize
        lastDisplayScale = scale

        let newCenter = CGPoint(x: bounds.midX, y: bounds.midY)

        // Cold launch / first valid bounds: size 1:1 with exact host bounds (no overscan needed).
        if activeCanvasSize == .zero {
            activeCanvasSize = hostSize
            isOverscanActive = false
            UIView.performWithoutAnimation {
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                metalView.bounds = CGRect(origin: .zero, size: hostSize)
                metalView.center = newCenter
                metalView.layer.removeAnimation(forKey: "bounds")
                metalView.layer.removeAnimation(forKey: "position")
                CATransaction.commit()
            }
            onCanvasResize?(self, metalView, true)
            return
        }

        let inheritedAnim = UIView.inheritedAnimationDuration > 0.001
        let layerBoundsAnim = findActiveBoundsAnimation()
        let isAnimated = inheritedAnim || (layerBoundsAnim != nil)
        let maxExtent = maxLogicalOverscanExtent(for: scale)
        let screenBounds = (window?.windowScene?.screen ?? window?.screen ?? UIScreen.main).bounds.size
        let safeScreenW = min(max(screenBounds.width, hostSize.width), max(hostSize.width, maxExtent))
        let safeScreenH = min(max(screenBounds.height, hostSize.height), max(hostSize.height, maxExtent))

        let targetCanvas: CGSize
        if isAnimated {
            let reqW = max(previousHostSize.width, hostSize.width)
            let reqH = max(previousHostSize.height, hostSize.height)
            if activeCanvasSize.width >= reqW - 0.5 && activeCanvasSize.height >= reqH - 0.5 {
                targetCanvas = activeCanvasSize
            } else if expandToScreenOnDrag {
                let growW = max(reqW, min(max(reqW, safeScreenW), max(reqW, maxExtent)))
                let growH = max(reqH, min(max(reqH, safeScreenH), max(reqH, maxExtent)))
                targetCanvas = CGSize(width: growW, height: growH)
            } else {
                let growW = max(reqW, min(Self.ceilToBucket(reqW, bucket: overscanBucketPt), max(reqW, maxExtent)))
                let growH = max(reqH, min(Self.ceilToBucket(reqH, bucket: overscanBucketPt), max(reqH, maxExtent)))
                targetCanvas = CGSize(width: growW, height: growH)
            }
        } else if hostChanged {
            let needGrowW = hostSize.width > activeCanvasSize.width + 0.5
            let needGrowH = hostSize.height > activeCanvasSize.height + 0.5
            if !needGrowW && !needGrowH {
                targetCanvas = activeCanvasSize
            } else if expandToScreenOnDrag {
                // Jump directly to the current orientation's safe screen bounds in ONE reallocation
                // so the entire outward/diagonal drag has zero further GPU stalls and zero extra RAM
                // compared to full-screen.
                let nextW = max(activeCanvasSize.width, safeScreenW)
                let nextH = max(activeCanvasSize.height, safeScreenH)
                targetCanvas = CGSize(width: nextW, height: nextH)
            } else {
                let pad = overscanBucketPt * 0.5
                let nextW: CGFloat = needGrowW
                    ? max(hostSize.width, min(Self.ceilToBucket(hostSize.width + pad, bucket: overscanBucketPt), max(hostSize.width, maxExtent)))
                    : activeCanvasSize.width
                let nextH: CGFloat = needGrowH
                    ? max(hostSize.height, min(Self.ceilToBucket(hostSize.height + pad, bucket: overscanBucketPt), max(hostSize.height, maxExtent)))
                    : activeCanvasSize.height
                targetCanvas = CGSize(width: nextW, height: nextH)
            }
        } else {
            targetCanvas = activeCanvasSize
        }

        let canvasChanged = abs(targetCanvas.width - activeCanvasSize.width) > 0.25
            || abs(targetCanvas.height - activeCanvasSize.height) > 0.25
        let oldCenter = metalView.center

        if canvasChanged {
            activeCanvasSize = targetCanvas
            UIView.performWithoutAnimation {
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                metalView.bounds = CGRect(origin: .zero, size: targetCanvas)
                PadSyncResizeMTKView.removeBoundsAnimations(from: metalView.layer)
                CATransaction.commit()
            }
        }

        // Keep `metalView.center` aligned with `hostView.presentation().bounds` center at every
        // instant during animated transitions so the un-stretched overscan canvas never exposes edges.
        if inheritedAnim {
            metalView.center = newCenter
        } else if let boundsAnim = layerBoundsAnim,
                  (abs(oldCenter.x - newCenter.x) > 0.25 || abs(oldCenter.y - newCenter.y) > 0.25) {
            UIView.performWithoutAnimation {
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                metalView.center = newCenter
                CATransaction.commit()
            }
            // Clone `boundsAnim` (preserving `CASpringAnimation` damping/stiffness/mass when present).
            let posAnim = (boundsAnim.copy() as? CABasicAnimation) ?? CABasicAnimation(keyPath: "position")
            posAnim.keyPath = "position"
            posAnim.fromValue = NSValue(cgPoint: oldCenter)
            posAnim.toValue = NSValue(cgPoint: newCenter)
            posAnim.byValue = nil
            if posAnim.duration <= 0 {
                posAnim.duration = 0.25
            }
            metalView.layer.add(posAnim, forKey: "position")
        } else {
            UIView.performWithoutAnimation {
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                metalView.center = newCenter
                metalView.layer.removeAnimation(forKey: "position")
                CATransaction.commit()
            }
        }

        isOverscanActive = true
        scheduleSettle(after: settleDelaySeconds)

        if canvasChanged || scaleChanged {
            onCanvasResize?(self, metalView, false)
        } else if hostChanged {
            onVisibleBoundsChange?(self, metalView)
        }
    }

    private func scheduleSettle(after delay: TimeInterval) {
        settleWorkItem?.cancel()
        let item = DispatchWorkItem { [weak self] in
            self?.attemptSettleToExactBounds()
        }
        settleWorkItem = item
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: item)
    }

    private func attemptSettleToExactBounds() {
        settleWorkItem = nil
        guard window != nil else {
            isOverscanActive = false
            return
        }
        if hasActiveBoundsAnimation() {
            scheduleSettle(after: 0.15)
            return
        }
        let hostSize = bounds.size
        guard hostSize.width > 1.0, hostSize.height > 1.0 else {
            isOverscanActive = false
            return
        }
        isOverscanActive = false
        let needsShrink = abs(activeCanvasSize.width - hostSize.width) > 0.25
            || abs(activeCanvasSize.height - hostSize.height) > 0.25
        let targetCenter = CGPoint(x: bounds.midX, y: bounds.midY)
        let centerOff = abs(metalView.center.x - targetCenter.x) > 0.25
            || abs(metalView.center.y - targetCenter.y) > 0.25

        guard needsShrink || centerOff else { return }

        activeCanvasSize = hostSize
        UIView.performWithoutAnimation {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            metalView.bounds = CGRect(origin: .zero, size: hostSize)
            metalView.center = targetCenter
            PadSyncResizeMTKView.removeBoundsAnimations(from: metalView.layer)
            metalView.layer.removeAnimation(forKey: "position")
            if needsShrink {
                onCanvasResize?(self, metalView, true)
            }
            CATransaction.commit()
        }
    }
}

/// Full-screen 120 Hz Metal globe, terrain, chart, and 3D airspace viewport backed by `libmaplibre_visionos.a`.
struct MaplibreMetalView: UIViewRepresentable {
    let controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var svsSubMode: SvsSubMode
    @Binding var svsLookOffset: SvsLookOffset
    @Binding var followMode: MapFollowMode
    @Binding var northLocked: Bool
    @Binding var layers: PadLayerConfiguration
    @Binding var orbit: OrbitCameraState
    let camera: PadMapCamera
    @Binding var showHudOverlay: Bool
    @Binding var effectiveZoom: Double
    let hudWidth: CGFloat
    let onCanvasInteraction: () -> Void
    var onTapBlankMap: (() -> Void)? = nil
    /// Latitude, longitude and height of the ground there.
    var onMapLongPress: ((Double, Double, Double) -> Void)? = nil
    var pinnedLegDropPreview: PadRubberBandPreview? = nil
    /// The place that a card is about. The map marks it.
    var selectedPlace: SelectedMapPlace? = nil
    var onRouteLegDragChanged: ((RouteLegDragHudState?) -> Void)? = nil
    var onRouteLegDrop: ((PadRubberBandPreview) -> Void)? = nil
    /// GeoJSON outline (`FeatureCollection`) highlighting the currently inspected airspace.
    var inspectedAirspaceOutlineGeoJson: String? = nil
    var onTapNavPoint: ((NavigationPoint) -> Void)? = nil
    var onTapHotspot: ((String, String, String) -> Void)? = nil
    /// A briefing airport badge was tapped (design-briefing-map §5.3): opens that airport's group.
    var onTapBriefingAirport: ((String) -> Void)? = nil

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    func makeUIView(context: Context) -> PadMapHostView {
        let hostView = PadMapHostView(
            frame: .zero,
            overscanBucketPt: 256.0,
            expandToScreenOnDrag: true,
            settleDelaySeconds: 0.65
        )
        let view = hostView.metalView
        view.colorPixelFormat = .bgra8Unorm
        view.framebufferOnly = false
        view.autoResizeDrawable = false
        view.contentMode = .center
        view.preferredFramesPerSecond = 120
        view.isPaused = false
        view.enableSetNeedsDisplay = false
        view.isOpaque = true
        view.clearColor = MTLClearColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0)
        if let metalLayer = view.layer as? CAMetalLayer {
            metalLayer.contentsGravity = .center
            metalLayer.presentsWithTransaction = true
        }
        let trafficOverlay = PadTrafficOverlayUIView(frame: view.bounds)
        trafficOverlay.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(trafficOverlay)
        let coordinator = context.coordinator
        coordinator.hostView = hostView
        coordinator.metalView = view
        coordinator.trafficOverlayView = trafficOverlay
        hostView.onCanvasResize = { [weak coordinator] host, mtkView, isSettleOrInitial in
            coordinator?.handleCanvasResize(in: host, metalView: mtkView, isSettleOrInitial: isSettleOrInitial)
        }
        hostView.onVisibleBoundsChange = { [weak coordinator] host, mtkView in
            coordinator?.handleVisibleBoundsChange(in: host, metalView: mtkView)
        }
        view.onTouchDown = { [weak coordinator] in coordinator?.handleTouchDown() }
        camera.onRequest = { [weak coordinator] in coordinator?.noteInteractiveActivity() }
        hostView.onGeometry = { [weak coordinator] scene in
            coordinator?.parent.controller.updateSensorGeometry(scene, opening: false)
        }
        coordinator.attach(to: view)
        return hostView
    }

    func updateUIView(_ uiView: PadMapHostView, context: Context) {
        context.coordinator.parent = self
        context.coordinator.hostView = uiView
        context.coordinator.metalView = uiView.metalView
        #if FLIGHTDECK_PERF_TRACE
        context.coordinator.recordUpdateUIViewCall()
        #endif
        context.coordinator.syncFrameClock(uiView.metalView)
        context.coordinator.noteHostStateChanged()
    }

    static func dismantleUIView(_ uiView: PadMapHostView, coordinator: Coordinator) {
        coordinator.stopClock()
        uiView.onGeometry = nil
        uiView.cancelPendingSettle()
        uiView.onCanvasResize = nil
        uiView.onVisibleBoundsChange = nil
        uiView.metalView.delegate = nil
        uiView.metalView.isPaused = true
    }

    @MainActor
    final class Coordinator: NSObject, MTKViewDelegate, UIGestureRecognizerDelegate {
        var parent: MaplibreMetalView
        private var mapPtr: OpaquePointer?
        private var configuredBody: CelestialBody?
        private var configuredLayers: PadLayerConfiguration?
        /// The chart and terrain files that are on the map.
        private var configuredSheets: MapSheets?
        private var cachedSectionalRev: UInt64?
        private var cachedSectionalDayKey: Int = -1
        private var cachedInstalledSectionalPaths: [String] = []
        private var cachedDrapeManifestUrl: String?
        private var loadedChartOnMap: EarthAeroChart = .none
        private var vfrTerminalActive: Bool = false
        private var appliedVfrTerminalOpacity: Double = -1.0
        private var configuredPackSet: ResolvedAeroPackSet?
        private var configuredPrimaryMode: PadPrimaryViewMode?
        private var configuredSymbologyScale: MapSymbologyScaleProfile?
        private var currentSymbologyProfile: MapSymbologyScaleProfile = .ipadPro11Default
        private var configuredRouteRevision: UInt64 = 0
        private var configuredRunwayRevision: UInt64 = 0
        private var configuredPlateRevision: UInt64 = 0
        private let weatherSync = PadMapWeatherSync()
        private var lastSyncedPlateUrl: String?
        private var lastSyncedPlateCorners: [Double]?
        private var lastRunwayCloseZoom: Bool = false
        private var cachedOverlayRouteRevision: UInt64 = .max
        private var cachedOverlayTimes: [TimeOnTargetSolution.Point] = []
        private var cachedOverlayPreview: ProcedurePreviewState?
        private var cachedOverlayActiveWaypointIdx: Int = -1
        private var cachedOverlayTerrain3D: Bool = true
        private var cachedOverlayWaypoints: [PadWaypointOverlayItem] = []
        private var cachedKmlPreviewing: Bool = false
        private var cachedKmlPointCount: Int = 0
        private var cachedKmlCoords: [PadRouteCoordinate] = []
        private var lastAvailableMemSyncMediaTime: CFTimeInterval = -100.0
        private var currentMapGeneration: UInt64 = 0
        private let geoJsonPipeline = AsyncGeoJsonPipeline()
        private var liveOrbit: OrbitCameraState?
        private let cameraMotion = PadMapCameraMotion()
        private let backdrop = PadMapBackdrop()
        /// The finger on the map has stopped it, and with that has done its work.
        private var hasTouchCaughtMap = false
        private var lastOrbitBindingSyncMediaTime: CFTimeInterval = -100.0
        private var lastEffectiveZoomSyncMediaTime: CFTimeInterval = -100.0
        private var liveSvsLookOffset = SvsLookOffset()
        private var svsLookSpring = SvsLookSpringState()
        private var isSvsLookGestureActive = false
        private var lastSvsSpringMediaTime: CFTimeInterval = 0.0
        private var lastSvsPrimaryMode: PadPrimaryViewMode = .map
        private var lastSvsSubMode: SvsSubMode = .fpv
        private var lastSyncedParentSvsLook = SvsLookOffset()
        #if FLIGHTDECK_PERF_TRACE
        private enum PerfBenchProfile: String {
            case standard
            case extreme
            case tacEdge = "tac_edge"
            case airspaceTilt = "tilt"

            private static let tiltDuration: Double = {
                let env = ProcessInfo.processInfo.environment
                let cycles = env["FLIGHTDECK_PERF_TILT_CYCLES"].flatMap(Int.init) ?? 5
                return 8 + 2 * Double(min(max(cycles, 1), 60))
            }()

            var durationSeconds: Double {
                switch self {
                case .standard: 15.0
                case .extreme, .tacEdge: 18.0
                case .airspaceTilt: Self.tiltDuration
                }
            }
        }

        private struct PerfBenchSite {
            let name: String
            let latitude: Double
            let longitude: Double
            let elevationMeters: Double

            static func parseEnvironment(
                _ env: [String: String] = ProcessInfo.processInfo.environment
            ) -> (site: PerfBenchSite, profile: PerfBenchProfile)? {
                guard let rawBench = env["FLIGHTDECK_PERF_BENCH"]?
                    .trimmingCharacters(in: .whitespacesAndNewlines),
                      !rawBench.isEmpty else {
                    return nil
                }
                let upperBench = rawBench.uppercased()
                if upperBench == "0" || upperBench == "FALSE" || upperBench == "NO" || upperBench == "OFF" {
                    return nil
                }
                let benchParts = rawBench.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false)
                let siteToken = String(benchParts[0]).trimmingCharacters(in: .whitespacesAndNewlines)
                let profileToken = benchParts.count == 2
                    ? String(benchParts[1]).trimmingCharacters(in: .whitespacesAndNewlines)
                    : nil
                let rawProfile = (profileToken?.isEmpty == false ? profileToken : nil)
                    ?? (siteToken.uppercased() == "EXTREME" ? "extreme" : nil)
                    ?? env["FLIGHTDECK_PERF_BENCH_PROFILE"]?.trimmingCharacters(in: .whitespacesAndNewlines)
                    ?? "standard"
                let profile: PerfBenchProfile
                switch rawProfile.lowercased() {
                case "extreme", "adverse", "stress":
                    profile = .extreme
                case "tac_edge", "tac-edge", "tacedge":
                    profile = .tacEdge
                case "tilt":
                    profile = .airspaceTilt
                default:
                    profile = .standard
                }
                let upperSiteToken = siteToken.uppercased()
                let rawSelector = (upperSiteToken == "1" || upperSiteToken == "TRUE" || upperSiteToken == "YES" || upperSiteToken == "EXTREME")
                    ? (env["FLIGHTDECK_PERF_BENCH_SITE"]?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "KEWR")
                    : siteToken
                return (resolveSite(rawSelector), profile)
            }

            private static func resolveSite(_ rawSelector: String) -> PerfBenchSite {
                switch rawSelector.uppercased() {
                case "1", "KEWR", "NYC", "EWR":
                    return PerfBenchSite(name: "KEWR", latitude: 40.70, longitude: -74.15, elevationMeters: 6.0)
                case "KBWI", "BWI", "BALTIMORE":
                    return PerfBenchSite(name: "KBWI", latitude: 39.55, longitude: -76.55, elevationMeters: 60.0)
                case "KASE", "ASE", "ASPEN":
                    return PerfBenchSite(name: "KASE", latitude: 39.2232, longitude: -106.8688, elevationMeters: 2384.0)
                case "KTEX", "TEX", "TELLURIDE":
                    return PerfBenchSite(name: "KTEX", latitude: 37.9538, longitude: -107.9085, elevationMeters: 2765.0)
                case "KTRK", "TRK", "TRUCKEE":
                    return PerfBenchSite(name: "KTRK", latitude: 39.3200, longitude: -120.1396, elevationMeters: 1798.0)
                case "KJAC", "JAC", "JACKSON":
                    return PerfBenchSite(name: "KJAC", latitude: 43.6073, longitude: -110.7377, elevationMeters: 1966.0)
                case "KSEA", "SEA", "SEATTLE":
                    return PerfBenchSite(name: "KSEA", latitude: 47.4502, longitude: -122.3088, elevationMeters: 132.0)
                case "KLAX", "LAX":
                    return PerfBenchSite(name: "KLAX", latitude: 33.9425, longitude: -118.4081, elevationMeters: 38.0)
                case "VQPR", "PBH", "PARO":
                    return PerfBenchSite(name: "VQPR", latitude: 27.4032, longitude: 89.4246, elevationMeters: 2235.0)
                case "VNLK", "LUA", "LUKLA":
                    return PerfBenchSite(name: "VNLK", latitude: 27.6869, longitude: 86.7314, elevationMeters: 2845.0)
                case "LOWI", "INN", "INNSBRUCK":
                    return PerfBenchSite(name: "LOWI", latitude: 47.2602, longitude: 11.3440, elevationMeters: 581.0)
                case "ZULS", "LXA", "LHASA":
                    return PerfBenchSite(name: "ZULS", latitude: 29.2978, longitude: 90.9119, elevationMeters: 3570.0)
                case "ZUNZ", "LZY", "NYINGCHI":
                    return PerfBenchSite(name: "ZUNZ", latitude: 29.3033, longitude: 94.3353, elevationMeters: 2949.0)
                case "VNKT", "KTM", "KATHMANDU":
                    return PerfBenchSite(name: "VNKT", latitude: 27.6966, longitude: 85.3591, elevationMeters: 1338.0)
                case "LSZS", "SMV", "SAMEDAN":
                    return PerfBenchSite(name: "LSZS", latitude: 46.5341, longitude: 9.8841, elevationMeters: 1707.0)
                default:
                    let parts = rawSelector.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }
                    if (2...3).contains(parts.count),
                       let lat = Double(parts[0]), lat.isFinite, (-89.0...89.0).contains(lat),
                       let lon = Double(parts[1]), lon.isFinite, (-180.0...180.0).contains(lon) {
                        let elev = (parts.count == 3 ? Double(parts[2]) : nil) ?? 0.0
                        return PerfBenchSite(
                            name: String(format: "%.3f,%.3f", lat, lon),
                            latitude: lat,
                            longitude: lon,
                            elevationMeters: elev.isFinite ? elev : 0.0
                        )
                    }
                    return PerfBenchSite(name: "KEWR", latitude: 40.70, longitude: -74.15, elevationMeters: 6.0)
                }
            }
        }

        private let perfTraceEnabled: Bool = true
        private let perfBenchConfig: (site: PerfBenchSite, profile: PerfBenchProfile)? = PerfBenchSite.parseEnvironment()
        private var perfBenchSite: PerfBenchSite? { perfBenchConfig?.site }
        private var perfBenchProfile: PerfBenchProfile { perfBenchConfig?.profile ?? .standard }
        private var perfBenchEnabled: Bool { perfBenchConfig != nil }
        private var perfTraceFrameCounter: UInt32 = 0
        private var perfBenchMapInitMediaTime: CFTimeInterval = -1.0
        private var perfBenchSetupDone: Bool = false
        private var perfInspectedOutline: String?
        private var perfBenchStartMediaTime: CFTimeInterval = -1.0
        private var perfBenchLastStepMediaTime: CFTimeInterval = -1.0
        private var perfBenchFinished: Bool = false
        private var perfBenchMinZoom: Double = 99.0
        private var perfBenchMaxZoom: Double = 0.0
        private var perfBenchMaxPitchDeg: Double = 0.0
        private var perfBenchActiveFrames: UInt32 = 0
        private var isPerfBenchGesture: Bool = false {
            didSet {
                if oldValue && !isPerfBenchGesture {
                    let now = CACurrentMediaTime()
                    lastGestureEndMediaTime = now
                    if !isUserGestureActive {
                        syncLiveOrbitToBinding(force: true, nowMedia: now)
                    }
                }
            }
        }
        private static let perfSignpostLog = OSLog(subsystem: "systems.sokoly.efb", category: "Perf")
        private static let perfWriteQueue = DispatchQueue(label: "systems.sokoly.efb.perfwrite", qos: .utility)
        private var perfLastDrawStartMedia: CFTimeInterval = 0.0
        private var perfUpdateUIViewCount: UInt32 = 0
        private var perfGestureEventCount: UInt32 = 0
        private var perfLastSyncRunwaysNs: UInt64 = 0
        private var perfLastSyncAeroNavNs: UInt64 = 0
        private var perfLastSyncAirwaysNs: UInt64 = 0
        private var perfDiagPrevCpuSec: Double = Coordinator.processCpuSeconds()
        private var perfLastExportMediaTime: CFTimeInterval = 0.0
        private var perfLastRendererReady: Bool = false
        private var perfLastTracksChanged = false
        private var perfLastDynamicStyleChanged = false
        private var perfLastGeoJsonChanged = false
        private var perfLastRendererLoading: Bool = false
        private var perfLastStateOrCameraChanged: Bool = false
        private var perfLastSettleWindowActive: Bool = false
        private var perfLastMapNeedsRender: Bool = false
        private var perfLastDesiredFps: Int = 120
        #endif
        private var lastViewportRefSyncMediaTime: CFTimeInterval = -100.0
        private var lastCheckedStoreRevision: UInt64 = 0
        private var lastPackCheckMediaTime: CFTimeInterval = -100.0
        private var cachedEarthNavdataUsable: Bool = true
        private var cachedPackSet = ResolvedAeroPackSet(
            airspace: nil,
            waypoints: nil,
            vfrSectional: nil,
            vfrTerminal: nil,
            ifrLow: nil,
            ifrHigh: nil
        )
        private var commandQueue: MTLCommandQueue?
        private var hudQueue: MTLCommandQueue?
        private var hudMonitor: PadHudMonitor?
        private var hudPainter: PadHudPainter?
        private var hudUnavailable = false
        private var svsClock: CADisplayLink?
        private var targetTime: CFTimeInterval?
        private var hudVisible: Bool {
            parent.primaryMode == .svs && parent.svsSubMode == .fpv && parent.showHudOverlay
        }
        private var mapPixelWidth: UInt32 = 0
        private var mapPixelHeight: UInt32 = 0
        private var mapPixelRatio: Double = 0.0
        private var lastRenderedPixelRatio: Double = 0.0
        private var lastRenderedCover = MapCover()
        /// The view from the aircraft looks ahead, whatever lies over it.
        private var shownCover: MapCover {
            parent.primaryMode == .map ? cameraMotion.cover : MapCover()
        }
        private var lastResizeMediaTime: CFTimeInterval = -100.0
        private var lastSyncDrawMediaTime: CFTimeInterval = -100.0
        private var isPerformingSyncDraw: Bool = false
        private var startMediaTime: CFTimeInterval = CACurrentMediaTime()
        private var lastReportedZoom: Double = -1.0
        private var lastSkySyncMediaTime: CFTimeInterval = -100.0
        private var lastSkyTerminatorState: Bool?
        private var lastSkyHasAeroChart: Bool?
        private var lastSkyPrimaryMode: PadPrimaryViewMode?
        private var needsInitialStarUpload: Bool = true
        private var lastQuantizedSkyKey: QuantizedSkyKey?
        private var appliedSvsPresentationKey: SvsPresentationKey?
        private var appliedAirspaceCapFt: Double?
        private var airspaceCapUpdateTime: CFTimeInterval = 0
        private var lastBarrierSyncMediaTime: CFTimeInterval = -100.0
        private var lastBarrierKey: (Int, Int, Int)?
        private var lastSvsRampUpdateMediaTime: CFTimeInterval = -100.0
        private var cachedCenterElevationMeters: Double = 0.0
        private var lastTrackSceneInputsKey: TrackSceneInputsKey?
        private var lastUploadedTrackScene: PadTrackScene?
        weak var hostView: PadMapHostView?
        weak var metalView: MTKView?
        weak var trafficOverlayView: PadTrafficOverlayUIView?

        // Adaptive idle-frame & thermal-reduction state
        private var lastRenderedOrbit: OrbitCameraState?
        private var lastRenderedPrimaryMode: PadPrimaryViewMode?
        private var lastRenderedBody: CelestialBody?
        private var lastRenderedLayers: PadLayerConfiguration?
        private var lastRenderedMapPtr: OpaquePointer?
        private var lastRenderedDrawableSize: CGSize = .zero
        private var lastActiveInteractionMediaTime: CFTimeInterval = CACurrentMediaTime()
        private var lastStepFrameMediaTime: CFTimeInterval = -100.0
        private var lastHostOrbitSnapshot: OrbitCameraState?
        private var lastHostLayersSnapshot: PadLayerConfiguration?
        private var lastHostPrimaryModeSnapshot: PadPrimaryViewMode?
        private var lastHostFollowModeSnapshot: MapFollowMode?
        private var lastHostNorthLockedSnapshot: Bool?
        private var lastHostPinnedLegPreview: PadRubberBandPreview?
        private var lastHostSelectedPlace: SelectedMapPlace?
        private var lastOverlayTelemetryKey: QuantizedOverlayTelemetryKey?
        private var lastOverlayOrbit: OrbitCameraState?
        private var lastOverlayCover = MapCover()
        private var lastOverlayPrimaryMode: PadPrimaryViewMode?
        private var lastOverlayLayers: PadLayerConfiguration?
        private var presentedPanel = PanelMapDrawing()
        private var lastOverlayPanel = PanelMapDrawing()
        private var panelDrawing: PanelMapDrawing {
            guard parent.layers.flightPlanRoute, parent.controller.celestialBody.isEarthWgs84,
                  !parent.controller.isPreviewingTrack else { return PanelMapDrawing() }
            return parent.controller.panelStatus.panelMap
        }

        private var lastOverlayRouteRev: UInt64 = .max
        private var lastOverlayRunwayRev: UInt64 = .max
        private var lastOverlayTrafficRev: UInt64 = .max
        private var lastOverlayActiveWaypointIdx: Int = -1
        private var lastOverlayDesignatedTrackId: UInt64?
        private var lastOverlayLegPreview: PadRubberBandPreview?
        private var lastOverlayKmlPreviewing: Bool = false
        private var lastOverlayKmlPointCount: Int = -1
        private var lastOverlayVtfKey: String = ""
        private var lastOverlayTimes: [TimeOnTargetSolution.Point] = []
        private var lastOverlayViewportSize: CGSize = .zero
        private var lastOverlayScaleProfile: MapSymbologyScaleProfile?
        private var lastProfileSampleRevision: UInt64 = .max
        private var lastProfileSampleMediaTime: CFTimeInterval = -100.0

        private struct QuantizedSkyKey: Equatable {
            let bodyRaw: UInt8
            let hasSun: Bool
            let sunX: Int
            let sunY: Int
            let sunZ: Int
            let hasMoon: Bool
            let moonX: Int
            let moonY: Int
            let moonZ: Int
            let nightBrightnessStep: Int
            let atmosphere: Bool
        }

        private struct SvsPresentationKey: Equatable {
            let svsActive: Bool
            let svsTerrainActive: Bool
            let svsBuildingsActive: Bool
            let svsTerrainMode: SvsTerrainColorMode
            let quantizedAltM: Double
            let groundInhibited: Bool
            let aeroChart: EarthAeroChart
            let chartOpacity: Double
            let vfrTerminalActive: Bool
            let plateVisible: Bool
            let plateOpacity: Double
        }

        private struct QuantizedTrafficKey: Equatable {
            let trackId: UInt64
            let latE5: Int
            let lonE5: Int
            let alt5m: Int
            let hdgHalfDeg: Int
            let threat: TrafficThreatLevel
            let onGround: Bool
        }

        private struct QuantizedOverlayTelemetryKey: Equatable {
            let gnssValid: Bool
            let hasOwnLatLon: Bool
            let ownLatE5: Int
            let ownLonE5: Int
            let ownAlt5m: Int
            let ownHdgHalfDeg: Int
            let ownTrkHalfDeg: Int
            let ownGsKt: Int
            let traffic: [QuantizedTrafficKey]

            init(frame: FlightDeckFrame) {
                let own = frame.ownship
                self.gnssValid = own.gnssValid
                self.hasOwnLatLon = (own.latitudeDeg != nil && own.longitudeDeg != nil)
                self.ownLatE5 = Int(((own.latitudeDeg ?? 0.0) * 1_000_000.0).rounded())
                self.ownLonE5 = Int(((own.longitudeDeg ?? 0.0) * 1_000_000.0).rounded())
                self.ownAlt5m = Int((own.cameraHeightM ?? 0.0).rounded())
                self.ownHdgHalfDeg = Int(((own.trueHeadingDeg ?? 0.0) * 10.0).rounded())
                self.ownTrkHalfDeg = Int(((own.groundTrackTrueDeg ?? 0.0) * 10.0).rounded())
                self.ownGsKt = Int((own.groundSpeedKt ?? 0.0).rounded())
                self.traffic = frame.traffic.map { t in
                    QuantizedTrafficKey(
                        trackId: t.trackId,
                        latE5: Int((t.latitudeDeg * 1_000_000.0).rounded()),
                        lonE5: Int((t.longitudeDeg * 1_000_000.0).rounded()),
                        alt5m: Int((Double(t.altitudeMslM) / 2.0).rounded()),
                        hdgHalfDeg: Int((Double(t.trackTrueDeg ?? 0.0) * 10.0).rounded()),
                        threat: t.threat,
                        onGround: t.onGround
                    )
                }
            }
        }

        private struct TrackSceneInputsKey: Equatable {
            let panel: PanelMapDrawing.Paths
            let mapPtrBits: Int
            let routeRevision: UInt64
            let routeOverlayRevision: UInt64
            let activeWaypointIndex: Int
            let showRoute: Bool
            let isPreviewingTrack: Bool
            let kmlPointCount: Int
            let vtfKey: String
            let rubberBand: PadRubberBandPreview?
            let bodyRadiusMeters: Double
            let adaptiveScaleStep: Int
            let standbySignature: String
            let alternatesSignature: String
        }

        private static func sameCameraPose(_ a: OrbitCameraState?, _ b: OrbitCameraState?) -> Bool {
            guard let a, let b else { return a == nil && b == nil }
            return a.latitude == b.latitude
                && a.longitude == b.longitude
                && a.zoom == b.zoom
                && a.pitchDeg == b.pitchDeg
                && a.bearingDeg == b.bearingDeg
                && a.globePose == b.globePose
        }
        #if FLIGHTDECK_PERF_TRACE
        private var thermalWindowStartMediaTime: CFTimeInterval = CACurrentMediaTime()
        private var thermalWindowStartCpuSec: Double = Coordinator.processCpuSeconds()
        private var thermalMetalFrames: Int = 0
        private var thermalOverlayFrames: Int = 0
        private var thermalStepCalls: Int = 0
        private var thermalDrawTicks: Int = 0
        #endif

        // 1:1 Ground-anchor pan & pinch gesture state (`Map` mode)
        private var hasPanAnchor: Bool = false
        private var panStartedOnGlobe: Bool = false
        private var panAnchorLat: Double = 0.0
        private var panAnchorLon: Double = 0.0
        private var panAnchorElevM: Double = 0.0
        private var lastPanLocation: CGPoint = .zero

        private var pinchStartZoom: Double = 1.55
        private var lastPinchScale: CGFloat = 1.0
        private var pinchStartChaseDistance: Double = 220.0
        private var hasPinchAnchor: Bool = false
        private var pinchAnchorLat: Double = 0.0
        private var pinchAnchorLon: Double = 0.0
        private var pinchAnchorElevM: Double = 0.0

        private var lastTiltTranslation: CGPoint = .zero
        private var lastRotationRad: CGFloat = 0.0
        private var rotationUnlockedDeadzone: Bool = false
        /// A turn that would end nearer to north than this ends with north up.
        private var northSnapDeg = 0.0
        /// How fast the fingers of a pinch move, and the middle between them, while both are on the map.
        private var pinchSpeed = MapPinchSpeed()
        private var pinchMiddle = CGPoint.zero
        private let hapticDetent = UIImpactFeedbackGenerator(style: .light)

        private var activeOrbit: OrbitCameraState {
            liveOrbit ?? parent.orbit
        }

        private func mutateActiveOrbit(_ body: (inout OrbitCameraState) -> Void) {
            var orb = liveOrbit ?? parent.orbit
            body(&orb)
            liveOrbit = orb
            parent.camera.show(orb, movingTo: cameraMotion.goal, following: parent.followMode)
        }

        /// Takes up what the pilot or a card asks of the camera, and moves it by one frame.
        private func stepCameraMotion(mapPtr: OpaquePointer, ownship: OwnshipSnapshot?, nowMedia: CFTimeInterval) {
            if lastRenderedBody != parent.controller.celestialBody {
                cameraMotion.reset()
                liveOrbit = nil
            }
            let isMapShown = lastRenderedMapPtr == mapPtr && lastRenderedPrimaryMode == .map
                && lastRenderedBody == parent.controller.celestialBody
            if cameraMotion.makeRoom(for: parent.camera.cover, isMapShown: isMapShown, now: nowMedia) {
                noteInteractiveActivity()
            }
            let shown = isMapShown ? PadMapCameraMotion.pose(showing: activeOrbit, on: mapPtr) : nil
            var follow = parent.followMode
            if let move = parent.camera.takeRequestedMove(), !isUserGestureActive {
                if move.place != nil, follow != .free {
                    parent.followMode = .free
                    follow = .free
                }
                if let bearing = move.bearingDeg, !PadMapCamera.isNorth(bearing) { parent.northLocked = false }
                if let shown {
                    cameraMotion.ease(to: move, from: shown, now: nowMedia)
                } else {
                    cut(to: move)
                }
            }
            cameraMotion.follow(follow, aircraft: followedAircraft(ownship), from: shown, now: nowMedia)
            guard let frame = cameraMotion.frame(on: mapPtr, now: nowMedia) else { return }
            noteInteractiveActivity()
            if !cameraMotion.isRunning { lastGestureEndMediaTime = nowMedia }
            if frame.isTurnedNorth { parent.northLocked = true }
            if frame.isZoomOnly {
                mutateActiveOrbit { orb in
                    orb.zoom = frame.pose.style_zoom
                    orb.pitchDeg = frame.pose.pitch_deg
                    orb.globePose = nil
                }
                return
            }
            applyGlobePose(
                frame.pose, forceZeroBearing: frame.isTurnedNorth || (cameraMotion.goal == nil && parent.northLocked)
            )
        }

        /// Shows the view that a move asks for on a map that was not on the screen.
        private func cut(to move: PadMapCameraMove) {
            mutateActiveOrbit { orb in
                orb.latitude = move.place?.latitudeDeg ?? orb.latitude
                orb.longitude = move.place?.longitudeDeg ?? orb.longitude
                orb.zoom = move.zoom ?? orb.zoom
                orb.bearingDeg = move.bearingDeg ?? orb.bearingDeg
                orb.pitchDeg = move.pitchDeg ?? orb.pitchDeg
                orb.globePose = nil
            }
            syncLiveOrbitToBinding(force: true, nowMedia: CACurrentMediaTime())
        }

        /// Lets the glass of the controls suit the map under them.
        private func readBackdrop(of map: MTLTexture, with commands: MTLCommandBuffer) {
            let camera = parent.camera
            guard parent.primaryMode == .map else { return }
            backdrop.read(map, isMapMoving: isCameraMoving, with: commands) { camera.note(brightness: $0) }
        }

        private func followedAircraft(_ ownship: OwnshipSnapshot?) -> PadFollowedAircraft? {
            guard let ownship, let latitude = ownship.latitudeDeg, let longitude = ownship.longitudeDeg,
                  abs(latitude) > 1e-4 || abs(longitude) > 1e-4 else { return nil }
            let isMoving = (ownship.groundSpeedKt ?? 0) >= 3
            return PadFollowedAircraft(
                place: MapPlace(latitudeDeg: latitude, longitudeDeg: longitude),
                trackDeg: (isMoving ? ownship.groundTrackTrueDeg : nil)
                    ?? ownship.trueHeadingDeg ?? ownship.groundTrackTrueDeg
            )
        }

        /// Whether the view changes on its own or under a finger. Work that can wait does until it stands.
        private var isCameraMoving: Bool { isUserGestureActive || cameraMotion.isRunning }

        /// A finger takes the camera from whatever moves it.
        private func noteGesture(isActive: Bool, was: Bool) {
            if isActive {
                stopCameraMotion()
            } else if was {
                let now = CACurrentMediaTime()
                lastGestureEndMediaTime = now
                if !isCameraMoving { syncLiveOrbitToBinding(force: true, nowMedia: now) }
            }
        }

        private func stopCameraMotion() {
            cameraMotion.stop()
            // The turn to north was not finished, so north is not locked to the top.
            if parent.northLocked, !PadMapCamera.isNorth(activeOrbit.bearingDeg) { parent.northLocked = false }
        }

        /// A finger holds a gliding map still, and does nothing else until the next touch.
        func handleTouchDown() {
            hasTouchCaughtMap = cameraMotion.catchByTouch()
            guard hasTouchCaughtMap else { return }
            stopCameraMotion()
            let now = CACurrentMediaTime()
            lastGestureEndMediaTime = now
            syncLiveOrbitToBinding(force: true, nowMedia: now)
        }

        /// Lets the map go on when a finger leaves it while it still moves.
        private func startCoast(from recognizer: UIPanGestureRecognizer, in view: UIView) {
            let now = CACurrentMediaTime()
            guard parent.primaryMode == .map, parent.followMode == .free, activeLegDragIndex == nil,
                  !activeLegDragStartedByLongPress, now - lastPanMediaTime < 0.1,
                  let pose = activeOrbit.globePose?.cStruct(orbit: activeOrbit) else { return }
            let velocity = recognizer.velocity(in: view)
            let location = recognizer.location(in: view)
            cameraMotion.coast(
                MaplibreVisionOSPanRelease(
                    pose: pose, x: location.x, y: location.y, velocity_x: velocity.x, velocity_y: velocity.y,
                    ground_elevation_meters: panAnchorElevM, started_on_globe: panStartedOnGlobe,
                    north_locked: parent.northLocked
                ),
                now: now
            )
        }

        /// Lets the map go on zooming and turning when two fingers leave it. The pinch and the turn end one after
        /// the other, and the last of them calls this for both.
        private func startSpin(from recognizer: UIGestureRecognizer, in view: UIView) {
            defer { northSnapDeg = 0 }
            if recognizer.state != .ended { pinchSpeed = MapPinchSpeed() }
            guard parent.primaryMode == .map, let mapPtr,
                  let pose = PadMapCameraMotion.pose(showing: activeOrbit, on: mapPtr) else { return }
            let now = CACurrentMediaTime()
            let isFollowing = parent.followMode != .free
            let offset = cameraMotion.cover.middleOffset
            let middle = isFollowing
                ? CGPoint(x: view.bounds.midX + offset.dx, y: view.bounds.midY + offset.dy) : pinchMiddle
            let release = MaplibreVisionOSPinchRelease(
                pose: pose, x: middle.x, y: middle.y, zoom_velocity: pinchSpeed.zoomVelocity(at: now),
                bearing_velocity: isFollowing ? 0 : pinchSpeed.bearingVelocity(at: now),
                bearing_snap_deg: isFollowing || parent.northLocked ? 0 : northSnapDeg,
                min_eq_zoom: 0.5, max_eq_zoom: 18, max_pitch_deg: 89, north_locked: parent.northLocked
            )
            if cameraMotion.spin(release, on: mapPtr, now: now) { hapticDetent.impactOccurred() }
            noteInteractiveActivity()
        }

        private func syncLiveOrbitToBinding(force: Bool, nowMedia: CFTimeInterval) {
            guard let orb = liveOrbit else { return }
            guard force || !isCameraMoving else { return }
            lastOrbitBindingSyncMediaTime = nowMedia
            if !Self.sameCameraPose(parent.orbit, orb) {
                parent.orbit = orb
            }
            if force {
                liveOrbit = nil
            }
        }

        private func applyGlobePose(_ cPose: MaplibreVisionOSGlobePose, forceZeroBearing: Bool) {
            mutateActiveOrbit { orb in
                orb.latitude = cPose.center_lat
                orb.longitude = cPose.center_lon
                orb.zoom = cPose.style_zoom
                orb.pitchDeg = cPose.pitch_deg
                orb.bearingDeg = forceZeroBearing ? 0.0 : Self.normalizeDegrees(cPose.bearing_deg)
                orb.centerElevationMeters = cPose.target_elevation_meters
                orb.globePose = GlobeCameraPose(cPose: cPose)
            }
            let now = CACurrentMediaTime()
            syncLiveOrbitToBinding(force: !isCameraMoving, nowMedia: now)
        }
        private weak var trackpadTiltRecognizer: UIPanGestureRecognizer?
        private var lastTrackpadTiltTranslation: CGPoint = .zero
        private var cachedAirportLabels: [PadMapLabelAnchor] = []
        private var cachedSvsBadges: [BriefingAirportBadge] = []
        private var cachedSvsBadgeRevision: UInt64 = .max
        private var cachedSvsSelectedAirport: String?
        private var lastRunwayFetchLat: Double = .nan
        private var lastRunwayFetchLon: Double = .nan
        private var lastAeroNavFetchLat: Double = .nan
        private var lastAeroNavFetchLon: Double = .nan
        private var lastAeroNavFetchSpanLat: Double = .nan
        private var lastAeroNavFetchSpanLon: Double = .nan
        private var lastAeroNavFetchZoom: Double = .nan
        private var lastAeroNavBboxZoom: Double = .nan
        private var lastAeroNavZoomBand: Int = Int.min
        private var lastAeroNavMaskRaw: UInt32 = 0
        private var lastAeroNavChartStyleRaw: UInt8 = 0
        private var lastAeroNavStylePreset: MapStylePreset = .vfr
        private var lastAeroNavStyleOverrides = MapStyleOverridesModel()
        private var lastAeroNavStoreRevision: UInt64 = 0
        private var lastBeaconSplitTier: Int = 0
        private var lastAirwaysFetchLat: Double = .nan
        private var lastAirwaysFetchLon: Double = .nan
        private var lastAirwaysFetchSpanLat: Double = .nan
        private var lastAirwaysFetchSpanLon: Double = .nan
        private var lastAirwaysFetchZoom: Double = .nan
        /// `FlightDeckController.briefingOverlayRevision` last pushed to the `briefing_hazards` source.
        private var configuredBriefingRevision: UInt64 = 0
        /// `FlightDeckController.airmassOverlayRevision` last pushed to weather GeoJSON sources.
        private var configuredAirmassRevision: UInt64 = 0
        private var lastRunwayPulseMediaTime: CFTimeInterval = -100.0
        private var lastAirwaysIncludeLow: Bool = false
        private var lastUploadedGeoJsonBySource: [String: String] = [:]
        private var lastAppliedLayerVisibility: [String: Bool] = [:]
        private var isPanningGesture: Bool = false {
            didSet { noteGesture(isActive: isPanningGesture, was: oldValue) }
        }
        private var isPinchingGesture: Bool = false {
            didSet { noteGesture(isActive: isPinchingGesture, was: oldValue) }
        }
        private var isRotatingGesture: Bool = false {
            didSet { noteGesture(isActive: isRotatingGesture, was: oldValue) }
        }
        private var isTiltingGesture: Bool = false {
            didSet { noteGesture(isActive: isTiltingGesture, was: oldValue) }
        }
        private var lastGestureEndMediaTime: CFTimeInterval = -100.0
        private var lastPanMediaTime: CFTimeInterval = -100.0
        private var isUserGestureActive: Bool {
            let base = isPanningGesture
                || isPinchingGesture
                || isRotatingGesture
                || isTiltingGesture
                || activeLegDragIndex != nil
            #if FLIGHTDECK_PERF_TRACE
            return base || isPerfBenchGesture
            #else
            return base
            #endif
        }

        private func terrainElevationMeters(latDeg: Double, lonDeg: Double) -> Double? {
            guard configuredLayers?.terrain3D == true, let mapPtr else { return nil }
            let raw = maplibre_visionos_terrain_elevation(mapPtr, latDeg, lonDeg)
            guard raw.isFinite, raw > -500.0, raw < 9_000.0 else { return nil }
            return Double(raw)
        }

        private func sampleCorridorTerrainProfileIfNeeded(mapPtr: OpaquePointer, nowMedia: CFTimeInterval) {
            guard parent.controller.primaryBody == .earth else { return }
            let rev = parent.controller.routeOverlayRevision
            let needsRefresh = (rev != lastProfileSampleRevision) || (nowMedia - lastProfileSampleMediaTime >= 1.5)
            guard needsRefresh else { return }
            lastProfileSampleRevision = rev
            lastProfileSampleMediaTime = nowMedia

            let coords = parent.controller.alongTrackSampleCoordinates(sampleCount: 48)
            guard coords.count >= 2 else {
                if !parent.controller.verticalProfileTerrainSamples.isEmpty {
                    Task { @MainActor [weak self] in
                        self?.parent.controller.verticalProfileTerrainSamples = []
                    }
                }
                return
            }

            var samples: [VerticalProfileTerrainSample] = []
            samples.reserveCapacity(coords.count)
            for item in coords {
                let elevM = maplibre_visionos_terrain_elevation(mapPtr, item.latitudeDeg, item.longitudeDeg)
                if elevM.isFinite && elevM > -500.0 && elevM < 9_000.0 {
                    samples.append(VerticalProfileTerrainSample(distanceNm: item.distanceNm, elevationFt: Double(elevM) * 3.28084))
                }
            }
            if !samples.isEmpty {
                Task { @MainActor [weak self] in
                    self?.parent.controller.verticalProfileTerrainSamples = samples
                }
            }
        }
        private var lastAirwaysIncludeHigh: Bool = false
        private var lastAirwaysStoreRevision: UInt64 = 0
        private var activeLegDragIndex: Int?
        private var activeLegDragPreview: PadRubberBandPreview?
        private var activeLegDragStartedByLongPress: Bool = false
        private var lastLegDragAirspaceQueryTime: CFTimeInterval = 0
        private var lastLegDragAirspace: SpotAirspace?
        private var lastInspectedAirspaceGeoJson: String = ""
        private var shownSelectedPlace: SelectedMapPlace?

        init(parent: MaplibreMetalView) {
            self.parent = parent
            super.init()
            NotificationCenter.default.addObserver(
                self,
                selector: #selector(handleSimulatedOffLimbPan(_:)),
                name: .flightDeckSimulateOffLimbPan,
                object: nil
            )
        }

        nonisolated deinit {
            geoJsonPipeline.invalidate()
        }

        @objc private func handleSimulatedOffLimbPan(_ note: Notification) {
            let dx = (note.userInfo?["dx"] as? Double) ?? 0.0
            let dy = (note.userInfo?["dy"] as? Double) ?? 0.0
            simulateOffLimbPan(dx: dx, dy: dy)
        }

        func attach(to view: MTKView) {
            view.delegate = self
            hudMonitor = PadHudMonitor(layer: view.layer)
            syncFrameClock(view)
            if let device = view.device {
                hudQueue = device.makeCommandQueue()
                let atlas = parent.controller.glyphAtlas
                Task { [weak self] in
                    let painter = await Task.detached(priority: .userInitiated) {
                        try? PadHudPainter(device: device, atlas: atlas)
                    }.value
                    self?.hudPainter = painter
                    self?.hudUnavailable = painter == nil
                }
            }
            if let (pxW, pxH) = Self.targetDrawableDimensions(for: view) {
                ensureMapConfigured(width: pxW, height: pxH, for: view)
            }

            let pan = UIPanGestureRecognizer(target: self, action: #selector(handleSinglePan(_:)))
            pan.minimumNumberOfTouches = 1
            pan.maximumNumberOfTouches = 1
            pan.allowedScrollTypesMask = []
            pan.delegate = self
            view.addGestureRecognizer(pan)

            let tiltPan = UIPanGestureRecognizer(target: self, action: #selector(handleTwoFingerTilt(_:)))
            tiltPan.minimumNumberOfTouches = 2
            tiltPan.maximumNumberOfTouches = 2
            tiltPan.allowedScrollTypesMask = []
            tiltPan.delegate = self
            view.addGestureRecognizer(tiltPan)

            let trackpadTilt = UIPanGestureRecognizer(target: self, action: #selector(handleTrackpadScrollTilt(_:)))
            trackpadTilt.allowedScrollTypesMask = [.continuous, .discrete]
            trackpadTilt.allowedTouchTypes = []
            trackpadTilt.delegate = self
            view.addGestureRecognizer(trackpadTilt)
            self.trackpadTiltRecognizer = trackpadTilt

            let pinch = UIPinchGestureRecognizer(target: self, action: #selector(handlePinch(_:)))
            pinch.delegate = self
            view.addGestureRecognizer(pinch)

            let rotate = UIRotationGestureRecognizer(target: self, action: #selector(handleRotation(_:)))
            rotate.delegate = self
            view.addGestureRecognizer(rotate)

            let longPress = UILongPressGestureRecognizer(target: self, action: #selector(handleLongPress(_:)))
            longPress.minimumPressDuration = 0.42
            longPress.allowableMovement = 14.0
            longPress.delegate = self
            view.addGestureRecognizer(longPress)

            NotificationCenter.default.addObserver(
                self, selector: #selector(simulateFirstSvsBadgeTap),
                name: .tapFirstSvsBriefingBadge, object: nil
            )
            let tap = UITapGestureRecognizer(target: self, action: #selector(handleSingleTap(_:)))
            tap.numberOfTapsRequired = 1
            tap.cancelsTouchesInView = false
            tap.delegate = self
            view.addGestureRecognizer(tap)
        }

        private func maxInteractiveFps(for view: MTKView?) -> Int {
            let thermalLimit: Int = switch ProcessInfo.processInfo.thermalState {
            case .critical: 30
            case .serious: 40
            case .fair: 60
            default:
                if parent.primaryMode == .svs
                    || ((configuredLayers?.terrain3D == true || parent.layers.terrain3D) && parent.primaryMode == .map) {
                    60
                } else {
                    120
                }
            }
            let raw = view?.window?.screen.maximumFramesPerSecond ?? 60
            return min(max(min(raw, thermalLimit), 30), 120)
        }

        fileprivate func noteInteractiveActivity() {
            lastActiveInteractionMediaTime = CACurrentMediaTime()
            let targetFps = maxInteractiveFps(for: metalView)
            if let metalView, metalView.preferredFramesPerSecond != targetFps {
                metalView.preferredFramesPerSecond = targetFps
            }
        }

        private func noteGestureActivity() {
            #if FLIGHTDECK_PERF_TRACE
            perfGestureEventCount &+= 1
            #endif
            noteInteractiveActivity()
        }

        #if FLIGHTDECK_PERF_TRACE
        func recordUpdateUIViewCall() {
            perfUpdateUIViewCount &+= 1
        }
        #endif

        @objc func simulateFirstSvsBadgeTap() {
            guard parent.primaryMode == .svs,
                  let first = trafficOverlayView?.briefingBadgeHitRects.first else { return }
            parent.onTapBriefingAirport?(first.airport)
        }

        func noteHostStateChanged() {
            let orbToCompare = isCameraMoving ? activeOrbit : parent.orbit
            let changed = !Self.sameCameraPose(lastHostOrbitSnapshot, orbToCompare)
                || lastHostLayersSnapshot != parent.layers
                || lastHostPrimaryModeSnapshot != parent.primaryMode
                || lastHostFollowModeSnapshot != parent.followMode
                || lastHostNorthLockedSnapshot != parent.northLocked
                || lastHostPinnedLegPreview != parent.pinnedLegDropPreview
                || lastHostSelectedPlace != parent.selectedPlace
            if changed {
                lastHostOrbitSnapshot = orbToCompare
                lastHostLayersSnapshot = parent.layers
                lastHostPrimaryModeSnapshot = parent.primaryMode
                lastHostFollowModeSnapshot = parent.followMode
                lastHostNorthLockedSnapshot = parent.northLocked
                lastHostPinnedLegPreview = parent.pinnedLegDropPreview
                lastHostSelectedPlace = parent.selectedPlace
                noteInteractiveActivity()
            }
        }

        #if FLIGHTDECK_PERF_TRACE
        private static func processCpuSeconds() -> Double {
            var ru = rusage()
            guard getrusage(RUSAGE_SELF, &ru) == 0 else { return 0.0 }
            let u = Double(ru.ru_utime.tv_sec) + Double(ru.ru_utime.tv_usec) * 1e-6
            let s = Double(ru.ru_stime.tv_sec) + Double(ru.ru_stime.tv_usec) * 1e-6
            return u + s
        }

        private func logThermalMetricsIfDue(
            nowMedia: CFTimeInterval,
            mapPtr: OpaquePointer,
            needsRedraw: Bool
        ) {
            guard perfTraceEnabled else { return }
            let dt = nowMedia - thermalWindowStartMediaTime
            guard dt >= 2.0 else { return }
            let cpuNow = Self.processCpuSeconds()
            let cpuPct = max(cpuNow - thermalWindowStartCpuSec, 0.0) / max(dt, 0.001) * 100.0
            let fpsMetal = Double(thermalMetalFrames) / dt
            let fpsOverlay = Double(thermalOverlayFrames) / dt
            let fpsStep = Double(thermalStepCalls) / dt
            let fpsTicks = Double(thermalDrawTicks) / dt
            let chartPending = EarthStyleBuilder.nativeSectionalLayerId.withCString { layerCStr in
                maplibre_visionos_chartpack_pending(mapPtr, layerCStr)
            }
            let thermalName: String = switch ProcessInfo.processInfo.thermalState {
            case .nominal: "nominal"
            case .fair: "fair"
            case .serious: "serious"
            case .critical: "critical"
            @unknown default: "unknown"
            }
            NSLog(
                "[FlightDeckThermal] fps_metal=%.1f fps_overlay=%.1f fps_step=%.1f fps_ticks=%.1f cpu_pct=%.1f%% thermal=%@ needs_redraw=%d chartpack_pending=%u mode=%@ follow=%@ terrain3d=%d",
                fpsMetal, fpsOverlay, fpsStep, fpsTicks, cpuPct, thermalName,
                needsRedraw ? 1 : 0, chartPending, parent.primaryMode.rawValue,
                parent.followMode.rawValue, (configuredLayers?.terrain3D == true) ? 1 : 0
            )
            thermalWindowStartMediaTime = nowMedia
            thermalWindowStartCpuSec = cpuNow
            thermalMetalFrames = 0
            thermalOverlayFrames = 0
            thermalStepCalls = 0
            thermalDrawTicks = 0
        }
        #endif

        @objc private func handleSingleTap(_ gr: UITapGestureRecognizer) {
            noteGestureActivity()
            if gr.state == .ended, hasTouchCaughtMap { return }
            // SVS: briefing badges are drawn by the overlay, so hit-test its last frame.
            if gr.state == .ended, parent.primaryMode == .svs, let view = gr.view,
               let airport = trafficOverlayView?.briefingBadge(at: gr.location(in: view)) {
                UIImpactFeedbackGenerator(style: .light).impactOccurred()
                parent.onTapBriefingAirport?(airport)
                return
            }
            guard gr.state == .ended,
                  parent.primaryMode == .map,
                  activeLegDragIndex == nil,
                  let mapPtr,
                  let view = gr.view else {
                return
            }
            let loc = gr.location(in: view)
            if let airport = queryRenderedBriefingBadge(at: loc, mapPtr: mapPtr) {
                UIImpactFeedbackGenerator(style: .light).impactOccurred()
                parent.onTapBriefingAirport?(airport)
                return
            }
            if let hit = queryRenderedAeroSymbol(at: loc, mapPtr: mapPtr) {
                UIImpactFeedbackGenerator(style: .light).impactOccurred()
                parent.onTapNavPoint?(hit)
                return
            }
            if let hsHit = queryRenderedHotspot(at: loc, mapPtr: mapPtr) {
                UIImpactFeedbackGenerator(style: .light).impactOccurred()
                parent.onTapHotspot?(hsHit.icao, hsHit.label, hsHit.csText)
                return
            }

            if parent.layers.aeroNavOverlay {
                var lat = 0.0
                var lon = 0.0
                var elev = 0.0
                if maplibre_visionos_screen_to_ground(
                    mapPtr,
                    Double(loc.x),
                    Double(loc.y),
                    &lat,
                    &lon,
                    &elev
                ), lat.isFinite, lon.isFinite {
                    let metersPerPx = max(
                        156_543.03 * cos(lat * .pi / 180.0) / pow(2.0, min(max(activeOrbit.zoom, 0.5), 16.0)),
                        12.0
                    )
                    let radiusM = min(max(28.0 * metersPerPx, 450.0), 140_000.0)
                    let mask = parent.controller.primaryBody == .earth ? parent.layers.aeroNavCategoryMask : .all
                    if let picked = parent.controller.pickNavPoint(
                        latitudeDeg: lat,
                        longitudeDeg: lon,
                        maxRadiusMeters: radiusM,
                        zoom: activeOrbit.zoom,
                        enabledMask: mask
                    ) {
                        UIImpactFeedbackGenerator(style: .light).impactOccurred()
                        parent.onTapNavPoint?(picked)
                        return
                    }
                }
            }
            if let onTapBlankMap = parent.onTapBlankMap {
                onTapBlankMap()
            } else {
                parent.onCanvasInteraction()
            }
        }

        private func queryRenderedAeroSymbol(at point: CGPoint, mapPtr: OpaquePointer) -> NavigationPoint? {
            let cap = 16_384
            var buf = [CChar](repeating: 0, count: cap)
            let needed = buf.withUnsafeMutableBufferPointer { raw in
                maplibre_visionos_query_symbols(mapPtr, Double(point.x), Double(point.y), raw.baseAddress, cap)
            }
            guard needed > 2, needed <= cap else { return nil }
            let jsonBytes = buf.prefix(needed - 1).map { UInt8(bitPattern: $0) }
            guard let array = try? JSONSerialization.jsonObject(with: Data(jsonBytes)) as? [[String: Any]] else {
                return nil
            }
            for item in array {
                let layer = (item["layer"] as? String) ?? ""
                if layer.hasPrefix("aero-point-"),
                   let props = item["properties"] as? [String: Any],
                   let pt = parent.controller.decodeAeroSymbolHit(properties: props) {
                    return pt
                }
                if let props = item["properties"] as? [String: Any],
                   props["symbol_id"] != nil,
                   let pt = parent.controller.decodeAeroSymbolHit(properties: props) {
                    return pt
                }
            }
            return nil
        }

        /// The airport of a briefing badge under `point`, if any.
        private func queryRenderedBriefingBadge(at point: CGPoint, mapPtr: OpaquePointer) -> String? {
            let cap = 16_384
            var buf = [CChar](repeating: 0, count: cap)
            let needed = buf.withUnsafeMutableBufferPointer { raw in
                maplibre_visionos_query_symbols(mapPtr, Double(point.x), Double(point.y), raw.baseAddress, cap)
            }
            guard needed > 2, needed <= cap else { return nil }
            let jsonBytes = buf.prefix(needed - 1).map { UInt8(bitPattern: $0) }
            guard let array = try? JSONSerialization.jsonObject(with: Data(jsonBytes)) as? [[String: Any]] else {
                return nil
            }
            for item in array where (item["layer"] as? String) == "briefing-airport-badge" {
                if let airport = (item["properties"] as? [String: Any])?["airport"] as? String {
                    return airport
                }
            }
            return nil
        }

        private func queryRenderedHotspot(
            at point: CGPoint,
            mapPtr: OpaquePointer
        ) -> (icao: String, label: String, csText: String)? {
            let cap = 16_384
            var buf = [CChar](repeating: 0, count: cap)
            let needed = buf.withUnsafeMutableBufferPointer { raw in
                maplibre_visionos_query_symbols(mapPtr, Double(point.x), Double(point.y), raw.baseAddress, cap)
            }
            guard needed > 2, needed <= cap else { return nil }
            let jsonBytes = buf.prefix(needed - 1).map { UInt8(bitPattern: $0) }
            guard let array = try? JSONSerialization.jsonObject(with: Data(jsonBytes)) as? [[String: Any]] else {
                return nil
            }
            for item in array {
                let layer = (item["layer"] as? String) ?? ""
                guard layer == EarthStyleBuilder.airportSurfaceHotspotBadgeLayerId
                    || layer == EarthStyleBuilder.airportSurfaceHotspotFillLayerId,
                    let props = item["properties"] as? [String: Any] else {
                    continue
                }
                let icao = (props["icao"] as? String) ?? ""
                let label = (props["name"] as? String) ?? (props["label"] as? String) ?? "HS"
                let csText = (props["cs_text"] as? String) ?? ""
                return (icao, label, csText)
            }
            return nil
        }

        @objc private func handleLongPress(_ gr: UILongPressGestureRecognizer) {
            noteGestureActivity()
            guard parent.primaryMode == .map,
                  let view = gr.view else {
                if gr.state == .cancelled || gr.state == .failed {
                    if activeLegDragStartedByLongPress {
                        activeLegDragIndex = nil
                        activeLegDragPreview = nil
                        activeLegDragStartedByLongPress = false
                        parent.onRouteLegDragChanged?(nil)
                    }
                }
                return
            }
            let loc = gr.location(in: view)

            switch gr.state {
            case .began:
                if parent.layers.flightPlanRoute,
                   parent.controller.flightPlanWaypoints.count >= 2,
                   let hitLegIdx = hitTestRouteLeg(at: loc, in: view) {
                    parent.onCanvasInteraction()
                    activeLegDragIndex = hitLegIdx
                    activeLegDragStartedByLongPress = true
                    hasPanAnchor = false
                    updateLegDragPreview(at: loc, legIndex: hitLegIdx)
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    return
                }
                guard let mapPtr else { return }
                var lat = 0.0
                var lon = 0.0
                var elev = 0.0
                guard maplibre_visionos_screen_to_ground(
                    mapPtr,
                    Double(loc.x),
                    Double(loc.y),
                    &lat,
                    &lon,
                    &elev
                ), lat.isFinite, lon.isFinite else {
                    return
                }
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                parent.onMapLongPress?(lat, lon, elev)

            case .changed:
                guard activeLegDragStartedByLongPress, let legIdx = activeLegDragIndex else { return }
                updateLegDragPreview(at: loc, legIndex: legIdx)

            case .ended:
                guard activeLegDragStartedByLongPress, let legIdx = activeLegDragIndex else { return }
                let finalized = updateLegDragPreview(at: loc, legIndex: legIdx)
                activeLegDragIndex = nil
                activeLegDragPreview = nil
                activeLegDragStartedByLongPress = false
                parent.onRouteLegDragChanged?(nil)
                if let finalized {
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    parent.onRouteLegDrop?(finalized)
                }

            case .cancelled, .failed:
                if activeLegDragStartedByLongPress {
                    activeLegDragIndex = nil
                    activeLegDragPreview = nil
                    activeLegDragStartedByLongPress = false
                    parent.onRouteLegDragChanged?(nil)
                }

            default:
                break
            }
        }

        @objc private func handleTrackpadScrollTilt(_ gr: UIPanGestureRecognizer) {
            noteGestureActivity()
            guard let view = gr.view else { return }
            switch gr.state {
            case .began, .changed:
                isTiltingGesture = true
            default:
                isTiltingGesture = false
            }
            switch parent.primaryMode {
            case .map:
                switch gr.state {
                case .began:
                    parent.onCanvasInteraction()
                    lastTrackpadTiltTranslation = gr.translation(in: view)
                case .changed:
                    let cur = gr.translation(in: view)
                    let dy = Double(cur.y - lastTrackpadTiltTranslation.y)
                    lastTrackpadTiltTranslation = cur
                    let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                    if parent.followMode == .free, let mapPtr {
                        var outPose = MaplibreVisionOSGlobePose()
                        if maplibre_visionos_orbit_globe(mapPtr, 0.0, -dy * 0.24, maxPitch, &outPose) {
                            applyGlobePose(outPose, forceZeroBearing: parent.northLocked)
                        }
                    } else {
                        mutateActiveOrbit { orb in
                            orb.pitchDeg = min(max(orb.pitchDeg - dy * 0.24, 0.0), maxPitch)
                            orb.globePose = nil
                        }
                        syncLiveOrbitToBinding(force: !isUserGestureActive, nowMedia: CACurrentMediaTime())
                    }
                default:
                    break
                }
            case .svs:
                switch gr.state {
                case .began:
                    parent.onCanvasInteraction()
                    isSvsLookGestureActive = true
                    liveSvsLookOffset.captureDisplayed(
                        yawDeg: svsLookSpring.yawDeg,
                        pitchDeg: svsLookSpring.pitchDeg,
                        chaseDistanceMeters: svsLookSpring.chaseDistanceMeters
                    )
                    liveSvsLookOffset.beginLook()
                    lastTrackpadTiltTranslation = gr.translation(in: view)
                case .changed:
                    let cur = gr.translation(in: view)
                    let dy = Double(cur.y - lastTrackpadTiltTranslation.y)
                    lastTrackpadTiltTranslation = cur
                    liveSvsLookOffset.dragLook(dx: 0, dy: dy)
                case .ended, .cancelled, .failed:
                    isSvsLookGestureActive = false
                    liveSvsLookOffset.endLook(
                        temporary: parent.svsSubMode == .fpv && parent.showHudOverlay,
                        cancelled: gr.state != .ended
                    )
                    lastSyncedParentSvsLook = liveSvsLookOffset
                    parent.svsLookOffset = liveSvsLookOffset
                default:
                    break
                }
            }
        }

        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            if gestureRecognizer === trackpadTiltRecognizer {
                return false
            }
            return true
        }

        func gestureRecognizer(
            _ gestureRecognizer: UIGestureRecognizer,
            shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
        ) -> Bool {
            let aMulti = gestureRecognizer is UIPinchGestureRecognizer || gestureRecognizer is UIRotationGestureRecognizer
            let bMulti = otherGestureRecognizer is UIPinchGestureRecognizer || otherGestureRecognizer is UIRotationGestureRecognizer
            return aMulti && bMulti
        }

        // MARK: - 1:1 Ground-Anchor Finger Pan (`Map`) & Camera Look/Orbit (`SVS`)

        @objc private func handleSinglePan(_ gr: UIPanGestureRecognizer) {
            noteGestureActivity()
            guard let view = gr.view else { return }
            let loc = gr.location(in: view)
            switch gr.state {
            case .began, .changed:
                isPanningGesture = true
                lastPanMediaTime = CACurrentMediaTime()
            case .ended:
                startCoast(from: gr, in: view)
                isPanningGesture = false
            default:
                isPanningGesture = false
            }

            if parent.primaryMode == .svs {
                switch gr.state {
                case .began:
                    parent.onCanvasInteraction()
                    isSvsLookGestureActive = true
                    liveSvsLookOffset.captureDisplayed(
                        yawDeg: svsLookSpring.yawDeg,
                        pitchDeg: svsLookSpring.pitchDeg,
                        chaseDistanceMeters: svsLookSpring.chaseDistanceMeters
                    )
                    liveSvsLookOffset.beginLook()
                    lastPanLocation = loc
                case .changed:
                    let dx = Double(loc.x - lastPanLocation.x)
                    let dy = Double(loc.y - lastPanLocation.y)
                    lastPanLocation = loc
                    liveSvsLookOffset.dragLook(dx: dx, dy: dy)
                case .ended, .cancelled, .failed:
                    isSvsLookGestureActive = false
                    liveSvsLookOffset.endLook(
                        temporary: parent.svsSubMode == .fpv && parent.showHudOverlay,
                        cancelled: gr.state != .ended
                    )
                    lastSyncedParentSvsLook = liveSvsLookOffset
                    parent.svsLookOffset = liveSvsLookOffset
                default:
                    break
                }
                return
            }

            switch gr.state {
            case .began:
                if activeLegDragStartedByLongPress {
                    return
                }
                let tr = gr.translation(in: view)
                let startLoc = CGPoint(x: loc.x - tr.x, y: loc.y - tr.y)
                if parent.layers.flightPlanRoute,
                   parent.controller.flightPlanWaypoints.count >= 2,
                   let hitLegIdx = hitTestRouteLeg(at: startLoc, in: view) ?? hitTestRouteLeg(at: loc, in: view) {
                    parent.onCanvasInteraction()
                    activeLegDragIndex = hitLegIdx
                    activeLegDragStartedByLongPress = false
                    hasPanAnchor = false
                    updateLegDragPreview(at: loc, legIndex: hitLegIdx)
                    let generator = UIImpactFeedbackGenerator(style: .light)
                    generator.impactOccurred()
                    return
                }
                parent.onCanvasInteraction()
                if parent.followMode == .northUp, !parent.northLocked, PadMapCamera.isNorth(activeOrbit.bearingDeg) {
                    parent.northLocked = true
                }
                if parent.followMode != .free {
                    parent.followMode = .free
                }
                lastPanLocation = loc

                if let mapPtr {
                    var lat = 0.0
                    var lon = 0.0
                    var elev = 0.0
                    hasPanAnchor = maplibre_visionos_screen_to_ground(
                        mapPtr,
                        Double(loc.x),
                        Double(loc.y),
                        &lat,
                        &lon,
                        &elev
                    )
                    panStartedOnGlobe = hasPanAnchor
                    panAnchorLat = lat
                    panAnchorLon = lon
                    panAnchorElevM = elev
                } else {
                    hasPanAnchor = false
                    panStartedOnGlobe = false
                }

            case .changed:
                if activeLegDragStartedByLongPress {
                    return
                }
                if let legIdx = activeLegDragIndex {
                    updateLegDragPreview(at: loc, legIndex: legIdx)
                    return
                }
                guard let mapPtr else { return }
                var outPose = MaplibreVisionOSGlobePose()
                var outAnchorHeld = false
                if maplibre_visionos_pan_globe(
                    mapPtr,
                    hasPanAnchor,
                    panAnchorLat,
                    panAnchorLon,
                    panAnchorElevM,
                    Double(lastPanLocation.x),
                    Double(lastPanLocation.y),
                    Double(loc.x),
                    Double(loc.y),
                    parent.northLocked,
                    panStartedOnGlobe,
                    &outPose,
                    &outAnchorHeld
                ) {
                    applyGlobePose(outPose, forceZeroBearing: parent.northLocked)
                    hasPanAnchor = outAnchorHeld
                } else {
                    hasPanAnchor = false
                }
                lastPanLocation = loc

            case .ended:
                hasPanAnchor = false
                panStartedOnGlobe = false
                if activeLegDragStartedByLongPress {
                    return
                }
                if let legIdx = activeLegDragIndex {
                    let finalized = updateLegDragPreview(at: loc, legIndex: legIdx)
                    activeLegDragIndex = nil
                    activeLegDragPreview = nil
                    parent.onRouteLegDragChanged?(nil)
                    if let finalized {
                        UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                        parent.onRouteLegDrop?(finalized)
                    }
                }

            default:
                hasPanAnchor = false
                panStartedOnGlobe = false
                if !activeLegDragStartedByLongPress {
                    activeLegDragIndex = nil
                    activeLegDragPreview = nil
                    parent.onRouteLegDragChanged?(nil)
                }
            }
        }

        private func hitTestRouteLeg(at point: CGPoint, in view: UIView) -> Int? {
            let wps = parent.controller.flightPlanWaypoints
            guard wps.count >= 2 else { return nil }
            let effOrbit = lastRenderedOrbit ?? activeOrbit
            let clampedPitch = min(max(effOrbit.pitchDeg, 0.0), OrbitCameraState.steepestPitch(forEquatorialZoom: effOrbit.equatorialZoom))
            let bodyRadiusM = max(parent.controller.bodyParameters.renderRadiusMeters, 1_000.0)
            let projector = GlobeOrbitProjector(
                viewport: view.bounds.size,
                centerLatDeg: effOrbit.latitude,
                centerLonDeg: effOrbit.longitude,
                zoom: effOrbit.zoom,
                pitchDeg: clampedPitch,
                bearingDeg: parent.northLocked ? 0.0 : effOrbit.bearingDeg,
                centerElevationM: max(effOrbit.centerElevationMeters, 0.0),
                bodyRadiusM: bodyRadiusM,
                globePose: effOrbit.globePose,
                middleOffset: cameraMotion.cover.middleOffset
            )
            let groundRefM = max(effOrbit.centerElevationMeters, 0.0)
            let hitRect = view.bounds.insetBy(dx: -40.0, dy: -40.0)
            let endpointExclusionPt: CGFloat = 22.0
            var bestIdx: Int?
            var bestDist: CGFloat = 34.0

            for idx in 0..<(wps.count - 1) {
                let a = wps[idx]
                let b = wps[idx + 1]
                let startElev = terrainElevationMeters(latDeg: a.latitudeDeg, lonDeg: a.longitudeDeg) ?? groundRefM
                let endElev = terrainElevationMeters(latDeg: b.latitudeDeg, lonDeg: b.longitudeDeg) ?? groundRefM
                if let pA = projector.project(latDeg: a.latitudeDeg, lonDeg: a.longitudeDeg, elevationM: startElev, margin: -120.0),
                   hypot(point.x - pA.x, point.y - pA.y) < endpointExclusionPt {
                    continue
                }
                if let pB = projector.project(latDeg: b.latitudeDeg, lonDeg: b.longitudeDeg, elevationM: endElev, margin: -120.0),
                   hypot(point.x - pB.x, point.y - pB.y) < endpointExclusionPt {
                    continue
                }

                let samples = RouteLegMetrics.greatCircleSamples(
                    fromLatDeg: a.latitudeDeg,
                    fromLonDeg: a.longitudeDeg,
                    toLatDeg: b.latitudeDeg,
                    toLonDeg: b.longitudeDeg,
                    radiusMeters: bodyRadiusM,
                    stepNauticalMiles: 15.0,
                    minSteps: 12,
                    maxSteps: 128
                )
                var prevScreen: CGPoint?
                for (stepIdx, sample) in samples.enumerated() {
                    let elevM: Double = if stepIdx == 0 {
                        startElev
                    } else if stepIdx == samples.count - 1 {
                        endElev
                    } else {
                        terrainElevationMeters(latDeg: sample.latDeg, lonDeg: sample.lonDeg) ?? groundRefM
                    }
                    let curScreen = projector.project(
                        latDeg: sample.latDeg,
                        lonDeg: sample.lonDeg,
                        elevationM: elevM,
                        margin: -100_000.0
                    )
                    if let raw0 = prevScreen, let raw1 = curScreen,
                       let (p0, p1) = GlobeOrbitProjector.clipSegment(raw0, raw1, to: hitRect) {
                        let vx = p1.x - p0.x
                        let vy = p1.y - p0.y
                        let lenSq = vx * vx + vy * vy
                        let localT = lenSq >= 1e-3
                            ? max(0.0, min(1.0, ((point.x - p0.x) * vx + (point.y - p0.y) * vy) / lenSq))
                            : 0.0
                        let proj = CGPoint(x: p0.x + localT * vx, y: p0.y + localT * vy)
                        let dist = hypot(point.x - proj.x, point.y - proj.y)
                        if dist < bestDist {
                            bestDist = dist
                            bestIdx = idx
                        }
                    }
                    prevScreen = curScreen
                }
            }
            return bestIdx
        }

        @discardableResult
        private func updateLegDragPreview(at loc: CGPoint, legIndex: Int) -> PadRubberBandPreview? {
            let wps = parent.controller.flightPlanWaypoints
            guard let mapPtr, legIndex >= 0, legIndex + 1 < wps.count else {
                activeLegDragPreview = nil
                return nil
            }
            var lat = 0.0
            var lon = 0.0
            var elev = 0.0
            guard maplibre_visionos_screen_to_ground(
                mapPtr,
                Double(loc.x),
                Double(loc.y),
                &lat,
                &lon,
                &elev
            ), lat.isFinite, lon.isFinite else {
                return activeLegDragPreview
            }
            let fromWp = wps[legIndex]
            let toWp = wps[legIndex + 1]
            let preview = PadRubberBandPreview(
                legIndex: legIndex,
                fromWaypointId: fromWp.id,
                toWaypointId: toWp.id,
                routeRevision: parent.controller.routeRevision,
                fromIdent: fromWp.ident,
                fromLatDeg: fromWp.latitudeDeg,
                fromLonDeg: fromWp.longitudeDeg,
                toIdent: toWp.ident,
                toLatDeg: toWp.latitudeDeg,
                toLonDeg: toWp.longitudeDeg,
                dragLatDeg: lat,
                dragLonDeg: lon,
                dragElevationM: elev
            )
            activeLegDragPreview = preview
            let rMeters = max(parent.controller.bodyParameters.renderRadiusMeters, 1_000.0)
            let directNm = RouteLegMetrics.between(
                lat1Deg: fromWp.latitudeDeg, lon1Deg: fromWp.longitudeDeg,
                lat2Deg: toWp.latitudeDeg, lon2Deg: toWp.longitudeDeg,
                radiusMeters: rMeters
            ).distanceNauticalMiles
            let viaNm = RouteLegMetrics.between(
                lat1Deg: fromWp.latitudeDeg, lon1Deg: fromWp.longitudeDeg,
                lat2Deg: lat, lon2Deg: lon,
                radiusMeters: rMeters
            ).distanceNauticalMiles + RouteLegMetrics.between(
                lat1Deg: lat, lon1Deg: lon,
                lat2Deg: toWp.latitudeDeg, lon2Deg: toWp.longitudeDeg,
                radiusMeters: rMeters
            ).distanceNauticalMiles
            let nowMedia = CACurrentMediaTime()
            if (nowMedia - lastLegDragAirspaceQueryTime) >= 0.10 {
                lastLegDragAirspaceQueryTime = nowMedia
                lastLegDragAirspace = parent.controller.spotAirspace(latitudeDeg: lat, longitudeDeg: lon)
            }
            let hudScreenPt = metalView.map { hostPoint(from: loc, in: $0) } ?? loc
            parent.onRouteLegDragChanged?(
                RouteLegDragHudState(
                    screenPoint: hudScreenPt,
                    fromIdent: fromWp.ident,
                    toIdent: toWp.ident,
                    deltaNm: viaNm - directNm,
                    airspace: lastLegDragAirspace
                )
            )
            return preview
        }

        private func simulateOffLimbPan(dx: Double, dy: Double) {
            guard let mapPtr else { return }
            parent.followMode = .free
            let start = CGPoint(x: 56.0, y: 240.0)
            let steps = 20
            var prev = start
            for step in 1...steps {
                let frac = Double(step) / Double(steps)
                let cur = CGPoint(x: start.x + dx * frac, y: start.y + dy * frac)
                var outPose = MaplibreVisionOSGlobePose()
                var outAnchorHeld = false
                if maplibre_visionos_pan_globe(
                    mapPtr,
                    false,
                    0.0,
                    0.0,
                    0.0,
                    Double(prev.x),
                    Double(prev.y),
                    Double(cur.x),
                    Double(cur.y),
                    parent.northLocked,
                    false,
                    &outPose,
                    &outAnchorHeld
                ) {
                    applyGlobePose(outPose, forceZeroBearing: parent.northLocked)
                }
                prev = cur
            }
        }

        // MARK: - Anchor-Aware Pinch Zoom + Two-Finger Tilt & Rotate

        @objc private func handlePinch(_ gr: UIPinchGestureRecognizer) {
            noteGestureActivity()
            guard let view = gr.view else { return }
            let mid = gr.location(in: view)
            switch gr.state {
            case .began, .changed:
                isPinchingGesture = true
            default:
                if isPinchingGesture, !isRotatingGesture { startSpin(from: gr, in: view) }
                isPinchingGesture = false
            }

            if parent.primaryMode == .svs {
                switch gr.state {
                case .began:
                    parent.onCanvasInteraction()
                    isSvsLookGestureActive = true
                    liveSvsLookOffset.captureDisplayed(
                        yawDeg: svsLookSpring.yawDeg,
                        pitchDeg: svsLookSpring.pitchDeg,
                        chaseDistanceMeters: svsLookSpring.chaseDistanceMeters
                    )
                    pinchStartChaseDistance = liveSvsLookOffset.chaseDistanceMeters
                case .changed:
                    guard parent.svsSubMode == .chase else { return }
                    let scale = max(Double(gr.scale), 0.1)
                    liveSvsLookOffset.chaseDistanceMeters = min(
                        max(pinchStartChaseDistance / scale, 80.0),
                        900.0
                    )
                case .ended, .cancelled, .failed:
                    isSvsLookGestureActive = false
                    lastSyncedParentSvsLook = liveSvsLookOffset
                    parent.svsLookOffset = liveSvsLookOffset
                default:
                    break
                }
                return
            }

            switch gr.state {
            case .began:
                parent.onCanvasInteraction()
                pinchStartZoom = activeOrbit.zoom
                lastPinchScale = 1.0
                hasPinchAnchor = false

            case .changed:
                // Without the second finger there is no middle between them any more.
                guard gr.numberOfTouches > 1 else { return }
                pinchMiddle = mid
                pinchSpeed.noteZoom(scale: gr.scale, velocity: gr.velocity, at: CACurrentMediaTime())
                let stepScale = max(Double(gr.scale) / max(Double(lastPinchScale), 1e-4), 0.05)
                lastPinchScale = gr.scale
                if parent.followMode == .free, let mapPtr {
                    let estEqZoom = activeOrbit.equatorialZoom + log2(stepScale)
                    let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: estEqZoom)
                    var outPose = MaplibreVisionOSGlobePose()
                    if maplibre_visionos_zoom_globe(
                        mapPtr,
                        Double(mid.x),
                        Double(mid.y),
                        stepScale,
                        0.5,
                        18.0,
                        maxPitch,
                        parent.northLocked,
                        &outPose
                    ) {
                        applyGlobePose(outPose, forceZeroBearing: parent.northLocked)
                    }
                } else {
                    mutateActiveOrbit { orb in
                        let nextZoom = min(max(orb.zoom + log2(stepScale), 0.5), 18.0)
                        let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: nextZoom)
                        orb.zoom = nextZoom
                        orb.pitchDeg = min(orb.pitchDeg, maxPitch)
                        orb.globePose = nil
                    }
                    syncLiveOrbitToBinding(force: !isUserGestureActive, nowMedia: CACurrentMediaTime())
                }

            default:
                hasPinchAnchor = false
            }
        }

        @objc private func handleTwoFingerTilt(_ gr: UIPanGestureRecognizer) {
            noteGestureActivity()
            guard let view = gr.view else { return }
            switch gr.state {
            case .began, .changed:
                isTiltingGesture = true
            default:
                isTiltingGesture = false
            }
            guard parent.primaryMode == .map else { return }
            switch gr.state {
            case .began:
                parent.onCanvasInteraction()
                lastTiltTranslation = gr.translation(in: view)
            case .changed:
                let cur = gr.translation(in: view)
                let dy = Double(cur.y - lastTiltTranslation.y)
                lastTiltTranslation = cur
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                if parent.followMode == .free, let mapPtr {
                    var outPose = MaplibreVisionOSGlobePose()
                    if maplibre_visionos_orbit_globe(mapPtr, 0.0, -dy * 0.24, maxPitch, &outPose) {
                        applyGlobePose(outPose, forceZeroBearing: parent.northLocked)
                    }
                } else {
                    mutateActiveOrbit { orb in
                        orb.pitchDeg = min(max(orb.pitchDeg - dy * 0.24, 0.0), maxPitch)
                        orb.globePose = nil
                    }
                    syncLiveOrbitToBinding(force: !isUserGestureActive, nowMedia: CACurrentMediaTime())
                }
            case .ended, .cancelled:
                if parent.primaryMode == .map,
                   activeOrbit.pitchDeg > 0.2,
                   activeOrbit.pitchDeg < MapButtons.leastLeanDeg {
                    parent.camera.move(to: PadMapCameraMove(pitchDeg: 0))
                }
            default:
                break
            }
        }

        @objc private func handleRotation(_ gr: UIRotationGestureRecognizer) {
            noteGestureActivity()
            guard let view = gr.view else { return }
            switch gr.state {
            case .began, .changed:
                isRotatingGesture = (parent.primaryMode == .map)
            default:
                if isRotatingGesture, !isPinchingGesture { startSpin(from: gr, in: view) }
                isRotatingGesture = false
            }
            guard parent.primaryMode == .map else { return }
            switch gr.state {
            case .began:
                parent.onCanvasInteraction()
                lastRotationRad = 0.0
                northSnapDeg = parent.northLocked || PadMapCamera.isNorth(activeOrbit.bearingDeg) ? 8 : 6.5
                rotationUnlockedDeadzone = !parent.northLocked && parent.followMode == .free
                hapticDetent.prepare()
            case .changed:
                if !rotationUnlockedDeadzone {
                    // Require ~5.2° twist to break North-Up lock so two-finger pinch never rotates accidentally.
                    guard abs(gr.rotation) > 0.09 else { return }
                    rotationUnlockedDeadzone = true
                    if parent.northLocked {
                        parent.northLocked = false
                    }
                    if parent.followMode != .free {
                        parent.followMode = .free
                    }
                    lastRotationRad = gr.rotation
                    return
                }
                guard gr.numberOfTouches > 1 else { return }
                pinchSpeed.noteTurn(velocity: gr.velocity, at: CACurrentMediaTime())
                let deltaDeg = -Double(gr.rotation - lastRotationRad) * 180.0 / .pi
                lastRotationRad = gr.rotation
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                if let mapPtr {
                    var outPose = MaplibreVisionOSGlobePose()
                    if maplibre_visionos_orbit_globe(mapPtr, deltaDeg, 0.0, maxPitch, &outPose) {
                        applyGlobePose(outPose, forceZeroBearing: false)
                    }
                } else {
                    mutateActiveOrbit { orb in
                        orb.bearingDeg = Self.normalizeDegrees(orb.bearingDeg + deltaDeg)
                        orb.globePose = nil
                    }
                    syncLiveOrbitToBinding(force: !isUserGestureActive, nowMedia: CACurrentMediaTime())
                }
            default:
                break
            }
        }

        private static func normalizeDegrees(_ raw: Double) -> Double {
            var v = raw.truncatingRemainder(dividingBy: 360.0)
            if v < 0.0 { v += 360.0 }
            return v
        }

        /// Converts a point in `sourceView` (`metalView`) coordinates into the outer SwiftUI
        /// `PadMapHostView` coordinate space so popovers and drag HUDs align accurately even when
        /// the inner `MTKView` is centered with overscan padding.
        private func hostPoint(from point: CGPoint, in sourceView: UIView) -> CGPoint {
            guard let hostView else { return point }
            return sourceView.convert(point, to: hostView)
        }

        func handleCanvasResize(
            in hostView: PadMapHostView,
            metalView view: PadSyncResizeMTKView,
            isSettleOrInitial: Bool
        ) {
            guard !isPerformingSyncDraw else { return }
            guard let (targetW, targetH) = Self.targetDrawableDimensions(for: view) else { return }
            isPerformingSyncDraw = true
            defer { isPerformingSyncDraw = false }

            let nowMedia = CACurrentMediaTime()
            if !isSettleOrInitial || mapPtr != nil {
                lastResizeMediaTime = nowMedia
            }
            noteInteractiveActivity()
            // The first frame back in the foreground takes the size the canvas has by then.
            guard PadMapGpuAccess.isAllowed else { return }

            CATransaction.begin()
            CATransaction.setDisableActions(true)
            Self.syncBackingScaleAndDrawable(width: targetW, height: targetH, for: view)
            if let metalLayer = view.layer as? CAMetalLayer {
                metalLayer.contentsGravity = .center
                PadSyncResizeMTKView.removeBoundsAnimations(from: metalLayer)
                if !metalLayer.presentsWithTransaction {
                    metalLayer.presentsWithTransaction = true
                }
            }
            CATransaction.commit()

            trafficOverlayView?.setLiveResizing(true)
            ensureMapConfigured(width: targetW, height: targetH, for: view)
            guard mapPtr != nil, view.device != nil else { return }
            lastSyncDrawMediaTime = CACurrentMediaTime()
            view.draw()
        }

        func handleVisibleBoundsChange(in hostView: PadMapHostView, metalView view: PadSyncResizeMTKView) {
            lastResizeMediaTime = CACurrentMediaTime()
            if parent.primaryMode == .svs {
                // Keep SVS conformal FOV locked to `hostView.bounds.height` while overscanned
                // and ensure `presentsWithTransaction` is active before the settle commit.
                if let metalLayer = view.layer as? CAMetalLayer, !metalLayer.presentsWithTransaction {
                    CATransaction.begin()
                    CATransaction.setDisableActions(true)
                    metalLayer.presentsWithTransaction = true
                    CATransaction.commit()
                }
                noteInteractiveActivity()
            }
        }

        // Drive the entire SVS canvas from one display link to obtain its target timestamp.
        // In map mode MTKView continues to own the adaptive refresh clock.
        func syncFrameClock(_ view: MTKView) {
            hudMonitor?.setVisible(hudVisible)
            let svs = parent.primaryMode == .svs
            guard svs != (svsClock != nil) else { return }
            view.isPaused = svs
            if svs {
                let link = CADisplayLink(target: self, selector: #selector(drawSvs(_:)))
                link.preferredFramesPerSecond = maxInteractiveFps(for: view)
                link.add(to: .main, forMode: .common)
                svsClock = link
            } else {
                stopClock()
            }
        }

        func stopClock() {
            svsClock?.invalidate()
            svsClock = nil
            hudMonitor?.setVisible(false)
        }

        @objc private func drawSvs(_ link: CADisplayLink) {
            guard let view = metalView, view.window != nil else { return }
            let rate = maxInteractiveFps(for: view)
            if link.preferredFramesPerSecond != rate { link.preferredFramesPerSecond = rate }
            targetTime = link.targetTimestamp
            view.draw()
            targetTime = nil
        }

        private func encodeHud(
            _ frame: FlightDeckFrame?, in view: MTKView, texture: MTLTexture,
            command: MTLCommandBuffer
        ) -> Bool {
            guard hudVisible, let hudMonitor else { return true }
            guard let hudPainter else {
                if hudUnavailable { hudMonitor.failed() }
                return false
            }
            let visible = hostView?.bounds.size ?? view.bounds.size
            let ratio = CGFloat(texture.height) / max(view.bounds.height, 1)
            let room = CGSize(
                width: parent.hudWidth,
                height: max(visible.height - 2 * max(visible.height * 0.10, 24), 1)
            )
            let fov = HudRegistration.fieldOfViewRad(
                fittedInto: room, over: visible, viewFieldOfViewRad: 62 * .pi / 180
            )
            let scene = frame.flatMap {
                parent.controller.padHudFrame(generation: $0.generation, fieldOfView: Float(fov))
            }
            return hudMonitor.draw(
                scene, painter: hudPainter, into: texture, command: command,
                room: CGSize(width: room.width * ratio, height: room.height * ratio), clear: false
            )
        }

        private func hudOnly(_ frame: FlightDeckFrame?, in view: MTKView) {
            guard hudVisible else { return }
            // A single unavailable drawable or command buffer earns no health
            // credit. The independent watchdog detects sustained starvation.
            guard let drawable = view.currentDrawable, let command = hudQueue?.makeCommandBuffer() else { return }
            // A drawable may still contain an earlier flight picture. Always initialize
            // it, including during pipeline startup and producer or validation faults.
            let background = MTLRenderPassDescriptor()
            background.colorAttachments[0].texture = drawable.texture
            background.colorAttachments[0].loadAction = .clear
            background.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 1)
            background.colorAttachments[0].storeAction = .store
            guard let encoder = command.makeRenderCommandEncoder(descriptor: background) else {
                hudMonitor?.failed()
                return
            }
            encoder.endEncoding()
            (view.layer as? CAMetalLayer)?.presentsWithTransaction = false
            guard encodeHud(frame, in: view, texture: drawable.texture, command: command) else { return }
            command.present(drawable)
            command.commit()
        }

        // MARK: - Adaptive 60 Hz -> Idle Metal & Overlay Render Loop

        func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

        func draw(in view: MTKView) {
            guard PadMapGpuAccess.isAllowed else { return }
            let nowMedia = CACurrentMediaTime()
            // Coalesce `CADisplayLink` ticks with synchronous `layoutSubviews()` draws in the same
            // VSync so we never double-render or exhaust `CAMetalLayer`'s 3-drawable swapchain.
            if !isPerformingSyncDraw {
                let minFrameInterval = 0.75 / Double(max(view.preferredFramesPerSecond, 60))
                if (nowMedia - lastSyncDrawMediaTime) < minFrameInterval {
                    return
                }
            }
            guard let (targetW, targetH) = Self.targetDrawableDimensions(for: view) else {
                return
            }
            #if FLIGHTDECK_PERF_TRACE
            thermalDrawTicks += 1
            let drawSignpostId = OSSignpostID(log: Self.perfSignpostLog)
            if perfTraceEnabled {
                os_signpost(.begin, log: Self.perfSignpostLog, name: "draw_in", signpostID: drawSignpostId)
            }
            let frameIntervalNs: UInt64 = perfLastDrawStartMedia > 0.0
                ? UInt64(max((nowMedia - perfLastDrawStartMedia) * 1_000_000_000.0, 0.0))
                : 0
            perfLastDrawStartMedia = nowMedia
            let frameUpdateUIViewCount = perfUpdateUIViewCount
            let frameGestureEvents = perfGestureEventCount
            perfUpdateUIViewCount = 0
            perfGestureEventCount = 0
            perfLastSyncRunwaysNs = 0
            perfLastSyncAeroNavNs = 0
            perfLastSyncAirwaysNs = 0
            var perfEnsureNs: UInt64 = 0
            var perfStepNs: UInt64 = 0
            var perfRenderNs: UInt64 = 0
            var perfBlitNs: UInt64 = 0
            var perfPresentWaitNs: UInt64 = 0
            var perfOverlayNs: UInt64 = 0
            #endif

            if Self.syncBackingScaleAndDrawable(width: targetW, height: targetH, for: view) {
                lastResizeMediaTime = nowMedia
                noteInteractiveActivity()
            }
            #if FLIGHTDECK_PERF_TRACE
            let tEnsureStart = CACurrentMediaTime()
            ensureMapConfigured(width: targetW, height: targetH, for: view)
            perfEnsureNs = UInt64(max((CACurrentMediaTime() - tEnsureStart) * 1_000_000_000.0, 0.0))
            #else
            ensureMapConfigured(width: targetW, height: targetH, for: view)
            #endif

            let nowMs = UInt64(max(nowMedia * 1000.0, 0))
            if let existingMap = mapPtr {
                #if FLIGHTDECK_PERF_TRACE
                stepPerfBenchIfNeeded(nowMedia: nowMedia, view: view, mapPtr: existingMap)
                #endif
            }
            if nowMedia - lastViewportRefSyncMediaTime >= 0.6 {
                lastViewportRefSyncMediaTime = nowMedia
                let curOrb = activeOrbit
                let spanNm = Double(InternetAdsbPoller.radiusNm(forZoom: curOrb.zoom))
                parent.controller.updateMapViewport(
                    latDeg: curOrb.latitude,
                    lonDeg: curOrb.longitude,
                    spanNm: spanNm,
                    zoom: curOrb.zoom
                )
            }

            if let scene = view.window?.windowScene {
                parent.controller.updateSensorGeometry(
                    scene, opening: parent.primaryMode == .svs && lastSvsPrimaryMode != .svs
                )
            }
            let presentationMs = UInt64(max(targetTime ?? nowMedia, nowMedia) * 1000)
            if parent.primaryMode != lastSvsPrimaryMode || parent.svsSubMode != lastSvsSubMode {
                lastSvsPrimaryMode = parent.primaryMode
                lastSvsSubMode = parent.svsSubMode
                liveSvsLookOffset = parent.svsLookOffset
                lastSyncedParentSvsLook = parent.svsLookOffset
                svsLookSpring.snap(to: liveSvsLookOffset)
            } else if !isSvsLookGestureActive && parent.svsLookOffset != lastSyncedParentSvsLook {
                liveSvsLookOffset = parent.svsLookOffset
                lastSyncedParentSvsLook = parent.svsLookOffset
            }
            let springDt = lastSvsSpringMediaTime > 0.0
                ? min(max(nowMedia - lastSvsSpringMediaTime, 0.0), 0.05)
                : (1.0 / 60.0)
            lastSvsSpringMediaTime = nowMedia
            let renderedSvsLookOffset = svsLookSpring.step(
                dt: springDt,
                target: liveSvsLookOffset,
                isDragging: isSvsLookGestureActive
            )
            let fpvOffsetActive = (parent.primaryMode == .svs && parent.svsSubMode == .fpv)
            parent.controller.setFpvLookOffset(
                active: fpvOffsetActive,
                yawDeg: renderedSvsLookOffset.yawDeg,
                pitchDeg: renderedSvsLookOffset.pitchDeg
            )
            let liveMoving = parent.controller.isLiveTelemetryActive
            let stepInterval: CFTimeInterval
            if parent.primaryMode == .svs || parent.followMode != .free || liveMoving || parent.controller.isPreviewingTrack {
                stepInterval = 0.0
            } else {
                stepInterval = 1.0
            }
            let frame: FlightDeckFrame?
            if parent.controller.liveRenderFrame == nil || (nowMedia - lastStepFrameMediaTime) >= stepInterval {
                lastStepFrameMediaTime = nowMedia
                #if FLIGHTDECK_PERF_TRACE
                thermalStepCalls += 1
                let tStepStart = CACurrentMediaTime()
                frame = parent.controller.stepPadFrame(nowMs: nowMs, presentationMs: presentationMs)
                perfStepNs = UInt64(max((CACurrentMediaTime() - tStepStart) * 1_000_000_000.0, 0.0))
                #else
                frame = parent.controller.stepPadFrame(nowMs: nowMs, presentationMs: presentationMs)
                #endif
            } else {
                frame = parent.controller.liveRenderFrame ?? parent.controller.latestFrame
            }

            guard let mapPtr else {
                parent.controller.setCameraViewPose(active: false)
                hudOnly(frame, in: view)
                return
            }
            syncAvailableMemoryIfNeeded(mapPtr: mapPtr, nowMedia: nowMedia)

            let svsTerrainActiveNow = isSvsTerrainActive(layers: configuredLayers ?? parent.layers)
            let hasAero = !svsTerrainActiveNow
                && parent.controller.celestialBody.isEarthWgs84
                && EarthStyleBuilder.hasValidAeroChart(
                    config: parent.layers,
                    resolvedPacks: cachedPackSet,
                    drapedSectionalManifestUrl: configuredSheets?.drapedUrl,
                    hasNativeSectional: !cachedInstalledSectionalPaths.isEmpty && (configuredLayers?.terrain3D != true)
                )
            let skyConfigChanged = (lastSkyTerminatorState != parent.layers.solarTerminator)
                || (lastSkyHasAeroChart != hasAero)
                || (lastSkyPrimaryMode != parent.primaryMode)
            let skySyncInterval: CFTimeInterval = (parent.primaryMode == .svs || parent.layers.solarTerminator || !parent.controller.celestialBody.isEarthWgs84)
                ? 5.0
                : 15.0
            var skyChangedThisTick = false
            if nowMedia - lastSkySyncMediaTime >= skySyncInterval || needsInitialStarUpload || skyConfigChanged {
                let skyOrStarsUpdated = syncCelestialSkyAndStarfield(mapPtr: mapPtr, hasAero: hasAero)
                skyChangedThisTick = skyConfigChanged || skyOrStarsUpdated
                lastSkySyncMediaTime = nowMedia
                lastSkyTerminatorState = parent.layers.solarTerminator
                lastSkyHasAeroChart = hasAero
                lastSkyPrimaryMode = parent.primaryMode
            }

            let elapsedSec = max(nowMedia - startMediaTime, 0.0)
            var orbitToRender: OrbitCameraState?
            var clampedPitchRendered: Double = 0.0
            var svsRenderedCamera: SvsRenderedCamera?
            var activeFrame = frame

            var mapNeedsRender = false
            let activeLayers = configuredLayers ?? parent.layers
            let svsOwnDemM: Double? = {
                guard parent.primaryMode == .svs,
                      parent.controller.celestialBody.isEarthWgs84,
                      activeLayers.terrain3D || activeLayers.svsTerrainMode != .mapChart || activeLayers.svsBuildings3D,
                      let own = frame?.ownship,
                      let lat = own.latitudeDeg,
                      let lon = own.longitudeDeg else {
                    return nil
                }
                let raw = maplibre_visionos_terrain_elevation(mapPtr, lat, lon)
                return (raw.isFinite && raw > -500.0 && raw < 9_000.0) ? Double(raw) : nil
            }()
            syncSvsPresentationIfNeeded(
                mapPtr: mapPtr,
                desiredBody: parent.controller.celestialBody,
                layers: activeLayers,
                packs: configuredPackSet,
                ownship: frame?.ownship,
                cachedOwnDemM: svsOwnDemM,
                nowMedia: nowMedia,
                force: false
            )
            var closurePulseUpdated = false
            var closurePulseActive = false
            switch parent.primaryMode {
            case .map:
                parent.controller.setCameraViewPose(active: false)
                stepCameraMotion(mapPtr: mapPtr, ownship: frame?.ownship, nowMedia: nowMedia)
                let pulseState = stepBriefingClosurePulse(
                    mapPtr: mapPtr,
                    desiredBody: parent.controller.celestialBody,
                    layers: activeLayers,
                    nowMedia: nowMedia
                )
                closurePulseUpdated = pulseState.updated
                closurePulseActive = pulseState.active
                var orb = activeOrbit
                let sampledElev = terrainElevationMeters(latDeg: orb.latitude, lonDeg: orb.longitude) ?? cachedCenterElevationMeters
                cachedCenterElevationMeters = sampledElev
                orb.centerElevationMeters = sampledElev
                if cameraMotion.setsPlace {
                    // The motion has set the view for this frame.
                } else if parent.followMode != .free, frame?.ownship.gnssValid == true,
                          let aircraft = followedAircraft(frame?.ownship) {
                    orb.latitude = aircraft.place.latitudeDeg
                    orb.longitude = aircraft.place.longitudeDeg
                    orb.bearingDeg = parent.followMode == .northUp
                        ? 0.0
                        : Self.normalizeDegrees(aircraft.trackDeg ?? orb.bearingDeg)
                    orb.globePose = nil
                    liveOrbit = orb
                    if (nowMedia - lastOrbitBindingSyncMediaTime) >= 0.25,
                       (abs(orb.latitude - parent.orbit.latitude) > 1e-5
                        || abs(orb.longitude - parent.orbit.longitude) > 1e-5
                        || abs(orb.bearingDeg - parent.orbit.bearingDeg) > 0.05
                        || parent.orbit.globePose != nil) {
                        lastOrbitBindingSyncMediaTime = nowMedia
                        let synced = orb
                        Task { @MainActor [weak self] in
                            self?.parent.orbit = synced
                        }
                    }
                } else if parent.northLocked {
                    if abs(orb.bearingDeg) > 0.05 {
                        orb.globePose = nil
                    }
                    orb.bearingDeg = 0.0
                }

                let clampedPitch = min(max(orb.pitchDeg, 0.0), OrbitCameraState.steepestPitch(forEquatorialZoom: orb.equatorialZoom))
                if clampedPitch < orb.pitchDeg - 1e-4 {
                    orb.globePose = nil
                }
                orb.pitchDeg = clampedPitch
                parent.camera.show(orb, movingTo: cameraMotion.goal, following: parent.followMode)
                orbitToRender = orb
                clampedPitchRendered = clampedPitch
            case .svs:
                cameraMotion.reset()
                mapNeedsRender = true
            }

            let appliedAsyncGeoJson = drainPreparedGeoJson(
                mapPtr: mapPtr,
                includeHeavySources: !isCameraMoving
            )
            // A render can refresh controller status. Hold this value through
            // upload, presentation and label projection, also on an SVS frame.
            let panel = panelDrawing
            let panelChanged = presentedPanel != panel
            let tracksUpdatedThisTick = syncTracksIfNeeded(mapPtr: mapPtr, drawing: panel)
            let rendererReadyToDraw = maplibre_visionos_has_ready_work(mapPtr)
            let rendererStillLoading = rendererReadyToDraw || maplibre_visionos_needs_redraw(mapPtr)
            let isResizingNow = isPerformingSyncDraw
                || (hostView?.isLiveResizingOrAnimating == true)
                || (nowMedia - lastResizeMediaTime) < 0.40
            let stateOrCameraChanged = lastRenderedMapPtr != mapPtr
                || panelChanged
                || lastRenderedPrimaryMode != parent.primaryMode
                || lastRenderedBody != parent.controller.celestialBody
                || lastRenderedLayers != configuredLayers
                || !Self.sameCameraPose(lastRenderedOrbit, orbitToRender)
                || lastRenderedCover != shownCover
                || abs(lastRenderedDrawableSize.width - view.drawableSize.width) > 0.5
                || abs(lastRenderedDrawableSize.height - view.drawableSize.height) > 0.5
                || abs(lastRenderedPixelRatio - mapPixelRatio) > 0.005
            let settleWindowActive = (nowMedia - lastActiveInteractionMediaTime) < 0.35

            let hostActivelyResizing = (hostView?.isLiveResizingOrAnimating == true)
            if parent.primaryMode == .map {
                // Only render when camera, style, tracks, GeoJSON, viewport, or arrived tiles actually
                // changed (or during an active gesture / ramp / synchronous resize). Never force
                // redundant Metal draws during `settleWindowActive`, and while `hostView` is actively
                // resizing/animating with an already-sufficient overscan canvas, defer background
                // tile/label-fade draws so `CAMetalLayer.nextDrawable()` never blocks the main thread
                // during an iPadOS window drag!
                if hostActivelyResizing && !isPerformingSyncDraw && !isCameraMoving && !stateOrCameraChanged {
                    mapNeedsRender = false
                } else {
                    mapNeedsRender = isPerformingSyncDraw
                        || isCameraMoving
                        || stateOrCameraChanged
                        || tracksUpdatedThisTick
                        || appliedAsyncGeoJson
                        || skyChangedThisTick
                        || closurePulseUpdated
                        || rendererReadyToDraw
                }
            }

            let overlayTrafficChanged = lastOverlayTrafficRev != parent.controller.trafficOverlayRevision
            let desiredFps: Int
            if mapNeedsRender {
                desiredFps = isResizingNow
                    ? min(maxInteractiveFps(for: view), 60)
                    : maxInteractiveFps(for: view)
            } else if settleWindowActive {
                // Keep CADisplayLink polling fast during the 350 ms settle window with zero GPU draws
                // so newly arriving tiles render on the immediate next VSync without stalling the swapchain.
                desiredFps = min(maxInteractiveFps(for: view), 60)
            } else if liveMoving || parent.followMode != .free || parent.controller.isPreviewingTrack {
                desiredFps = (parent.primaryMode == .svs || parent.followMode != .free || parent.controller.isPreviewingTrack) ? 60 : 30
            } else if geoJsonPipeline.hasActiveOrReadyWork {
                desiredFps = 30
            } else if rendererStillLoading {
                desiredFps = min(maxInteractiveFps(for: view), 60)
            } else if overlayTrafficChanged || closurePulseActive {
                desiredFps = 10
            } else {
                desiredFps = 2
            }
            if view.preferredFramesPerSecond != desiredFps {
                view.preferredFramesPerSecond = desiredFps
            }
            #if FLIGHTDECK_PERF_TRACE
            perfLastRendererReady = rendererReadyToDraw
            perfLastTracksChanged = tracksUpdatedThisTick
            perfLastDynamicStyleChanged = skyChangedThisTick || closurePulseUpdated
            perfLastGeoJsonChanged = appliedAsyncGeoJson
            perfLastRendererLoading = rendererStillLoading
            perfLastStateOrCameraChanged = stateOrCameraChanged
            perfLastSettleWindowActive = settleWindowActive
            perfLastMapNeedsRender = mapNeedsRender
            perfLastDesiredFps = desiredFps
            #endif

            var rawTexPtr: UnsafeRawPointer?
            if mapNeedsRender {
                if lastRenderedCover != shownCover || lastRenderedMapPtr != mapPtr {
                    _ = maplibre_visionos_set_padding(
                        mapPtr, shownCover.top, shownCover.left, shownCover.bottom, shownCover.right
                    )
                }
                #if FLIGHTDECK_PERF_TRACE
                let tRenderStart = CACurrentMediaTime()
                #endif
                switch parent.primaryMode {
                case .map:
                    parent.controller.publishSvsViewpoint(nil)
                    if let orb = orbitToRender {
                        syncVfrTerminalVisibility(
                            mapPtr: mapPtr,
                            equatorialZoom: orb.equatorialZoom,
                            layers: configuredLayers ?? parent.layers,
                            packs: configuredPackSet
                        )
                        if let gPose = orb.globePose {
                            var cPose = gPose.cStruct(orbit: orb)
                            rawTexPtr = maplibre_visionos_render_globe_pose(
                                mapPtr,
                                &cPose,
                                elapsedSec
                            )
                        } else {
                            rawTexPtr = maplibre_visionos_render_orbit(
                                mapPtr,
                                orb.latitude,
                                orb.longitude,
                                orb.zoom,
                                clampedPitchRendered,
                                orb.bearingDeg,
                                0.0,
                                elapsedSec
                            )
                        }
                    }
                case .svs:
                    let visibleH = Double(max(hostView?.bounds.height ?? view.bounds.height, 1.0))
                    let canvasH = Double(max(view.bounds.height, 1.0))
                    let overscanHeightScale = min(max(canvasH / visibleH, 0.5), 4.0)
                    let svsResult = renderSixDofFrame(
                        mapPtr: mapPtr,
                        ownship: frame?.ownship,
                        chaseMode: parent.svsSubMode == .chase,
                        lookOffset: renderedSvsLookOffset,
                        cachedOwnDemM: svsOwnDemM,
                        aspect: Double(max(view.drawableSize.width, 1)) / Double(max(view.drawableSize.height, 1)),
                        overscanHeightScale: overscanHeightScale,
                        nowMs: nowMs,
                        elapsedSec: elapsedSec
                    )
                    rawTexPtr = svsResult.texture
                    svsRenderedCamera = svsResult.camera
                    activeFrame = svsResult.updatedFrame ?? frame
                }
                #if FLIGHTDECK_PERF_TRACE
                perfRenderNs = UInt64(max((CACurrentMediaTime() - tRenderStart) * 1_000_000_000.0, 0.0))
                #endif

                let z = maplibre_visionos_effective_zoom(mapPtr)
                if parent.primaryMode == .map, !isCameraMoving, z.isFinite, abs(z - lastReportedZoom) > 0.02 {
                    lastReportedZoom = z
                    lastEffectiveZoomSyncMediaTime = nowMedia
                    Task { @MainActor [weak self] in
                        self?.parent.effectiveZoom = z
                    }
                }
                if isUserGestureActive {
                    syncLiveOrbitToBinding(force: false, nowMedia: nowMedia)
                }
                sampleCorridorTerrainProfileIfNeeded(mapPtr: mapPtr, nowMedia: nowMedia)
            }

            var didCommitMetalFrame = false
            #if FLIGHTDECK_PERF_TRACE
            let tBlitStart = CACurrentMediaTime()
            #endif
            let useSyncTransaction = parent.primaryMode == .map
            if rawTexPtr != nil,
               let metalLayer = view.layer as? CAMetalLayer,
               metalLayer.presentsWithTransaction != useSyncTransaction {
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                metalLayer.presentsWithTransaction = useSyncTransaction
                CATransaction.commit()
            }
            if rawTexPtr == nil && hudVisible {
                hudOnly(activeFrame, in: view)
            } else if let rawTexPtr,
               let srcTex = Unmanaged<AnyObject>.fromOpaque(rawTexPtr).takeUnretainedValue() as? MTLTexture,
               let commandQueue,
               let drawable = view.currentDrawable,
               !hudVisible || (srcTex.width == drawable.texture.width && srcTex.height == drawable.texture.height),
               let cmdBuf = commandQueue.makeCommandBuffer(),
               let blit = cmdBuf.makeBlitCommandEncoder() {
                let dstTex = drawable.texture
                let copyW = min(srcTex.width, dstTex.width)
                let copyH = min(srcTex.height, dstTex.height)
                if copyW > 0, copyH > 0 {
                    blit.copy(
                        from: srcTex,
                        sourceSlice: 0,
                        sourceLevel: 0,
                        sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
                        sourceSize: MTLSize(width: copyW, height: copyH, depth: 1),
                        to: dstTex,
                        destinationSlice: 0,
                        destinationLevel: 0,
                        destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0)
                    )
                }
                blit.endEncoding()
                // Never present new terrain alone if all HUD slots are still in flight.
                guard encodeHud(activeFrame, in: view, texture: dstTex, command: cmdBuf) else { return }
                readBackdrop(of: srcTex, with: cmdBuf)
                if useSyncTransaction {
                    cmdBuf.commit()
                    #if FLIGHTDECK_PERF_TRACE
                    let tPresentStart = CACurrentMediaTime()
                    perfBlitNs = UInt64(max((tPresentStart - tBlitStart) * 1_000_000_000.0, 0.0))
                    #endif
                    cmdBuf.waitUntilScheduled()
                    drawable.present()
                    #if FLIGHTDECK_PERF_TRACE
                    perfPresentWaitNs = UInt64(max((CACurrentMediaTime() - tPresentStart) * 1_000_000_000.0, 0.0))
                    #endif
                } else {
                    #if FLIGHTDECK_PERF_TRACE
                    let tPresentStart = CACurrentMediaTime()
                    perfBlitNs = UInt64(max((tPresentStart - tBlitStart) * 1_000_000_000.0, 0.0))
                    #endif
                    cmdBuf.present(drawable)
                    cmdBuf.commit()
                    #if FLIGHTDECK_PERF_TRACE
                    perfPresentWaitNs = UInt64(max((CACurrentMediaTime() - tPresentStart) * 1_000_000_000.0, 0.0))
                    #endif
                }
                didCommitMetalFrame = true
                presentedPanel = panel
                #if FLIGHTDECK_PERF_TRACE
                thermalMetalFrames += 1
                #endif
                lastRenderedOrbit = orbitToRender
                lastRenderedPrimaryMode = parent.primaryMode
                lastRenderedBody = parent.controller.celestialBody
                lastRenderedLayers = configuredLayers
                lastRenderedMapPtr = mapPtr
                lastRenderedDrawableSize = view.drawableSize
                lastRenderedPixelRatio = mapPixelRatio
                lastRenderedCover = shownCover
            } else if hudVisible {
                hudOnly(activeFrame, in: view)
            }

            if let overlayView = trafficOverlayView, let activeFrame {
                overlayView.setLiveResizing(isResizingNow || panelChanged)
                let currentLegPreview = activeLegDragPreview ?? parent.pinnedLegDropPreview
                let activeIdx = parent.controller.activeWaypointIndex
                let routeRev = parent.controller.routeOverlayRevision
                let procedurePreview = parent.controller.procedurePreview
                let runwayRev = parent.controller.runwayOverlayRevision
                let trafficRev = parent.controller.trafficOverlayRevision
                let vtfKey = parent.controller.activeApproachProcedure.map {
                    "\($0.procedureIdent):\($0.vtfFafIdent ?? ""):\($0.isVectorsToFinal)"
                } ?? ""
                let isPreviewing = parent.layers.flightPlanRoute && parent.controller.isPreviewingTrack
                let kmlCount = isPreviewing ? parent.controller.kmlPlayback.coordinates.count : 0
                let telemetryKey = QuantizedOverlayTelemetryKey(frame: activeFrame)
                let timesOnTarget = parent.controller.timeOnTarget.points
                let overlayViewportSize = overlayView.bounds.size

                let overlayChanged = parent.primaryMode == .svs
                    || lastOverlayPrimaryMode != parent.primaryMode
                    || !Self.sameCameraPose(lastOverlayOrbit, orbitToRender)
                    || lastOverlayCover != cameraMotion.cover
                    || lastOverlayLayers != parent.layers
                    || lastOverlayTelemetryKey != telemetryKey
                    || lastOverlayRouteRev != routeRev
                    || lastOverlayPanel != presentedPanel
                    || lastOverlayRunwayRev != runwayRev
                    || lastOverlayTrafficRev != trafficRev
                    || lastOverlayActiveWaypointIdx != activeIdx
                    || lastOverlayDesignatedTrackId != parent.controller.designatedTrackId
                    || lastOverlayLegPreview != currentLegPreview
                    || lastOverlayKmlPreviewing != isPreviewing
                    || lastOverlayKmlPointCount != kmlCount
                    || lastOverlayVtfKey != vtfKey
                    || lastOverlayTimes != timesOnTarget
                    || abs(lastOverlayViewportSize.width - overlayViewportSize.width) > 0.25
                    || abs(lastOverlayViewportSize.height - overlayViewportSize.height) > 0.25
                    || lastOverlayScaleProfile != currentSymbologyProfile

                if overlayChanged {
                    let overlayMode: PadTrafficRenderMode? = switch parent.primaryMode {
                    case .map:
                        orbitToRender.map { .orbit(orbit: $0, clampedPitchDeg: clampedPitchRendered) }
                    case .svs:
                        svsRenderedCamera.map { .svs($0) }
                    }
                    if let overlayMode {
                        let isEarth = parent.controller.celestialBody.isEarthWgs84
                        let terrain3DOn = (configuredLayers?.terrain3D == true)
                        if cachedOverlayRouteRevision != routeRev
                            || cachedOverlayActiveWaypointIdx != activeIdx
                            || cachedOverlayTerrain3D != terrain3DOn
                            || cachedOverlayPreview != procedurePreview
                            || cachedOverlayTimes != timesOnTarget {
                            let wps = parent.controller.flightPlanWaypoints
                            let previewed = (procedurePreview?.waypoints ?? [])
                                .filter { fix in !wps.contains { $0.pointKey == fix.pointKey } }
                            let clampedActive = wps.count >= 2 ? min(max(activeIdx, 1), wps.count - 1) : max(activeIdx, 0)
                            cachedOverlayWaypoints = (wps + previewed).enumerated().map { idx, wp in
                                let isActive = (idx == activeIdx)
                                let isPast = wps.count >= 2 && idx + 1 < clampedActive && !isActive
                                let elevM = terrain3DOn
                                    ? terrainElevationMeters(latDeg: wp.latitudeDeg, lonDeg: wp.longitudeDeg)
                                    : nil
                                return PadWaypointOverlayItem(
                                    ident: wp.ident,
                                    latDeg: wp.latitudeDeg,
                                    lonDeg: wp.longitudeDeg,
                                    elevationM: elevM,
                                    isActive: isActive,
                                    isPast: isPast,
                                    isAirport: wp.kind == .airport,
                                    isFlyOver: wp.turnType == .flyOver,
                                    hasNavdataSymbol: wp.kind != .coordinate && wp.kind != .planetarySite,
                                    isFix: wp.kind == .fix,
                                    turnBadge: wp.turnBadgeText,
                                    altitudeTag: wp.effectiveAltitudeDisplayTag,
                                    timeTag: parent.controller.timeOnTargetWords(for: wp) ?? ""
                                )
                            }
                            cachedOverlayRouteRevision = routeRev
                            cachedOverlayPreview = procedurePreview
                            cachedOverlayActiveWaypointIdx = activeIdx
                            cachedOverlayTerrain3D = terrain3DOn
                            cachedOverlayTimes = timesOnTarget
                        } else if terrain3DOn,
                                  cachedOverlayWaypoints.contains(where: { $0.elevationM == nil }) {
                            cachedOverlayWaypoints = cachedOverlayWaypoints.map { item in
                                guard item.elevationM == nil else { return item }
                                guard let elevM = terrainElevationMeters(latDeg: item.latDeg, lonDeg: item.lonDeg) else { return item }
                                return PadWaypointOverlayItem(
                                    ident: item.ident,
                                    latDeg: item.latDeg,
                                    lonDeg: item.lonDeg,
                                    elevationM: elevM,
                                    isActive: item.isActive,
                                    isPast: item.isPast,
                                    isAirport: item.isAirport,
                                    isFlyOver: item.isFlyOver,
                                    hasNavdataSymbol: item.hasNavdataSymbol,
                                    isFix: item.isFix,
                                    turnBadge: item.turnBadge,
                                    altitudeTag: item.altitudeTag,
                                    timeTag: item.timeTag
                                )
                            }
                        }
                        let vtfRay: PadVtfApproachRay? = {
                            guard let app = parent.controller.activeApproachProcedure,
                                  app.isVectorsToFinal,
                                  let fafIdent = app.vtfFafIdent,
                                  let fafLat = app.vtfFafLatDeg,
                                  let fafLon = app.vtfFafLonDeg,
                                  let course = app.vtfInboundCourseTrueDeg else {
                                return nil
                            }
                            return PadVtfApproachRay(
                                fafIdent: fafIdent,
                                fafLatDeg: fafLat,
                                fafLonDeg: fafLon,
                                inboundCourseTrueDeg: course
                            )
                        }()
                        let showWaypoints = parent.layers.flightPlanRoute
                        let showAirports = isEarth && parent.layers.airportSurface && parent.layers.airportRunways
                        if cachedKmlPreviewing != isPreviewing || cachedKmlPointCount != kmlCount {
                            cachedKmlCoords = isPreviewing
                                ? parent.controller.kmlPlayback.coordinates.map {
                                    PadRouteCoordinate(latDeg: $0.y, lonDeg: $0.x)
                                }
                                : []
                            cachedKmlPreviewing = isPreviewing
                            cachedKmlPointCount = kmlCount
                        }
                        let svsBriefingBadges = parent.primaryMode == .svs ? currentSvsBriefingBadges() : []
                        let svsHasVisibleOverlay = !svsBriefingBadges.isEmpty
                            || !presentedPanel.labels.isEmpty
                            || (parent.svsSubMode == .chase)
                            || (parent.layers.adsbTraffic && !activeFrame.traffic.isEmpty)
                            || (showWaypoints && !cachedOverlayWaypoints.isEmpty)
                            || (showAirports && !cachedAirportLabels.isEmpty)
                            || !isEarth
                        if parent.primaryMode == .svs && !svsHasVisibleOverlay {
                            if overlayView.hasDrawnContent {
                                #if FLIGHTDECK_PERF_TRACE
                                let tOverlayStart = CACurrentMediaTime()
                                overlayView.renderSynchronously(snapshot: nil, forceImmediateDisplay: isResizingNow || panelChanged)
                                perfOverlayNs = UInt64(max((CACurrentMediaTime() - tOverlayStart) * 1_000_000_000.0, 0.0))
                                #else
                                overlayView.renderSynchronously(snapshot: nil, forceImmediateDisplay: isResizingNow || panelChanged)
                                #endif
                            }
                        } else {
                            let snapshot = PadTrafficRenderSnapshot(
                                frame: activeFrame,
                                mode: overlayMode,
                                ownshipCallsign: parent.controller.panelStatus.ownshipCallsign,
                                isEarthWgs84: isEarth,
                                bodyRadiusM: max(parent.controller.bodyParameters.renderRadiusMeters, 1_000.0),
                                designatedTrackId: parent.controller.designatedTrackId,
                                showTraffic: parent.layers.adsbTraffic,
                                hideDistantOrGround: false,
                                showRouteWaypoints: showWaypoints,
                                panel: presentedPanel,
                                showAirportLabels: showAirports,
                                suppressCoalescedAirportLabels: isEarth && parent.layers.aeroNavOverlay && cachedEarthNavdataUsable,
                                mapNamesFixes: lastAeroNavZoomBand >= Self.aeroNavFixBand,
                                activeWaypointIndex: activeIdx,
                                waypoints: showWaypoints ? cachedOverlayWaypoints : [],
                                kmlTrackCoords: cachedKmlCoords,
                                airportLabels: showAirports ? cachedAirportLabels : [],
                                planetaryLabels: isEarth ? [] : Self.planetaryLabels(for: parent.controller.celestialBody),
                                vtfApproachRay: showWaypoints ? vtfRay : nil,
                                rubberBandPreview: showWaypoints ? currentLegPreview : nil,
                                crossingPreview: parent.controller.crossingPreview,
                                scaleProfile: currentSymbologyProfile,
                                terrain3DEnabled: terrain3DOn,
                                mapMiddleOffset: cameraMotion.cover.middleOffset,
                                briefingBadges: svsBriefingBadges,
                                briefingSelectedAirport: svsBriefingBadges.isEmpty ? nil : cachedSvsSelectedAirport
                            )
                            #if FLIGHTDECK_PERF_TRACE
                            let tOverlayStart = CACurrentMediaTime()
                            overlayView.renderSynchronously(snapshot: snapshot, forceImmediateDisplay: isResizingNow || panelChanged)
                            perfOverlayNs = UInt64(max((CACurrentMediaTime() - tOverlayStart) * 1_000_000_000.0, 0.0))
                            thermalOverlayFrames += 1
                            #else
                            overlayView.renderSynchronously(snapshot: snapshot, forceImmediateDisplay: isResizingNow || panelChanged)
                            #endif
                        }
                    } else {
                        #if FLIGHTDECK_PERF_TRACE
                        let tOverlayStart = CACurrentMediaTime()
                        overlayView.renderSynchronously(snapshot: nil, forceImmediateDisplay: isResizingNow || panelChanged)
                        perfOverlayNs = UInt64(max((CACurrentMediaTime() - tOverlayStart) * 1_000_000_000.0, 0.0))
                        #else
                        overlayView.renderSynchronously(snapshot: nil, forceImmediateDisplay: isResizingNow || panelChanged)
                        #endif
                    }
                    lastOverlayTelemetryKey = telemetryKey
                    lastOverlayOrbit = orbitToRender
                    lastOverlayCover = cameraMotion.cover
                    lastOverlayPrimaryMode = parent.primaryMode
                    lastOverlayLayers = parent.layers
                    lastOverlayRouteRev = routeRev
                    lastOverlayPanel = presentedPanel
                    lastOverlayRunwayRev = runwayRev
                    lastOverlayTrafficRev = trafficRev
                    lastOverlayActiveWaypointIdx = activeIdx
                    lastOverlayDesignatedTrackId = parent.controller.designatedTrackId
                    lastOverlayLegPreview = currentLegPreview
                    lastOverlayKmlPreviewing = isPreviewing
                    lastOverlayKmlPointCount = kmlCount
                    lastOverlayVtfKey = vtfKey
                    lastOverlayTimes = timesOnTarget
                    lastOverlayViewportSize = overlayViewportSize
                    lastOverlayScaleProfile = currentSymbologyProfile
                }
            }

            #if FLIGHTDECK_PERF_TRACE
            let drawTotalNs = UInt64(max((CACurrentMediaTime() - nowMedia) * 1_000_000_000.0, 0.0))
            if perfTraceEnabled {
                recordPerfSpansAndHitch(
                    mapPtr: mapPtr,
                    renderedMapFrame: rawTexPtr != nil,
                    nowMedia: nowMedia,
                    drawTotalNs: drawTotalNs,
                    frameIntervalNs: frameIntervalNs,
                    ensureNs: perfEnsureNs,
                    syncRunwaysNs: perfLastSyncRunwaysNs,
                    syncAeroNavNs: perfLastSyncAeroNavNs,
                    syncAirwaysNs: perfLastSyncAirwaysNs,
                    stepNs: perfStepNs,
                    renderNs: perfRenderNs,
                    blitNs: perfBlitNs,
                    overlayNs: perfOverlayNs,
                    presentWaitNs: perfPresentWaitNs,
                    updateUIViewCount: frameUpdateUIViewCount,
                    gestureEventCount: frameGestureEvents
                )
                if didCommitMetalFrame || (perfBenchProfile == .tacEdge && (nowMedia - perfLastExportMediaTime) >= 2.0) {
                    exportPerfTraceIfDue(
                        mapPtr: mapPtr,
                        force: perfBenchProfile == .tacEdge && (nowMedia - perfLastExportMediaTime) >= 2.0
                    )
                }
                os_signpost(.end, log: Self.perfSignpostLog, name: "draw_in", signpostID: drawSignpostId)
            }
            logThermalMetricsIfDue(
                nowMedia: nowMedia,
                mapPtr: mapPtr,
                needsRedraw: rendererStillLoading
            )
            #endif
        }

        // MARK: - Ephemeris Sky, Daylight Chart Luminance, and 6-DoF Pose Sync

        @discardableResult
        private func syncCelestialSkyAndStarfield(mapPtr: OpaquePointer, hasAero: Bool) -> Bool {
            // A fixed replay clock lets the same shelf be inspected against daylight and night skies.
            // A chart-cycle override must never change celestial lighting in live flight.
            let utc = parent.controller.isPreviewingTrack ? parent.controller.dataPackStore.effectiveReferenceUtc : Date()
            let curOrbSky = activeOrbit
            let fallbackAltM = parent.controller.latestFrame?.ownship.cameraHeightM ?? 0.0
            let sky = parent.controller.evaluateSky(
                utcUnixSeconds: utc.timeIntervalSince1970,
                fallbackLatitudeDeg: curOrbSky.latitude,
                fallbackLongitudeDeg: curOrbSky.longitude,
                fallbackAltitudeDatumM: fallbackAltM
            )
            // Ground and chart luminance can stay legible independently of the sky.
            let useHostSunTerminator = sky.hasSun
            let nightBright: Float = {
                guard parent.controller.celestialBody.isEarthWgs84 else {
                    return max(sky.nightBrightness, 0.25)
                }
                if parent.primaryMode == .svs {
                    if hasAero && !parent.layers.solarTerminator {
                        return 0.78
                    }
                    return 0.38
                }
                if parent.layers.solarTerminator {
                    return 0.50
                }
                return hasAero ? 1.0 : 0.55
            }()

            let qKey = QuantizedSkyKey(
                bodyRaw: parent.controller.celestialBody.rawValue,
                hasSun: useHostSunTerminator,
                sunX: Int((sky.sunDirectionFixed.x * 500.0).rounded()),
                sunY: Int((sky.sunDirectionFixed.y * 500.0).rounded()),
                sunZ: Int((sky.sunDirectionFixed.z * 500.0).rounded()),
                hasMoon: sky.hasMoon,
                moonX: Int((sky.moonDirectionFixed.x * 500.0).rounded()),
                moonY: Int((sky.moonDirectionFixed.y * 500.0).rounded()),
                moonZ: Int((sky.moonDirectionFixed.z * 500.0).rounded()),
                nightBrightnessStep: Int((nightBright * 100.0).rounded()),
                atmosphere: sky.atmosphere
            )
            var skyChanged = false
            if lastQuantizedSkyKey != qKey {
                let sunArr: [Double] = [
                    sky.sunDirectionFixed.x,
                    sky.sunDirectionFixed.y,
                    sky.sunDirectionFixed.z,
                ]
                let moonArr: [Double] = [
                    sky.moonDirectionFixed.x,
                    sky.moonDirectionFixed.y,
                    sky.moonDirectionFixed.z,
                ]
                sunArr.withUnsafeBufferPointer { sunBuf in
                    moonArr.withUnsafeBufferPointer { moonBuf in
                        maplibre_visionos_set_sky(
                            mapPtr,
                            useHostSunTerminator,
                            sunBuf.baseAddress,
                            sky.sunAngularRadiusDeg,
                            sky.hasMoon,
                            moonBuf.baseAddress,
                            sky.moonAngularRadiusDeg,
                            nightBright,
                            sky.atmosphere
                        )
                    }
                }
                lastQuantizedSkyKey = qKey
                skyChanged = true
            }

            var uploadedStars = false
            if sky.starsUpdated || needsInitialStarUpload {
                parent.controller.withPackedStarBuffer { ptr, count in
                    maplibre_visionos_set_stars(mapPtr, ptr, count)
                }
                needsInitialStarUpload = false
                uploadedStars = true
            }
            return skyChanged || uploadedStars
        }

        private static func secondaryRouteSignature(_ waypoints: [FlightPlanWaypoint]) -> String {
            guard waypoints.count >= 2 else { return "" }
            return waypoints.map { wp in
                "\(wp.ident):\(Int((wp.latitudeDeg * 10_000.0).rounded())):\(Int((wp.longitudeDeg * 10_000.0).rounded()))"
            }.joined(separator: ",")
        }

        @discardableResult
        private func syncTracksIfNeeded(mapPtr: OpaquePointer, drawing: PanelMapDrawing? = nil) -> Bool {
            let paths = (drawing ?? panelDrawing).paths
            let showRoute = parent.layers.flightPlanRoute
            let isPreviewing = showRoute && parent.controller.isPreviewingTrack
            let kmlCount = isPreviewing ? parent.controller.kmlPlayback.coordinates.count : 0
            let vtfRay: PadVtfApproachRay? = {
                guard showRoute,
                      let app = parent.controller.activeApproachProcedure,
                      app.isVectorsToFinal,
                      let fafIdent = app.vtfFafIdent,
                      let fafLat = app.vtfFafLatDeg,
                      let fafLon = app.vtfFafLonDeg,
                      let course = app.vtfInboundCourseTrueDeg else {
                    return nil
                }
                return PadVtfApproachRay(
                    fafIdent: fafIdent,
                    fafLatDeg: fafLat,
                    fafLonDeg: fafLon,
                    inboundCourseTrueDeg: course
                )
            }()
            let vtfKey = vtfRay.map {
                "\($0.fafIdent):\($0.fafLatDeg):\($0.fafLonDeg):\($0.inboundCourseTrueDeg)"
            } ?? ""
            let currentRubberBand = showRoute ? (activeLegDragPreview ?? parent.pinnedLegDropPreview) : nil
            let bodyRadiusM = max(parent.controller.bodyParameters.renderRadiusMeters, 1_000.0)
            let fpState = parent.controller.flightPlanState
            let standbyWps: [FlightPlanWaypoint] = (showRoute && parent.controller.isPreviewingStandbySlot)
                ? (parent.controller.compiledFlightPlan?.standby?.waypoints ?? parent.controller.standbyPreviewWaypoints)
                : []
            let alt1Wps: [FlightPlanWaypoint] = (showRoute && parent.controller.showAlternatesOnMap)
                ? (parent.controller.compiledFlightPlan?.alternate1?.waypoints ?? [])
                : []
            let alt2Wps: [FlightPlanWaypoint] = (showRoute && parent.controller.showAlternatesOnMap)
                ? (parent.controller.compiledFlightPlan?.alternate2?.waypoints ?? [])
                : []
            let standbySig = Self.secondaryRouteSignature(standbyWps)
            let alternatesSig = "\(Self.secondaryRouteSignature(alt1Wps))|\(Self.secondaryRouteSignature(alt2Wps))"
            let key = TrackSceneInputsKey(
                panel: paths,
                mapPtrBits: Int(bitPattern: mapPtr),
                routeRevision: fpState.routeRevision,
                routeOverlayRevision: parent.controller.routeOverlayRevision,
                activeWaypointIndex: fpState.activeWaypointIndex,
                showRoute: showRoute,
                isPreviewingTrack: isPreviewing,
                kmlPointCount: kmlCount,
                vtfKey: vtfKey,
                rubberBand: currentRubberBand,
                bodyRadiusMeters: bodyRadiusM,
                adaptiveScaleStep: Int((currentSymbologyProfile.adaptiveScale * 100.0).rounded()),
                standbySignature: standbySig,
                alternatesSignature: alternatesSig
            )
            guard lastTrackSceneInputsKey != key else { return false }
            lastTrackSceneInputsKey = key

            let scene = PadTrackSceneBuilder.build(
                panel: paths,
                flightPlan: fpState,
                showRoute: showRoute,
                vtfApproachRay: vtfRay,
                rubberBandPreview: currentRubberBand,
                crossingPreview: parent.controller.crossingPreview,
                procedurePreview: parent.controller.procedurePreview,
                isPreviewingTrack: isPreviewing,
                kmlCoordinates: isPreviewing ? parent.controller.kmlPlayback.coordinates : [],
                kmlHasAltitudeProfile: parent.controller.kmlPlayback.hasAltitudeProfile,
                bodyRadiusMeters: bodyRadiusM,
                scaleProfile: currentSymbologyProfile,
                standbyWaypoints: standbyWps,
                alternate1Waypoints: alt1Wps,
                alternate2Waypoints: alt2Wps
            )
            guard lastUploadedTrackScene != scene else { return false }
            scene.apply(to: mapPtr)
            lastUploadedTrackScene = scene
            return true
        }

        private func renderSixDofFrame(
            mapPtr: OpaquePointer,
            ownship: OwnshipSnapshot?,
            chaseMode: Bool,
            lookOffset: SvsLookOffset,
            cachedOwnDemM: Double? = nil,
            aspect: Double,
            overscanHeightScale: Double = 1.0,
            nowMs: UInt64,
            elapsedSec: Double
        ) -> (texture: UnsafeRawPointer?, camera: SvsRenderedCamera, updatedFrame: FlightDeckFrame?) {
            let curOrbSvs = activeOrbit
            // Without an ownship position, stand over the departure airport facing the first
            // leg (design-briefing-map §6.3); the map center is the last resort.
            let hasOwnPosition = ownship?.latitudeDeg != nil && ownship?.longitudeDeg != nil
            let departureView = hasOwnPosition
                ? nil
                : SvsDepartureViewpoint.make(waypoints: parent.controller.flightPlanWaypoints)
            let ownLat = ownship?.latitudeDeg ?? departureView?.latitudeDeg ?? curOrbSvs.latitude
            let ownLon = ownship?.longitudeDeg ?? departureView?.longitudeDeg ?? curOrbSvs.longitude
            let rawAltM = ownship?.cameraHeightM ?? 280.0
            let baseHeadingDeg = departureView?.courseDeg
                ?? ownship?.trueHeadingDeg ?? ownship?.groundTrackTrueDeg ?? curOrbSvs.bearingDeg

            let ownDemM: Double? = {
                if let cachedOwnDemM { return cachedOwnDemM }
                guard parent.layers.terrain3D else { return nil }
                let rawOwnDem = maplibre_visionos_terrain_elevation(mapPtr, ownLat, ownLon)
                return (rawOwnDem.isFinite && rawOwnDem > -500.0 && rawOwnDem < 9_000.0)
                    ? Double(rawOwnDem)
                    : nil
            }()

            let eyeLat: Double
            let eyeLon: Double
            let eyeAltM: Double
            let viewHeadingDeg: Double
            let pitchDeg: Double
            let rollDeg: Double
            let eyeOffsetFromOwnEnu: SIMD3<Float>

            if chaseMode {
                let renderR = max(parent.controller.bodyParameters.renderRadiusMeters, 1_000.0)
                let azDeg = Self.normalizeDegrees(baseHeadingDeg + lookOffset.yawDeg)
                let azRad = azDeg * .pi / 180.0
                let distM = min(max(lookOffset.chaseDistanceMeters, 80.0), 900.0)
                let dNorthM = -cos(azRad) * distM
                let dEastM = -sin(azRad) * distM
                (eyeLat, eyeLon) = FlightPlanRustBridge.destination(
                    fromLatDeg: ownLat, fromLonDeg: ownLon, bearingTrueDeg: azDeg + 180.0,
                    distanceMeters: distM, radiusMeters: renderR
                )
                let chaseFloor: Double = {
                    guard parent.layers.terrain3D else { return 15.0 }
                    let rawChaseDem = maplibre_visionos_terrain_elevation(mapPtr, eyeLat, eyeLon)
                    return (rawChaseDem.isFinite && rawChaseDem > -500.0)
                        ? Double(rawChaseDem) + 12.0
                        : 15.0
                }()
                eyeAltM = max(rawAltM + 65.0 - lookOffset.pitchDeg * 2.2, chaseFloor)
                viewHeadingDeg = azDeg
                pitchDeg = min(max(-10.0 + lookOffset.pitchDeg, -55.0), 25.0)
                rollDeg = (ownship?.rollDeg ?? 0.0) * 0.30
                eyeOffsetFromOwnEnu = SIMD3<Float>(Float(dEastM), Float(dNorthM), Float(eyeAltM - rawAltM))
            } else {
                eyeLat = ownLat
                eyeLon = ownLon
                let fpvFloor = (ownDemM ?? 0.0) + 2.2
                eyeAltM = max(rawAltM, fpvFloor)
                viewHeadingDeg = Self.normalizeDegrees(baseHeadingDeg + lookOffset.yawDeg)
                let aircraftPitch = ownship?.pitchDeg ?? 0
                pitchDeg = lookOffset.pitchDeg == 0
                    ? aircraftPitch
                    : min(max(aircraftPitch + lookOffset.pitchDeg, -89.9), 89.9)
                // A substitute eye position must still share the HUD's attitude.
                rollDeg = ownship?.rollDeg ?? 0
                eyeOffsetFromOwnEnu = SIMD3<Float>(0, 0, Float(eyeAltM - rawAltM))
            }

            let viewSource: SvsViewpoint.Source = if ownship?.gnssValid == true {
                .gnss
            } else if hasOwnPosition {
                .staleOwnship
            } else if let departureView {
                .departure(ident: departureView.ident)
            } else {
                .mapCenter
            }
            parent.controller.publishSvsViewpoint(SvsViewpoint(
                latitudeDeg: eyeLat,
                longitudeDeg: eyeLon,
                headingDeg: viewHeadingDeg,
                source: viewSource
            ))

            parent.controller.setCameraViewPose(
                active: true,
                latitudeDeg: eyeLat,
                longitudeDeg: eyeLon,
                altitudeDatumM: eyeAltM,
                trueHeadingDeg: viewHeadingDeg,
                pitchDeg: pitchDeg,
                rollDeg: rollDeg,
                demDatumM: ownDemM
            )
            let updatedFrame: FlightDeckFrame? = nil

            let identityMat: [Float] = [
                1, 0, 0, 0,
                0, 1, 0, 0,
                0, 0, 1, 0,
                0, 0, 0, 1,
            ]
            let hRad = Float(viewHeadingDeg * .pi / 180.0)
            let base = simd_float3x3(
                SIMD3<Float>(1, 0, 0),
                SIMD3<Float>(0, 0, 1),
                SIMD3<Float>(0, -1, 0)
            )
            let yawRot = simd_float3x3(simd_quatf(angle: -hRad, axis: SIMD3<Float>(0, 0, 1)))
            let pitchRot = simd_float3x3(simd_quatf(angle: Float(pitchDeg * .pi / 180.0), axis: SIMD3<Float>(1, 0, 0)))
            let rollRot = simd_float3x3(simd_quatf(angle: Float(-rollDeg * .pi / 180.0), axis: SIMD3<Float>(0, 0, 1)))
            let rot = yawRot * base * pitchRot * rollRot

            let eyeMat: [Float] = [
                rot.columns.0.x, rot.columns.0.y, rot.columns.0.z, 0,
                rot.columns.1.x, rot.columns.1.y, rot.columns.1.z, 0,
                rot.columns.2.x, rot.columns.2.y, rot.columns.2.z, 0,
                0, 0, 0, 1,
            ]
            let baseVFovRad = (chaseMode ? 60.0 : 62.0) * Double.pi / 180.0
            let scaledVTan = tan(baseVFovRad * 0.5) * max(overscanHeightScale, 0.5)
            let vFovRad = 2.0 * atan(scaledVTan)
            let vTan = Float(scaledVTan)
            let hTan = vTan * Float(max(aspect, 0.1))
            let tangents: [Float] = [hTan, hTan, vTan, vTan]

            let renderedCam = SvsRenderedCamera(
                chaseMode: chaseMode,
                eyeRot: rot,
                eyeOffsetFromOwnEnu: eyeOffsetFromOwnEnu,
                vFovRad: vFovRad,
                ownLat: ownLat,
                ownLon: ownLon,
                ownAltM: rawAltM,
                ownDemM: ownDemM
            )

            let renderedTex = identityMat.withUnsafeBufferPointer { worldFromSceneBuf in
                eyeMat.withUnsafeBufferPointer { worldFromEyeBuf in
                    tangents.withUnsafeBufferPointer { tanBuf in
                        var placement = MaplibreVisionOSPlacement(
                            anchor_latitude: eyeLat,
                            anchor_longitude: eyeLon,
                            anchor_altitude_meters: eyeAltM,
                            world_from_scene: worldFromSceneBuf.baseAddress,
                            symbol_up: MAPLIBRE_VISIONOS_SYMBOL_UP_GROUND,
                            symbol_up_direction: (0, 0, 0)
                        )
                        var eye = MaplibreVisionOSEye(
                            world_from_eye: worldFromEyeBuf.baseAddress,
                            tangents: tanBuf.baseAddress,
                            near: 1.5,
                            far: 180_000.0,
                            color_texture: nil,
                            depth_texture: nil
                        )
                        return maplibre_visionos_render_frame(
                            mapPtr,
                            &placement,
                            nil,
                            &eye,
                            1,
                            0.0,
                            elapsedSec
                        )
                    }
                }
            }
            return (renderedTex, renderedCam, updatedFrame)
        }

        // MARK: - Native 1:1 Retina Drawable & Map Lifecycle

        private static func targetDrawableDimensions(for view: MTKView) -> (UInt32, UInt32)? {
            let bounds = view.bounds.size
            guard bounds.width > 1.0, bounds.height > 1.0 else {
                return nil
            }
            let rawScale = view.window?.windowScene?.screen.scale
                ?? view.window?.screen.scale
                ?? view.traitCollection.displayScale
            let scale = min(max(rawScale > 0 ? rawScale : 2.0, 1.0), 2.0)
            let rawW = bounds.width * scale
            let rawH = bounds.height * scale
            let maxEdge: CGFloat = ProcessInfo.processInfo.physicalMemory < 4_500_000_000
                ? 2240.0
                : 2752.0
            let factor = min(maxEdge / max(rawW, rawH), 1.0)
            let w = UInt32(max((rawW * factor).rounded(), 1))
            let h = UInt32(max((rawH * factor).rounded(), 1))
            return (w, h)
        }

        @discardableResult
        private static func syncBackingScaleAndDrawable(
            width: UInt32,
            height: UInt32,
            for view: MTKView
        ) -> Bool {
            let boundsW = Double(max(view.bounds.width, 1.0))
            let desiredContentScale = CGFloat(min(max(Double(width) / boundsW, 0.5), 3.0))
            let desiredDrawable = CGSize(width: CGFloat(width), height: CGFloat(height))
            let scaleDiff = abs(view.contentScaleFactor - desiredContentScale) > 0.005
            let metalLayer = view.layer as? CAMetalLayer
            let layerScaleDiff = metalLayer.map { abs($0.contentsScale - desiredContentScale) > 0.005 } ?? false
            let drawableDiff = abs(view.drawableSize.width - desiredDrawable.width) > 0.5
                || abs(view.drawableSize.height - desiredDrawable.height) > 0.5
            guard scaleDiff || layerScaleDiff || drawableDiff else {
                return false
            }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            if scaleDiff {
                view.contentScaleFactor = desiredContentScale
            }
            if let metalLayer, layerScaleDiff {
                metalLayer.contentsScale = desiredContentScale
            }
            if drawableDiff {
                view.drawableSize = desiredDrawable
            }
            CATransaction.commit()
            return true
        }

        private func currentResolvedPacks() -> ResolvedAeroPackSet {
            let nowMedia = CACurrentMediaTime()
            let storeRev = parent.controller.dataPackStore.storeRevision
            if storeRev != lastCheckedStoreRevision || (nowMedia - lastPackCheckMediaTime) >= 60.0 {
                lastCheckedStoreRevision = storeRev
                lastPackCheckMediaTime = nowMedia
                cachedPackSet = parent.controller.dataPackStore.resolvedPackSet()
                cachedEarthNavdataUsable = parent.controller.isEarthNavdataUsable
            }
            return cachedPackSet
        }

        private func drainPreparedGeoJson(
            mapPtr: OpaquePointer,
            includeHeavySources: Bool = true
        ) -> Bool {
            let (readyAeroNav, readyRunways, readyAirways) = geoJsonPipeline.takeReady(
                generation: currentMapGeneration,
                includeHeavySources: includeHeavySources
            )
            var applied = false

            if let readyRunways {
                #if FLIGHTDECK_PERF_TRACE
                let t0 = CACurrentMediaTime()
                #endif
                if let runwaysBox = readyRunways.runways {
                    "airport_runways".withCString { nameCStr in
                        _ = maplibre_visionos_apply_prepared_geojson(mapPtr, nameCStr, runwaysBox.ptr)
                    }
                    applied = true
                }
                if let json = readyRunways.runwaysJson {
                    lastUploadedGeoJsonBySource["airport_runways"] = json
                }
                if let labels = readyRunways.labels {
                    cachedAirportLabels = labels
                }
                #if FLIGHTDECK_PERF_TRACE
                perfLastSyncRunwaysNs &+= UInt64(max((CACurrentMediaTime() - t0) * 1_000_000_000.0, 0.0))
                #endif
            }

            if let readyAeroNav {
                #if FLIGHTDECK_PERF_TRACE
                let t0 = CACurrentMediaTime()
                #endif
                if let pointsBox = readyAeroNav.points {
                    "aero_nav_points".withCString { nameCStr in
                        _ = maplibre_visionos_apply_prepared_geojson(mapPtr, nameCStr, pointsBox.ptr)
                    }
                    applied = true
                }
                if let json = readyAeroNav.pointsJson {
                    lastUploadedGeoJsonBySource["aero_nav_points"] = json
                }
                if let beaconsBox = readyAeroNav.beacons {
                    "airport_beacons".withCString { nameCStr in
                        _ = maplibre_visionos_apply_prepared_geojson(mapPtr, nameCStr, beaconsBox.ptr)
                    }
                    applied = true
                }
                if let json = readyAeroNav.beaconsJson {
                    lastUploadedGeoJsonBySource["airport_beacons"] = json
                }
                #if FLIGHTDECK_PERF_TRACE
                perfLastSyncAeroNavNs &+= UInt64(max((CACurrentMediaTime() - t0) * 1_000_000_000.0, 0.0))
                #endif
            }

            if let readyAirways {
                #if FLIGHTDECK_PERF_TRACE
                let t0 = CACurrentMediaTime()
                #endif
                if let airwaysBox = readyAirways.airways {
                    "enroute_airways".withCString { nameCStr in
                        _ = maplibre_visionos_apply_prepared_geojson(mapPtr, nameCStr, airwaysBox.ptr)
                    }
                    applied = true
                }
                if let json = readyAirways.airwaysJson {
                    lastUploadedGeoJsonBySource["enroute_airways"] = json
                }
                #if FLIGHTDECK_PERF_TRACE
                perfLastSyncAirwaysNs &+= UInt64(max((CACurrentMediaTime() - t0) * 1_000_000_000.0, 0.0))
                #endif
            }

            if applied {
                noteInteractiveActivity()
            }
            return applied
        }

        private func enqueueRunwaysRefresh(
            mapPtr: OpaquePointer,
            desiredBody: CelestialBody,
            desiredLayers: PadLayerConfiguration,
            refLat: Double,
            refLon: Double
        ) {
            if desiredBody.isEarthWgs84 {
                lastRunwayFetchLat = refLat
                lastRunwayFetchLon = refLon
                let isCloseZoom = activeOrbit.zoom >= 11.5
                lastRunwayCloseZoom = isCloseZoom
                let wantsRunways = desiredLayers.airportSurface && desiredLayers.airportRunways
                let emptyJson = EarthStyleBuilder.emptyFeatureCollection
                let query: @Sendable () -> String
                if wantsRunways {
                    query = parent.controller.makeRunwaysQuery(
                        centerLatitudeDeg: refLat,
                        centerLongitudeDeg: refLon,
                        radiusKm: isCloseZoom ? 45.0 : 160.0
                    )
                } else {
                    query = { emptyJson }
                }
                let snap = "airport_runways".withCString { cStr in
                    maplibre_visionos_snapshot_geojson_source(mapPtr, cStr)
                }.map(SendableSnapshotBox.init)
                geoJsonPipeline.enqueueRunways(
                    AsyncGeoJsonPipeline.RunwaysJob(
                        generation: currentMapGeneration,
                        snapshot: snap,
                        extractLabels: wantsRunways,
                        query: query,
                        labelFn: { Self.extractAirportLabels(from: $0) }
                    )
                )
            } else {
                cachedAirportLabels = []
            }
        }

        private func updateGeoJsonSourceInPlace(
            mapPtr: OpaquePointer,
            sourceName: String,
            geoJson: String
        ) {
            if lastUploadedGeoJsonBySource[sourceName] == geoJson {
                return
            }
            lastUploadedGeoJsonBySource[sourceName] = geoJson
            sourceName.withCString { nameCStr in
                geoJson.withCString { jsonCStr in
                    _ = maplibre_visionos_set_geojson_source(mapPtr, nameCStr, jsonCStr)
                }
            }
            noteInteractiveActivity()
        }

        /// Dual-threshold Schmitt trigger (hysteresis) for binary Sectional <-> TAC switching.
        static func nextVfrTerminalActive(currentlyActive: Bool, equatorialZoom: Double) -> Bool {
            guard equatorialZoom.isFinite else { return currentlyActive }
            if currentlyActive {
                return equatorialZoom > EarthStyleBuilder.vfrTerminalExitEquatorialZoom
            } else {
                return equatorialZoom >= EarthStyleBuilder.vfrTerminalEnterEquatorialZoom
            }
        }

        private func isSvsTerrainActive(layers: PadLayerConfiguration) -> Bool {
            parent.controller.celestialBody.isEarthWgs84
                && parent.primaryMode == .svs
                && layers.svsTerrainMode != .mapChart
        }

        private func setLayerVisibility(
            mapPtr: OpaquePointer,
            layerId: String,
            visible: Bool
        ) {
            guard lastAppliedLayerVisibility[layerId] != visible else { return }
            lastAppliedLayerVisibility[layerId] = visible
            let valJson = visible ? "\"visible\"" : "\"none\""
            layerId.withCString { layerCStr in
                "visibility".withCString { propCStr in
                    valJson.withCString { valCStr in
                        _ = maplibre_visionos_set_layout_property(mapPtr, layerCStr, propCStr, valCStr)
                    }
                }
            }
        }

        private func syncAirspaceCap(
            _ map: OpaquePointer, capFt: Double?, now: CFTimeInterval, force: Bool
        ) {
            if force { appliedAirspaceCapFt = nil }
            guard appliedAirspaceCapFt != capFt else { return }
            // Filtering can invalidate vector tiles. Apply fix acquisition and loss immediately.
            if appliedAirspaceCapFt != nil, capFt != nil, now - airspaceCapUpdateTime < 1 { return }
            let changed = "airspace-cap-msl-ft".withCString {
                maplibre_visionos_set_global_state_number(map, $0, capFt ?? .nan)
            }
            if changed {
                appliedAirspaceCapFt = capFt
                airspaceCapUpdateTime = now
            }
        }

        private func syncAirspaceBarrier(_ map: OpaquePointer, now: CFTimeInterval, force: Bool) {
            if !force && now - lastBarrierSyncMediaTime < 0.25 { return }
            guard let barrier = parent.controller.airspaceBarrierGlobalState() else { return }
            let key = (
                Int((barrier.mercX * 1_000_000.0).rounded()),
                Int((barrier.mercY * 1_000_000.0).rounded()),
                Int((barrier.altM / 10.0).rounded())
            )
            if !force, let last = lastBarrierKey, last == key { return }
            lastBarrierKey = key
            lastBarrierSyncMediaTime = now
            for (name, value) in barrier.mapLibreGlobalStateEntries {
                name.withCString { _ = maplibre_visionos_set_global_state_number(map, $0, value) }
            }
            parent.controller.prefetchNearbyBasemapWaterIfNeeded()
        }

        private func syncSvsPresentationIfNeeded(
            mapPtr: OpaquePointer,
            desiredBody: CelestialBody,
            layers: PadLayerConfiguration,
            packs: ResolvedAeroPackSet?,
            ownship: OwnshipSnapshot?,
            cachedOwnDemM: Double? = nil,
            nowMedia: CFTimeInterval,
            force: Bool
        ) {
            guard desiredBody.isEarthWgs84 else {
                appliedSvsPresentationKey = nil
                return
            }
            let filterEnabled = layers.airspace3D && layers.airspaceAltitudeCapEnabled && packs?.airspace != nil
            let cap = filterEnabled ? ownship?.airspaceCapFt(aboveFt: layers.airspaceAltitudeCapAboveFt) : nil
            syncAirspaceCap(mapPtr, capFt: cap, now: nowMedia, force: force)
            syncAirspaceBarrier(mapPtr, now: nowMedia, force: force)
            let svsTerrainActive = (parent.primaryMode == .svs && layers.svsTerrainMode != .mapChart)
            let svsBuildingsActive = (parent.primaryMode == .svs && layers.svsBuildings3D)
            let svsDynamicAltitudeActive = svsTerrainActive || svsBuildingsActive
            let rawAltM = ownship?.cameraHeightM ?? 280.0
            let ownDemM: Double? = {
                if let cachedOwnDemM { return cachedOwnDemM }
                guard svsDynamicAltitudeActive,
                      let own = ownship,
                      let lat = own.latitudeDeg,
                      let lon = own.longitudeDeg else {
                    return nil
                }
                let raw = maplibre_visionos_terrain_elevation(mapPtr, lat, lon)
                return (raw.isFinite && raw > -500.0 && raw < 9_000.0) ? Double(raw) : nil
            }()
            let qAltM = SvsTerrainColorRamp.quantizedAltitudeM(rawAltM)
            let groundInhibited = SvsTerrainColorRamp.isGroundInhibited(
                ownshipAltitudeMslM: rawAltM,
                ownshipGroundElevationM: ownDemM
            )
            let pinnedPlate = parent.controller.pinnedMapPlate
            let plateVisible = (pinnedPlate != nil && parent.controller.pinnedPlateVisible)
            let key = SvsPresentationKey(
                svsActive: parent.primaryMode == .svs,
                svsTerrainActive: svsTerrainActive,
                svsBuildingsActive: svsBuildingsActive,
                svsTerrainMode: layers.svsTerrainMode,
                quantizedAltM: svsDynamicAltitudeActive ? qAltM : -1.0,
                groundInhibited: svsDynamicAltitudeActive ? groundInhibited : false,
                aeroChart: layers.aeroChart,
                chartOpacity: layers.chartOpacity,
                vfrTerminalActive: vfrTerminalActive,
                plateVisible: plateVisible,
                plateOpacity: parent.controller.pinnedPlateOpacity
            )
            if !force, key == appliedSvsPresentationKey {
                return
            }

            if force || appliedSvsPresentationKey?.svsActive != key.svsActive {
                for id in EarthStyleBuilder.airspaceMapOnlyLayerIds {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: !key.svsActive)
                }
            }
            let activeChanged = force
                || (appliedSvsPresentationKey?.svsTerrainActive != key.svsTerrainActive)
            let buildingsActiveChanged = force
                || (appliedSvsPresentationKey?.svsBuildingsActive != key.svsBuildingsActive)
            let modeChanged = force
                || (appliedSvsPresentationKey?.svsTerrainMode != key.svsTerrainMode)
            let rampChanged = activeChanged
                || buildingsActiveChanged
                || modeChanged
                || (appliedSvsPresentationKey?.quantizedAltM != key.quantizedAltM)
                || (appliedSvsPresentationKey?.groundInhibited != key.groundInhibited)

            if activeChanged {
                for id in [
                    EarthStyleBuilder.svsTerrainReliefLayerId,
                    EarthStyleBuilder.svsTerrainHillshadeLayerId,
                    EarthStyleBuilder.svsWaterLayerId,
                    EarthStyleBuilder.svsWaterwayLayerId,
                ] {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: svsTerrainActive)
                }
                setLayerVisibility(mapPtr: mapPtr, layerId: "hills", visible: !svsTerrainActive)
                for id in EarthStyleBuilder.airportSurfaceChartOnlyLayerIds {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: !svsTerrainActive)
                }
                // design-briefing-map §6.2: SVS shows briefing areas and airport badges only.
                for id in EarthStyleBuilder.briefingMapOnlyLayerIds {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: !svsTerrainActive)
                }
                for id in EarthStyleBuilder.briefingSvsOnlyLayerIds {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: svsTerrainActive)
                }
                let showStations = !svsTerrainActive && layers.weather && layers.flightCategories
                for id in EarthStyleBuilder.weatherStationLayerIds {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: showStations)
                }
                let showAdvisories = !svsTerrainActive && layers.weather && layers.weatherAdvisories
                for id in EarthStyleBuilder.weatherAdvisoryLayerIds {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: showAdvisories)
                }

                let resolvedPacks = packs ?? currentResolvedPacks()
                let chartIds = EarthStyleBuilder.chartLayerIds(
                    for: loadedChartOnMap,
                    resolvedPacks: resolvedPacks,
                    hasDrapedSectional: configuredSheets?.drapedUrl != nil
                )
                let restoredOpacity = (layers.aeroChart == .none)
                    ? 0.0
                    : min(max(layers.chartOpacity, 0.25), 1.0)
                if svsTerrainActive {
                    for layerId in chartIds {
                        layerId.withCString { layerCStr in
                            _ = maplibre_visionos_set_layer_opacity(mapPtr, layerCStr, 0.0)
                        }
                    }
                    EarthStyleBuilder.nativeSectionalLayerId.withCString { layerCStr in
                        _ = maplibre_visionos_set_chartpack_opacity(mapPtr, layerCStr, 0.0)
                    }
                    appliedVfrTerminalOpacity = 0.0
                    "procedure-plate-layer".withCString { layerCStr in
                        _ = maplibre_visionos_set_layer_opacity(mapPtr, layerCStr, 0.0)
                    }
                } else {
                    for layerId in chartIds where layerId != "vfr-terminal-drape" {
                        layerId.withCString { layerCStr in
                            _ = maplibre_visionos_set_layer_opacity(mapPtr, layerCStr, restoredOpacity)
                        }
                    }
                    EarthStyleBuilder.nativeSectionalLayerId.withCString { layerCStr in
                        _ = maplibre_visionos_set_chartpack_opacity(mapPtr, layerCStr, Float(restoredOpacity))
                    }
                    syncVfrTerminalVisibility(
                        mapPtr: mapPtr,
                        equatorialZoom: activeOrbit.equatorialZoom,
                        layers: layers,
                        packs: resolvedPacks
                    )
                    syncPlateOverlayInPlace(mapPtr: mapPtr)
                }
            }

            if buildingsActiveChanged {
                for id in [
                    EarthStyleBuilder.svsBuildingsSkylineLayerId,
                    EarthStyleBuilder.svsBuildingsMidriseLayerId,
                ] {
                    setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: svsBuildingsActive)
                }
            }

            if svsDynamicAltitudeActive && rampChanged {
                let due = activeChanged
                    || buildingsActiveChanged
                    || modeChanged
                    || (nowMedia - lastSvsRampUpdateMediaTime >= 0.45)
                if due {
                    let groundForRamp: Double? = groundInhibited ? (ownDemM ?? rawAltM) : nil
                    if svsTerrainActive {
                        let rampJson = SvsTerrainColorRamp.maplibreExpressionJson(
                            mode: layers.svsTerrainMode,
                            ownshipAltitudeMslM: qAltM,
                            ownshipGroundElevationM: groundForRamp
                        )
                        EarthStyleBuilder.svsTerrainReliefLayerId.withCString { layerCStr in
                            "color-relief-color".withCString { propCStr in
                                rampJson.withCString { valCStr in
                                    _ = maplibre_visionos_set_paint_property(mapPtr, layerCStr, propCStr, valCStr)
                                }
                            }
                        }
                    }
                    if svsBuildingsActive {
                        let bldRampJson = SvsTerrainColorRamp.buildingExpressionJson(
                            ownshipAltitudeMslM: qAltM,
                            ownshipGroundElevationM: groundForRamp
                        )
                        for layerId in [
                            EarthStyleBuilder.svsBuildingsSkylineLayerId,
                            EarthStyleBuilder.svsBuildingsMidriseLayerId,
                        ] {
                            layerId.withCString { layerCStr in
                                "fill-extrusion-color".withCString { propCStr in
                                    bldRampJson.withCString { valCStr in
                                        _ = maplibre_visionos_set_paint_property(mapPtr, layerCStr, propCStr, valCStr)
                                    }
                                }
                            }
                        }
                    }
                    lastSvsRampUpdateMediaTime = nowMedia
                    appliedSvsPresentationKey = key
                    noteInteractiveActivity()
                }
            } else {
                appliedSvsPresentationKey = key
                if activeChanged || buildingsActiveChanged {
                    noteInteractiveActivity()
                }
            }
        }

        private func syncVfrTerminalVisibility(
            mapPtr: OpaquePointer,
            equatorialZoom: Double,
            layers: PadLayerConfiguration,
            packs: ResolvedAeroPackSet?
        ) {
            guard parent.controller.celestialBody.isEarthWgs84,
                  !isSvsTerrainActive(layers: layers),
                  loadedChartOnMap == .usVfr,
                  packs?.vfrTerminal != nil else {
                return
            }
            vfrTerminalActive = Self.nextVfrTerminalActive(
                currentlyActive: vfrTerminalActive,
                equatorialZoom: equatorialZoom
            )
            let desiredOpacity: Double = (layers.aeroChart == .none || !vfrTerminalActive)
                ? 0.0
                : min(max(layers.chartOpacity, 0.25), 1.0)
            guard abs(desiredOpacity - appliedVfrTerminalOpacity) > 1e-4 else { return }
            "vfr-terminal-drape".withCString { layerCStr in
                _ = maplibre_visionos_set_layer_opacity(mapPtr, layerCStr, desiredOpacity)
            }
            appliedVfrTerminalOpacity = desiredOpacity
            noteInteractiveActivity()
        }

        private func syncPlateOverlayInPlace(mapPtr: OpaquePointer) {
            guard parent.controller.celestialBody.isEarthWgs84 else { return }
            let pinned = parent.controller.pinnedMapPlate
            let urlStr = (pinned?.pngFileUrl ?? GeoPdfPlateRenderer.placeholderTransparentPngUrl()).absoluteString
            let flat = (pinned?.cornersLonLat.count == 8)
                ? (pinned?.cornersLonLat ?? EarthStyleBuilder.defaultPlateCornersFlat)
                : EarthStyleBuilder.defaultPlateCornersFlat
            let alpha = (!isSvsTerrainActive(layers: configuredLayers ?? parent.layers)
                && pinned != nil
                && parent.controller.pinnedPlateVisible)
                ? min(max(parent.controller.pinnedPlateOpacity, 0.25), 1.0)
                : 0.0

            if urlStr != lastSyncedPlateUrl || flat != lastSyncedPlateCorners {
                "procedure_plate".withCString { srcCStr in
                    urlStr.withCString { urlCStr in
                        flat.withUnsafeBufferPointer { cornerBuf in
                            _ = maplibre_visionos_set_image_source(mapPtr, srcCStr, urlCStr, cornerBuf.baseAddress)
                        }
                    }
                }
                lastSyncedPlateUrl = urlStr
                lastSyncedPlateCorners = flat
            }
            "procedure-plate-layer".withCString { layerCStr in
                _ = maplibre_visionos_set_layer_opacity(mapPtr, layerCStr, alpha)
            }
            noteInteractiveActivity()
        }

        private func syncAvailableMemoryIfNeeded(mapPtr: OpaquePointer, nowMedia: CFTimeInterval) {
            guard nowMedia - lastAvailableMemSyncMediaTime >= 2.0 else { return }
            lastAvailableMemSyncMediaTime = nowMedia
            #if os(iOS) || os(visionOS)
            maplibre_visionos_set_available_memory(mapPtr, UInt64(os_proc_available_memory()))
            #endif
        }

        #if FLIGHTDECK_PERF_TRACE
        private static func perfDocumentsUrl(_ filename: String) -> URL? {
            FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first?
                .appendingPathComponent(filename)
        }

        private static func resetPerfFiles() {
            for name in ["perf_trace_latest.json", "perf_trace_chunks.jsonl", "perf_hitches.jsonl", "perf_tac_diag.jsonl", "perf_bench_summary.json"] {
                if let url = perfDocumentsUrl(name) {
                    try? FileManager.default.removeItem(at: url)
                }
            }
        }

        private static func appendLineAsync(_ line: String, to filename: String) {
            guard let url = perfDocumentsUrl(filename),
                  let data = (line + "\n").data(using: .utf8) else {
                return
            }
            perfWriteQueue.async {
                if FileManager.default.fileExists(atPath: url.path),
                   let fh = try? FileHandle(forWritingTo: url) {
                    defer { try? fh.close() }
                    _ = try? fh.seekToEnd()
                    try? fh.write(contentsOf: data)
                } else {
                    try? data.write(to: url, options: .atomic)
                }
            }
        }

        private func recordPerfSpansAndHitch(
            mapPtr: OpaquePointer,
            renderedMapFrame: Bool,
            nowMedia: CFTimeInterval,
            drawTotalNs: UInt64,
            frameIntervalNs: UInt64,
            ensureNs: UInt64,
            syncRunwaysNs: UInt64,
            syncAeroNavNs: UInt64,
            syncAirwaysNs: UInt64,
            stepNs: UInt64,
            renderNs: UInt64,
            blitNs: UInt64,
            overlayNs: UInt64,
            presentWaitNs: UInt64,
            updateUIViewCount: UInt32,
            gestureEventCount: UInt32
        ) {
            let hostFrame = renderedMapFrame ? maplibre_visionos_last_frame(mapPtr) : 0
            if renderedMapFrame && hostFrame > 0 {
                let recordSpan: (String, UInt64) -> Void = { name, ns in
                    name.withCString { cStr in
                        maplibre_visionos_trace_span(mapPtr, hostFrame, cStr, false, ns)
                    }
                }
                recordSpan("swift.ensure_map_configured", ensureNs)
                if syncRunwaysNs > 0 { recordSpan("swift.sync_runways", syncRunwaysNs) }
                if syncAeroNavNs > 0 { recordSpan("swift.sync_aero_nav", syncAeroNavNs) }
                if syncAirwaysNs > 0 { recordSpan("swift.sync_airways", syncAirwaysNs) }
                if stepNs > 0 { recordSpan("swift.step_frame", stepNs) }
                recordSpan("swift.render_map", renderNs)
                recordSpan("swift.blit_encode", blitNs)
                if overlayNs > 0 { recordSpan("swift.overlay_draw", overlayNs) }
                recordSpan("swift.wait_scheduled_present", presentWaitNs)
                recordSpan("swift.draw_total", drawTotalNs)
                if frameIntervalNs > 0 { recordSpan("swift.frame_interval", frameIntervalNs) }
                maplibre_visionos_trace_presentation(mapPtr, hostFrame, 16_666_667, drawTotalNs)
            }
            let drawTotalMs = Double(drawTotalNs) / 1_000_000.0
            let intervalMs = Double(frameIntervalNs) / 1_000_000.0
            if (perfBenchProfile == .tacEdge || perfBenchProfile == .airspaceTilt) && perfBenchSetupDone {
                let cpuNow = Self.processCpuSeconds()
                let cpuDeltaMs = max(cpuNow - perfDiagPrevCpuSec, 0.0) * 1000.0
                perfDiagPrevCpuSec = cpuNow
                let curOrbDiag = activeOrbit
                let diagObj: [String: Any] = [
                    "t": nowMedia,
                    "elapsed": perfBenchStartMediaTime > 0.0
                        ? (nowMedia - perfBenchStartMediaTime)
                        : (nowMedia - perfBenchMapInitMediaTime),
                    "frame": hostFrame,
                    "lat": curOrbDiag.latitude,
                    "lon": curOrbDiag.longitude,
                    "style_zoom": curOrbDiag.zoom,
                    "pitch": curOrbDiag.pitchDeg,
                    "wait_present_ms": Double(presentWaitNs) / 1_000_000.0,
                    "step_ms": Double(stepNs) / 1_000_000.0,
                    "tracks_changed": perfLastTracksChanged,
                    "dynamic_style_changed": perfLastDynamicStyleChanged,
                    "geojson_changed": perfLastGeoJsonChanged,
                    "equatorial_zoom": curOrbDiag.equatorialZoom,
                    "has_globe_pose": curOrbDiag.globePose != nil,
                    "vfr_terminal_active": vfrTerminalActive,
                    "applied_tac_opacity": appliedVfrTerminalOpacity,
                    "desired_fps": perfLastDesiredFps,
                    "map_needs_render": perfLastMapNeedsRender,
                    "renderer_ready": perfLastRendererReady,
                    "renderer_loading": perfLastRendererLoading,
                    "camera_changed": perfLastStateOrCameraChanged,
                    "settle_active": perfLastSettleWindowActive,
                    "rendered": renderedMapFrame,
                    "render_map_ms": Double(renderNs) / 1_000_000.0,
                    "draw_total_ms": drawTotalMs,
                    "frame_interval_ms": intervalMs,
                    "cpu_delta_ms": cpuDeltaMs,
                    "thermal_state": ProcessInfo.processInfo.thermalState.rawValue,
                ]
                if let jsonData = try? JSONSerialization.data(withJSONObject: diagObj),
                   let line = String(data: jsonData, encoding: .utf8) {
                    Self.appendLineAsync(line, to: "perf_tac_diag.jsonl")
                }
            }
            if drawTotalMs >= 10.0 || intervalMs >= 20.0 {
                let curOrbHitch = activeOrbit
                let hitchObj: [String: Any] = [
                    "t": nowMedia,
                    "frame": hostFrame,
                    "bench_site": perfBenchSite?.name ?? "manual",
                    "bench_profile": perfBenchProfile.rawValue,
                    "rendered": renderedMapFrame,
                    "zoom": curOrbHitch.zoom,
                    "pitch": curOrbHitch.pitchDeg,
                    "gesture_active": isUserGestureActive,
                    "update_uiview": updateUIViewCount,
                    "gesture_events": gestureEventCount,
                    "draw_total_ms": drawTotalMs,
                    "frame_interval_ms": intervalMs,
                    "ensure_ms": Double(ensureNs) / 1_000_000.0,
                    "sync_runways_ms": Double(syncRunwaysNs) / 1_000_000.0,
                    "sync_aero_nav_ms": Double(syncAeroNavNs) / 1_000_000.0,
                    "sync_airways_ms": Double(syncAirwaysNs) / 1_000_000.0,
                    "step_ms": Double(stepNs) / 1_000_000.0,
                    "render_map_ms": Double(renderNs) / 1_000_000.0,
                    "blit_ms": Double(blitNs) / 1_000_000.0,
                    "overlay_ms": Double(overlayNs) / 1_000_000.0,
                    "present_wait_ms": Double(presentWaitNs) / 1_000_000.0,
                ]
                if let jsonData = try? JSONSerialization.data(withJSONObject: hitchObj),
                   let line = String(data: jsonData, encoding: .utf8) {
                    Self.appendLineAsync(line, to: "perf_hitches.jsonl")
                }
            }
        }

        private func exportPerfTraceIfDue(mapPtr: OpaquePointer, force: Bool = false) {
            guard perfTraceEnabled else { return }
            perfTraceFrameCounter &+= 1
            guard force || perfTraceFrameCounter >= 120 else { return }
            perfTraceFrameCounter = 0
            perfLastExportMediaTime = CACurrentMediaTime()
            let needed = maplibre_visionos_trace_export(mapPtr, nil, 0)
            guard needed > 1 else { return }
            var buf = [CChar](repeating: 0, count: needed)
            let written = buf.withUnsafeMutableBufferPointer { raw in
                maplibre_visionos_trace_export(mapPtr, raw.baseAddress, needed)
            }
            if written == needed {
                let rawPayload = buf.withUnsafeBytes { Data($0.prefix(needed - 1)) }
                let latestUrl = Self.perfDocumentsUrl("perf_trace_latest.json")
                let chunksUrl = Self.perfDocumentsUrl("perf_trace_chunks.jsonl")
                Self.perfWriteQueue.async {
                    if let latestUrl {
                        try? rawPayload.write(to: latestUrl, options: .atomic)
                    }
                    if let chunksUrl {
                        var lineData = rawPayload
                        lineData.append(0x0A)
                        if FileManager.default.fileExists(atPath: chunksUrl.path),
                           let fh = try? FileHandle(forWritingTo: chunksUrl) {
                            defer { try? fh.close() }
                            _ = try? fh.seekToEnd()
                            try? fh.write(contentsOf: lineData)
                        } else {
                            try? lineData.write(to: chunksUrl, options: .atomic)
                        }
                    }
                }
            }
        }
        #endif

        #if FLIGHTDECK_PERF_TRACE
        private func stepPerfBenchIfNeeded(nowMedia: CFTimeInterval, view: MTKView, mapPtr: OpaquePointer) {
            guard perfBenchEnabled, !perfBenchFinished else { return }
            if perfBenchMapInitMediaTime < 0.0 {
                perfBenchMapInitMediaTime = nowMedia
                return
            }
            if !perfBenchSetupDone {
                guard (nowMedia - perfBenchMapInitMediaTime) >= 2.0 else { return }
                perfBenchSetupDone = true
                if parent.primaryMode != .map { parent.primaryMode = .map }
                if parent.followMode != .free { parent.followMode = .free }
                if perfBenchProfile == .tacEdge || perfBenchProfile == .airspaceTilt {
                    if !parent.northLocked { parent.northLocked = true }
                } else if parent.northLocked {
                    parent.northLocked = false
                }
                var heavy = parent.layers
                heavy.aeroChart = .usVfr
                heavy.chartOpacity = 1.0
                heavy.terrain3D = true
                heavy.airspace3D = true
                heavy.aeroNavOverlay = true
                heavy.airportSurface = true
                heavy.flightPlanRoute = true
                heavy.airportRunways = true
                if perfBenchProfile != .airspaceTilt && parent.layers != heavy {
                    parent.layers = heavy
                }
                let benchSite = perfBenchSite ?? PerfBenchSite(
                    name: "KEWR",
                    latitude: 40.70,
                    longitude: -74.15,
                    elevationMeters: 6.0
                )
                liveOrbit = OrbitCameraState(
                    latitude: benchSite.latitude,
                    longitude: benchSite.longitude,
                    zoom: perfBenchProfile == .airspaceTilt ? activeOrbit.zoom : (perfBenchProfile == .tacEdge ? 8.9 : 5.0),
                    pitchDeg: 0.0,
                    bearingDeg: 0.0,
                    centerElevationMeters: benchSite.elevationMeters,
                    globePose: nil
                )
                syncLiveOrbitToBinding(force: false, nowMedia: nowMedia)
                if perfBenchProfile == .airspaceTilt,
                   let ident = ProcessInfo.processInfo.environment["FLIGHTDECK_PERF_AIRSPACE"] {
                    perfInspectedOutline = parent.controller.airspacesAtPoint(
                        latitudeDeg: benchSite.latitude, longitudeDeg: benchSite.longitude
                    ).first { $0.ident == ident || $0.name.hasPrefix(ident + " ") }?.outlineGeoJson
                }
                perfBenchStartMediaTime = nowMedia + 2.5
                perfBenchLastStepMediaTime = 0.0
                noteInteractiveActivity()
                return
            }
            guard nowMedia >= perfBenchStartMediaTime else {
                noteInteractiveActivity()
                return
            }
            let elapsed = nowMedia - perfBenchStartMediaTime
            if elapsed >= perfBenchProfile.durationSeconds {
                perfBenchFinished = true
                isPerfBenchGesture = false
                forceFlushPerfBenchTrace(mapPtr: mapPtr)
                Task { @MainActor [weak self] in
                    self?.syncLiveOrbitToBinding(force: true, nowMedia: CACurrentMediaTime())
                }
                return
            }
            let dt = min(
                max(perfBenchLastStepMediaTime > 0.0 ? (nowMedia - perfBenchLastStepMediaTime) : (1.0 / 120.0), 1.0 / 240.0),
                0.05
            )
            perfBenchLastStepMediaTime = nowMedia
            let cx = Double(max(view.bounds.width, 320.0)) * 0.5
            let cy = Double(max(view.bounds.height, 240.0)) * 0.5
            switch perfBenchProfile {
            case .airspaceTilt:
                // Hold the map still on each side of the gesture sequence to measure idle cost.
                guard elapsed >= 3.0, elapsed < perfBenchProfile.durationSeconds - 5 else {
                    if isPerfBenchGesture { isPerfBenchGesture = false }
                    return
                }
                isPerfBenchGesture = true
                let high = min(68.0, OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom))
                let target = high * (0.5 - 0.5 * cos((elapsed - 3.0) * .pi))
                var pose = MaplibreVisionOSGlobePose()
                if maplibre_visionos_orbit_globe(mapPtr, 0, target - activeOrbit.pitchDeg, high, &pose) {
                    applyGlobePose(pose, forceZeroBearing: true)
                }
            case .standard:
                isPerfBenchGesture = true
                stepStandardPerfBench(elapsed: elapsed, dt: dt, cx: cx, cy: cy, mapPtr: mapPtr)
            case .extreme:
                isPerfBenchGesture = true
                stepExtremePerfBench(elapsed: elapsed, dt: dt, cx: cx, cy: cy, mapPtr: mapPtr)
            case .tacEdge:
                if elapsed >= 12.0 {
                    if isPerfBenchGesture {
                        isPerfBenchGesture = false
                    }
                    return
                }
                isPerfBenchGesture = true
                stepTacEdgePerfBench(elapsed: elapsed, dt: dt, cx: cx, cy: cy, mapPtr: mapPtr)
            }
            perfBenchActiveFrames &+= 1
            perfBenchMinZoom = min(perfBenchMinZoom, activeOrbit.zoom)
            perfBenchMaxZoom = max(perfBenchMaxZoom, activeOrbit.zoom)
            perfBenchMaxPitchDeg = max(perfBenchMaxPitchDeg, activeOrbit.pitchDeg)
            noteInteractiveActivity()
        }

        private func stepStandardPerfBench(
            elapsed: Double,
            dt: Double,
            cx: Double,
            cy: Double,
            mapPtr: OpaquePointer
        ) {
            let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
            var outPose = MaplibreVisionOSGlobePose()
            if elapsed < 3.0 {
                let stepScale = pow(2.0, (6.5 / 3.0) * dt)
                if maplibre_visionos_zoom_globe(mapPtr, cx, cy, stepScale, 0.5, 18.0, maxPitch, false, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
            } else if elapsed < 6.0 {
                let t = elapsed - 3.0
                benchPan(mapPtr: mapPtr, cx: cx, cy: cy, dx: cos(t * 4.5) * 900.0 * dt, dy: sin(t * 3.2) * 750.0 * dt)
            } else if elapsed < 9.0 {
                let dPitch = (elapsed < 7.5 ? 48.0 : -36.0) * dt
                let dYaw = 55.0 * dt
                if maplibre_visionos_orbit_globe(mapPtr, dYaw, dPitch, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
            } else if elapsed < 12.0 {
                let stepScale = pow(2.0, (-7.0 / 3.0) * dt)
                if maplibre_visionos_zoom_globe(mapPtr, cx, cy, stepScale, 0.5, 18.0, maxPitch, false, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
            } else {
                let pitchErr = min(max(62.0 - activeOrbit.pitchDeg, -30.0 * dt), 90.0 * dt)
                if abs(pitchErr) > 1e-4, maplibre_visionos_orbit_globe(mapPtr, 25.0 * dt, pitchErr, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
                let osc = sin((elapsed - 12.0) * 4.0)
                let stepScale = pow(2.0, osc * 2.2 * dt)
                if maplibre_visionos_zoom_globe(mapPtr, cx, cy, stepScale, 0.5, 18.0, maxPitch, false, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
                benchPan(mapPtr: mapPtr, cx: cx, cy: cy, dx: 450.0 * dt, dy: -220.0 * dt)
            }
        }

        private func stepExtremePerfBench(
            elapsed: Double,
            dt: Double,
            cx: Double,
            cy: Double,
            mapPtr: OpaquePointer
        ) {
            var outPose = MaplibreVisionOSGlobePose()
            if elapsed < 2.5 {
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 14.2, maxRateZPerSec: 6.5, dt: dt)
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                let dPitch = min(max(78.0 - activeOrbit.pitchDeg, -45.0 * dt), 42.0 * dt)
                if maplibre_visionos_orbit_globe(mapPtr, 35.0 * dt, dPitch, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
            } else if elapsed < 6.0 {
                let t = elapsed - 2.5
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 14.0 + 0.5 * sin(t * 2.5), maxRateZPerSec: 3.5, dt: dt)
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                let targetPitch = min(maxPitch, 81.5) - 3.5 * (0.5 - 0.5 * cos(t * 3.0))
                let dPitch = min(max(targetPitch - activeOrbit.pitchDeg, -40.0 * dt), 40.0 * dt)
                if maplibre_visionos_orbit_globe(mapPtr, 150.0 * dt, dPitch, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
            } else if elapsed < 9.5 {
                let t = elapsed - 6.0
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 13.6, maxRateZPerSec: 4.0, dt: dt)
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                let dPitch = min(max(78.5 - activeOrbit.pitchDeg, -45.0 * dt), 45.0 * dt)
                if maplibre_visionos_orbit_globe(mapPtr, 95.0 * dt, dPitch, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
                benchPan(mapPtr: mapPtr, cx: cx, cy: cy, dx: cos(t * 3.8) * 1800.0 * dt, dy: sin(t * 2.7) * 1400.0 * dt)
            } else if elapsed < 12.5 {
                let targetZoom = elapsed < 11.0 ? 6.0 : 14.5
                let rate = elapsed < 11.0 ? 6.0 : 6.5
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: targetZoom, maxRateZPerSec: rate, dt: dt)
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                let dPitch = min(max(76.0 - activeOrbit.pitchDeg, -60.0 * dt), 60.0 * dt)
                if maplibre_visionos_orbit_globe(mapPtr, 110.0 * dt, dPitch, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
            } else if elapsed < 15.5 {
                let t = elapsed - 12.5
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 12.5, maxRateZPerSec: 5.0, dt: dt)
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                let targetPitch = sin(t * 3.5) >= 0.0 ? min(maxPitch, 81.5) : 18.0
                let dPitch = min(max(targetPitch - activeOrbit.pitchDeg, -120.0 * dt), 120.0 * dt)
                if maplibre_visionos_orbit_globe(mapPtr, 140.0 * dt, dPitch, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
                benchPan(mapPtr: mapPtr, cx: cx, cy: cy, dx: cos(t * 5.2) * 2200.0 * dt, dy: sin(t * 4.1) * 1700.0 * dt)
            } else {
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 15.2, maxRateZPerSec: 6.0, dt: dt)
                let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
                let dPitch = min(max(min(maxPitch, 81.5) - activeOrbit.pitchDeg, -55.0 * dt), 55.0 * dt)
                if maplibre_visionos_orbit_globe(mapPtr, 80.0 * dt, dPitch, maxPitch, &outPose) {
                    applyGlobePose(outPose, forceZeroBearing: false)
                }
                benchPan(mapPtr: mapPtr, cx: cx, cy: cy, dx: 1400.0 * dt, dy: -750.0 * dt)
            }
        }

        private func stepTacEdgePerfBench(
            elapsed: Double,
            dt: Double,
            cx: Double,
            cy: Double,
            mapPtr: OpaquePointer
        ) {
            if elapsed < 1.5 {
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 10.45, maxRateZPerSec: 1.5, dt: dt, northLocked: true, useEquatorialZoom: true)
            } else if elapsed < 3.0 {
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 10.20, maxRateZPerSec: 0.7, dt: dt, northLocked: true, useEquatorialZoom: true)
            } else if elapsed < 9.0 {
                // Sweep diagonally SW<->NE across Baltimore / Chesapeake Bay at eqZoom ~10.20 with brief 0.15s micro-pauses.
                let phase = (elapsed - 3.0).truncatingRemainder(dividingBy: 1.5)
                let (vx, vy): (Double, Double)
                if phase < 0.60 {
                    (vx, vy) = (-300.0, 220.0)
                } else if phase < 0.75 {
                    (vx, vy) = (0.0, 0.0)
                } else if phase < 1.35 {
                    (vx, vy) = (300.0, -220.0)
                } else {
                    (vx, vy) = (0.0, 0.0)
                }
                if abs(vx) > 0.0 || abs(vy) > 0.0 {
                    benchPan(mapPtr: mapPtr, cx: cx, cy: cy, dx: vx * dt, dy: vy * dt, northLocked: true)
                }
            } else if elapsed < 10.0 {
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 9.30, maxRateZPerSec: 0.9, dt: dt, northLocked: true, useEquatorialZoom: true)
            } else if elapsed < 11.0 {
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: 9.86, maxRateZPerSec: 0.9, dt: dt, northLocked: true, useEquatorialZoom: true)
                benchPan(mapPtr: mapPtr, cx: cx, cy: cy, dx: 240.0 * dt, dy: 0.0, northLocked: true)
            } else {
                let targetEq = 10.02 + 0.25 * sin((elapsed - 11.0) * 2.0 * .pi)
                benchZoomToward(mapPtr: mapPtr, cx: cx, cy: cy, targetZoom: targetEq, maxRateZPerSec: 1.6, dt: dt, northLocked: true, useEquatorialZoom: true)
            }
        }

        private func benchZoomToward(
            mapPtr: OpaquePointer,
            cx: Double,
            cy: Double,
            targetZoom: Double,
            maxRateZPerSec: Double,
            dt: Double,
            northLocked: Bool = false,
            useEquatorialZoom: Bool = false
        ) {
            let curZoom = useEquatorialZoom ? activeOrbit.equatorialZoom : activeOrbit.zoom
            let dz = min(max(targetZoom - curZoom, -maxRateZPerSec * dt), maxRateZPerSec * dt)
            guard abs(dz) > 1e-4 else { return }
            let stepScale = pow(2.0, dz)
            let maxPitch = OrbitCameraState.steepestPitch(forEquatorialZoom: activeOrbit.equatorialZoom)
            var outPose = MaplibreVisionOSGlobePose()
            if maplibre_visionos_zoom_globe(mapPtr, cx, cy, stepScale, 0.5, 18.0, maxPitch, northLocked, &outPose) {
                applyGlobePose(outPose, forceZeroBearing: northLocked)
            }
        }

        private func benchPan(
            mapPtr: OpaquePointer,
            cx: Double,
            cy: Double,
            dx: Double,
            dy: Double,
            northLocked: Bool = false
        ) {
            var lat = 0.0
            var lon = 0.0
            var elev = 0.0
            let anchored = maplibre_visionos_screen_to_ground(mapPtr, cx, cy, &lat, &lon, &elev)
            var outPose = MaplibreVisionOSGlobePose()
            var held = false
            if maplibre_visionos_pan_globe(mapPtr, anchored, lat, lon, elev, cx, cy, cx + dx, cy + dy, northLocked, anchored, &outPose, &held) {
                applyGlobePose(outPose, forceZeroBearing: northLocked)
            }
        }

        private func forceFlushPerfBenchTrace(mapPtr: OpaquePointer) {
            let summaryObj: [String: Any] = [
                "bench_site": perfBenchSite?.name ?? "KEWR",
                "bench_profile": perfBenchProfile.rawValue,
                "min_zoom": perfBenchMinZoom < 90.0 ? perfBenchMinZoom : activeOrbit.zoom,
                "max_zoom": max(perfBenchMaxZoom, activeOrbit.zoom),
                "max_pitch_deg": max(perfBenchMaxPitchDeg, activeOrbit.pitchDeg),
                "duration_s": perfBenchProfile.durationSeconds,
                "bench_frames": perfBenchActiveFrames,
            ]
            exportPerfTraceIfDue(mapPtr: mapPtr, force: true)
            Self.perfWriteQueue.async {
                if let url = Self.perfDocumentsUrl("perf_bench_summary.json"),
                   let data = try? JSONSerialization.data(withJSONObject: summaryObj, options: [.prettyPrinted, .sortedKeys]) {
                    try? data.write(to: url, options: .atomic)
                }
                NSLog("[FlightDeckPerfBench] FLIGHTDECK_PERF_BENCH_DONE")
            }
        }
        #endif

        private static func estimatedPixelsPerInch(for view: MTKView) -> Double {
            #if canImport(UIKit)
            let idiom = UIDevice.current.userInterfaceIdiom
            if idiom == .phone {
                return 460.0
            }
            let screen = view.window?.screen ?? UIScreen.main
            let nativeMax = max(screen.nativeBounds.width, screen.nativeBounds.height)
            let nativeMin = min(screen.nativeBounds.width, screen.nativeBounds.height)
            let ptMin = min(screen.bounds.width, screen.bounds.height)
            if idiom == .pad {
                if abs(nativeMax - 2266.0) <= 20.0 || (ptMin <= 750.0 && nativeMin <= 1500.0) {
                    return 326.0
                }
                return 264.0
            }
            return 264.0
            #else
            return 220.0
            #endif
        }

        private func currentSymbologyScale(
            for view: MTKView,
            layers: PadLayerConfiguration
        ) -> MapSymbologyScaleProfile {
            let screen = view.window?.windowScene?.screen ?? view.window?.screen ?? UIScreen.main
            let screenBounds = screen.bounds.size
            let w = Double(screenBounds.width > 64 ? screenBounds.width : 1210.0)
            let h = Double(screenBounds.height > 64 ? screenBounds.height : 834.0)
            let rawScale = screen.scale > 0 ? screen.scale : view.traitCollection.displayScale
            let backing = min(max(Double(rawScale > 0 ? rawScale : 2.0), 1.0), 3.0)
            let ppi = Self.estimatedPixelsPerInch(for: view)
            return MapSymbologyScaleProfile.compute(
                viewportWidthPt: w,
                viewportHeightPt: h,
                pixelsPerInch: ppi,
                backingScale: backing,
                viewingDistanceMm: 0.0,
                userScale: layers.symbolScalePreset.multiplier
            )
        }

        private func canApplyLayerChangeInPlace(
            from old: PadLayerConfiguration,
            to new: PadLayerConfiguration
        ) -> Bool {
            guard old != new else { return false }
            guard old.resolvedStylePreset() == new.resolvedStylePreset() else { return false }
            let chartChanged = old.aeroChart != new.aeroChart || old.chartOpacity != new.chartOpacity
            if chartChanged {
                guard loadedChartOnMap != .none else { return false }
                guard new.aeroChart == .none || new.aeroChart == loadedChartOnMap else { return false }
            }
            var normalized = old
            normalized.aeroChart = new.aeroChart
            normalized.chartOpacity = new.chartOpacity
            normalized.svsTerrainMode = new.svsTerrainMode
            normalized.svsBuildings3D = new.svsBuildings3D
            normalized.weather = new.weather
            normalized.flightCategories = new.flightCategories
            normalized.weatherAdvisories = new.weatherAdvisories
            normalized.weatherRadar = new.weatherRadar
            normalized.windsAloft = new.windsAloft
            return normalized == new
        }

        private func refreshCachedSectionalPathsIfNeeded(referenceUtc: Date) -> [String] {
            let storeRev = parent.controller.dataPackStore.sectionalSheetRevision
            let dayKey = Int(floor(referenceUtc.timeIntervalSince1970 / 86_400.0))
            if cachedSectionalRev != storeRev || cachedSectionalDayKey != dayKey {
                cachedSectionalRev = storeRev
                cachedSectionalDayKey = dayKey
                cachedInstalledSectionalPaths = parent.controller.dataPackStore.installedSectionalSheetPaths(at: referenceUtc)
                cachedDrapeManifestUrl = ChartsetManifestWriter.manifestUrl(forPaths: cachedInstalledSectionalPaths)
            }
            return cachedInstalledSectionalPaths
        }

        private func selectDrapedSectionalManifestUrl(
            referenceUtc: Date,
            wants3DTerrain: Bool,
            chart: EarthAeroChart,
            packs: ResolvedAeroPackSet?
        ) -> String? {
            let _ = refreshCachedSectionalPathsIfNeeded(referenceUtc: referenceUtc)
            guard wants3DTerrain, chart == .usVfr, packs?.vfrSectional == nil else { return nil }
            return cachedDrapeManifestUrl
        }

        private func resizeExistingMapInPlace(
            _ existing: OpaquePointer,
            width: UInt32,
            height: UInt32,
            effectiveRatio: Double,
            for view: MTKView
        ) -> Bool {
            guard maplibre_visionos_resize(existing, width, height, Float(effectiveRatio)) else {
                return false
            }
            self.mapPixelWidth = width
            self.mapPixelHeight = height
            self.mapPixelRatio = effectiveRatio
            Self.syncBackingScaleAndDrawable(width: width, height: height, for: view)
            noteInteractiveActivity()
            return true
        }

        private func sheetsForMap(
            drapedUrl: String?, body: CelestialBody, layers: PadLayerConfiguration, referenceUtc: Date
        ) -> MapSheets {
            let revisions = parent.controller.dataPackStore.chartSetRevisions
            let terrainRevision = (revisions[.terrainGlobal] ?? 0) &+ (revisions[.terrainRegions] ?? 0)
            let isFlat = body.isEarthWgs84 && layers.aeroChart == .usVfr && !layers.terrain3D
            return MapSheets(
                drapedUrl: drapedUrl,
                flatPaths: isFlat ? refreshCachedSectionalPathsIfNeeded(referenceUtc: referenceUtc) : [],
                terrainRevision: terrainRevision,
                terrainMaxZoom: AeroChartTileProxy.shared.terrainMaxZoom()
            )
        }

        /// Draws the map from `next`. All that is on it stays while the new charts come. Returns false if only
        /// another map can show them.
        private func bringSheets(_ next: MapSheets, onto map: OpaquePointer, layers: PadLayerConfiguration) -> Bool {
            guard let shown = configuredSheets else { return false }
            guard case .charts(let drapedUrl, let flatPaths) = shown.change(to: next) else { return false }
            if let drapedUrl {
                let source = EarthStyleBuilder.drapedSectionalSource(manifestUrl: drapedUrl)
                guard let json = try? JSONSerialization.data(withJSONObject: source),
                      let text = String(data: json, encoding: .utf8),
                      maplibre_visionos_set_raster_source(map, EarthStyleBuilder.drapedSectionalSourceId, text)
                else { return false }
            }
            if let flatPaths, !drawFlatSheets(flatPaths, on: map, layers: layers) { return false }
            configuredSheets = shown.replaced(by: next)
            if drapedUrl != nil || flatPaths != nil { noteInteractiveActivity() }
            return true
        }

        private func drawFlatSheets(_ paths: [String], on map: OpaquePointer, layers: PadLayerConfiguration) -> Bool {
            let layerId = EarthStyleBuilder.nativeSectionalLayerId
            guard ChartpackLayerFFI.add(map: map, layerId: layerId, paths: paths) else { return false }
            return maplibre_visionos_set_chartpack_opacity(map, layerId, Float(min(max(layers.chartOpacity, 0.25), 1.0)))
        }

        private func ensureMapConfigured(width: UInt32, height: UInt32, for view: MTKView) {
            guard width > 0, height > 0, view.bounds.width > 1.0, view.bounds.height > 1.0 else {
                return
            }
            let desiredBody = parent.controller.celestialBody
            let refUtc = parent.controller.dataPackStore.referenceUtcOverride ?? Date()
            // Keep terrain continuously enabled across 0° nadir through 82° oblique so tiling and
            // draped Retina charts never flush caches or snap elevations on tilt.
            let svsNeedsTerrainSurface = (parent.primaryMode == .svs && parent.layers.svsTerrainMode != .mapChart)
            let wants3DTerrain = parent.layers.terrain3D || svsNeedsTerrainSurface
            var desiredLayers = parent.layers
            desiredLayers.terrain3D = wants3DTerrain
            let desiredPacks: ResolvedAeroPackSet? = desiredBody.isEarthWgs84 ? currentResolvedPacks() : nil
            let desiredDrapeSectionalManifestUrl = desiredBody.isEarthWgs84
                ? selectDrapedSectionalManifestUrl(
                    referenceUtc: refUtc,
                    wants3DTerrain: wants3DTerrain,
                    chart: desiredLayers.aeroChart,
                    packs: desiredPacks
                )
                : nil
            let desiredRouteRev = parent.controller.routeOverlayRevision
            let desiredRunwayRev = parent.controller.runwayOverlayRevision
            let desiredPlateRev = parent.controller.plateOverlayRevision
            let desiredSheets = sheetsForMap(
                drapedUrl: desiredDrapeSectionalManifestUrl, body: desiredBody, layers: desiredLayers, referenceUtc: refUtc
            )
            let scaleProfile = currentSymbologyScale(for: view, layers: desiredLayers)
            currentSymbologyProfile = scaleProfile
            let boundsW = Double(max(view.bounds.width, 1.0))
            let effectiveRatio = min(max(Double(width) / boundsW, 0.5), 3.0)
            let needsInPlaceResize = (width != mapPixelWidth)
                || (height != mapPixelHeight)
                || abs(effectiveRatio - mapPixelRatio) > 0.005
            let scaleChanged = configuredSymbologyScale.map {
                abs($0.adaptiveScale - scaleProfile.adaptiveScale) > 0.02
            } ?? true

            if let existing = mapPtr,
               configuredBody == desiredBody,
               desiredBody.isEarthWgs84,
               let previousLayers = configuredLayers,
               configuredPackSet == desiredPacks,
               !scaleChanged,
               canApplyLayerChangeInPlace(from: previousLayers, to: desiredLayers),
               bringSheets(desiredSheets, onto: existing, layers: desiredLayers),
               (!needsInPlaceResize || resizeExistingMapInPlace(existing, width: width, height: height, effectiveRatio: effectiveRatio, for: view)) {
                let svsTerrainActive = isSvsTerrainActive(layers: desiredLayers)
                let targetOpacity = (svsTerrainActive || desiredLayers.aeroChart == .none)
                    ? 0.0
                    : min(max(desiredLayers.chartOpacity, 0.25), 1.0)
                let layerIds = EarthStyleBuilder.chartLayerIds(
                    for: loadedChartOnMap,
                    resolvedPacks: desiredPacks ?? currentResolvedPacks(),
                    hasDrapedSectional: configuredSheets?.drapedUrl != nil
                )
                for layerId in layerIds where layerId != "vfr-terminal-drape" {
                    layerId.withCString { layerCStr in
                        _ = maplibre_visionos_set_layer_opacity(existing, layerCStr, targetOpacity)
                    }
                }
                if svsTerrainActive {
                    "vfr-terminal-drape".withCString { layerCStr in
                        _ = maplibre_visionos_set_layer_opacity(existing, layerCStr, 0.0)
                    }
                    appliedVfrTerminalOpacity = 0.0
                } else {
                    syncVfrTerminalVisibility(
                        mapPtr: existing,
                        equatorialZoom: activeOrbit.equatorialZoom,
                        layers: desiredLayers,
                        packs: desiredPacks
                    )
                }
                EarthStyleBuilder.nativeSectionalLayerId.withCString { layerCStr in
                    _ = maplibre_visionos_set_chartpack_opacity(existing, layerCStr, Float(targetOpacity))
                }
                configuredLayers = desiredLayers
                syncSvsPresentationIfNeeded(
                    mapPtr: existing,
                    desiredBody: desiredBody,
                    layers: desiredLayers,
                    packs: desiredPacks,
                    ownship: parent.controller.latestFrame?.ownship,
                    nowMedia: CACurrentMediaTime(),
                    force: false
                )
                noteInteractiveActivity()
                _ = syncTracksIfNeeded(mapPtr: existing)
                if configuredPlateRevision != desiredPlateRev {
                    syncPlateOverlayInPlace(mapPtr: existing)
                    configuredPlateRevision = desiredPlateRev
                }
                syncAeroNavPointsIfNeeded(
                    mapPtr: existing,
                    desiredBody: desiredBody,
                    desiredLayers: desiredLayers,
                    desiredPacks: desiredPacks,
                    viewport: view.bounds.size
                )
                syncEnrouteAirwaysIfNeeded(
                    mapPtr: existing,
                    desiredBody: desiredBody,
                    desiredLayers: desiredLayers,
                    desiredPacks: desiredPacks,
                    viewport: view.bounds.size
                )
                syncBriefingHazardsIfNeeded(mapPtr: existing, desiredBody: desiredBody)
                syncInspectedAirspaceIfNeeded(mapPtr: existing, desiredBody: desiredBody)
                syncSelectedPlaceIfNeeded(mapPtr: existing)
                syncWeatherIfNeeded(
                    mapPtr: existing,
                    desiredBody: desiredBody,
                    desiredLayers: desiredLayers,
                    viewport: view.bounds.size
                )
                return
            }

            if let existing = mapPtr,
               configuredBody == desiredBody,
               configuredLayers == desiredLayers,
               configuredPackSet == desiredPacks,
               !scaleChanged,
               bringSheets(desiredSheets, onto: existing, layers: desiredLayers),
               (!needsInPlaceResize || resizeExistingMapInPlace(existing, width: width, height: height, effectiveRatio: effectiveRatio, for: view)) {
                // Live in-place GeoJSON, ImageSource, and native GPU track updates (<0.2 ms) — NEVER destroy or reload map tiles!
                _ = syncTracksIfNeeded(mapPtr: existing)
                configuredRouteRevision = desiredRouteRev
                configuredPrimaryMode = parent.primaryMode

                let orb = activeOrbit
                let refLat = (parent.primaryMode == .map)
                    ? orb.latitude
                    : (parent.controller.latestFrame?.ownship.latitudeDeg ?? orb.latitude)
                let refLon = (parent.primaryMode == .map)
                    ? orb.longitude
                    : (parent.controller.latestFrame?.ownship.longitudeDeg ?? orb.longitude)
                let hasAeroWaypoints = desiredLayers.aeroNavOverlay && desiredPacks?.waypoints != nil
                let runwayQueryZoomThreshold = hasAeroWaypoints ? 8.5 : 6.0
                let isCloseRunwayZoom = orb.zoom >= 11.5
                let runwayMovedFar: Bool = {
                    guard orb.zoom >= runwayQueryZoomThreshold else { return false }
                    if isCloseRunwayZoom != lastRunwayCloseZoom { return true }
                    guard lastRunwayFetchLat.isFinite, lastRunwayFetchLon.isFinite else { return true }
                    return RouteLegMetrics.between(
                        lat1Deg: lastRunwayFetchLat, lon1Deg: lastRunwayFetchLon,
                        lat2Deg: refLat, lon2Deg: refLon
                    ).distanceMeters > 35_000.0
                }()

                if configuredRunwayRevision != desiredRunwayRev || (desiredBody.isEarthWgs84 && desiredLayers.airportSurface && desiredLayers.airportRunways && runwayMovedFar) {
                    configuredRunwayRevision = desiredRunwayRev
                    enqueueRunwaysRefresh(
                        mapPtr: existing,
                        desiredBody: desiredBody,
                        desiredLayers: desiredLayers,
                        refLat: refLat,
                        refLon: refLon
                    )
                }
                if configuredPlateRevision != desiredPlateRev {
                    syncPlateOverlayInPlace(mapPtr: existing)
                    configuredPlateRevision = desiredPlateRev
                }
                syncAeroNavPointsIfNeeded(
                    mapPtr: existing,
                    desiredBody: desiredBody,
                    desiredLayers: desiredLayers,
                    desiredPacks: desiredPacks,
                    viewport: view.bounds.size
                )
                syncEnrouteAirwaysIfNeeded(
                    mapPtr: existing,
                    desiredBody: desiredBody,
                    desiredLayers: desiredLayers,
                    desiredPacks: desiredPacks,
                    viewport: view.bounds.size
                )
                syncBriefingHazardsIfNeeded(mapPtr: existing, desiredBody: desiredBody)
                syncInspectedAirspaceIfNeeded(mapPtr: existing, desiredBody: desiredBody)
                syncSelectedPlaceIfNeeded(mapPtr: existing)
                syncWeatherIfNeeded(
                    mapPtr: existing,
                    desiredBody: desiredBody,
                    desiredLayers: desiredLayers,
                    viewport: view.bounds.size
                )
                return
            }

            if let existing = mapPtr {
                currentMapGeneration &+= 1
                geoJsonPipeline.invalidate(generation: currentMapGeneration)
                if let commandQueue, let fence = commandQueue.makeCommandBuffer() {
                    fence.commit()
                    fence.waitUntilCompleted()
                }
                maplibre_visionos_destroy(existing)
                mapPtr = nil
                // The next map can get the same address, and would then pass for the one drawn last.
                lastRenderedMapPtr = nil
                loadedChartOnMap = .none
                lastUploadedGeoJsonBySource.removeAll()
                lastAppliedLayerVisibility.removeAll()
                lastInspectedAirspaceGeoJson = ""
                shownSelectedPlace = nil
                lastTrackSceneInputsKey = nil
                lastUploadedTrackScene = nil
                lastQuantizedSkyKey = nil
                appliedSvsPresentationKey = nil
                lastSvsRampUpdateMediaTime = -100.0
                lastOverlayTelemetryKey = nil
                lastOverlayViewportSize = .zero
                lastOverlayScaleProfile = nil
                lastBeaconSplitTier = 0
                _ = AeroChartTileProxy.shared.recycleListener()
            }

            let initOrbit = activeOrbit
            let centerLat = (parent.primaryMode == .map)
                ? initOrbit.latitude
                : (parent.controller.latestFrame?.ownship.latitudeDeg ?? initOrbit.latitude)
            let centerLon = (parent.primaryMode == .map)
                ? initOrbit.longitude
                : (parent.controller.latestFrame?.ownship.longitudeDeg ?? initOrbit.longitude)
            let runwaysGeoJson = (desiredBody.isEarthWgs84 && desiredLayers.airportSurface && desiredLayers.airportRunways)
                ? parent.controller.runwaysGeoJson(
                    centerLatitudeDeg: centerLat,
                    centerLongitudeDeg: centerLon,
                    radiusKm: 130.0
                )
                : EarthStyleBuilder.emptyFeatureCollection
            cachedAirportLabels = []
            lastRunwayFetchLat = centerLat
            lastRunwayFetchLon = centerLon
            let trafficGeoJson = EarthStyleBuilder.emptyFeatureCollection
            let (aeroNavGeoJson, airportBeaconsGeoJson) = buildInitialAeroNavAndBeaconsGeoJson(
                desiredBody: desiredBody,
                desiredLayers: desiredLayers,
                desiredPacks: desiredPacks,
                drapedSectionalManifestUrl: desiredDrapeSectionalManifestUrl,
                centerLat: centerLat,
                centerLon: centerLon,
                viewport: view.bounds.size
            )
            let airwaysGeoJson = buildInitialEnrouteAirwaysGeoJson(
                desiredBody: desiredBody,
                desiredLayers: desiredLayers,
                desiredPacks: desiredPacks,
                centerLat: centerLat,
                centerLon: centerLon,
                viewport: view.bounds.size
            )

            let graphicTfrGeoJson = parent.controller.graphicTfrGeoJson
            let briefingRev = parent.controller.briefingOverlayRevision
            let briefingGeoJson = desiredBody.isEarthWgs84
                ? parent.controller.briefingHazardsGeoJson()
                : EarthStyleBuilder.emptyFeatureCollection
            let airmassRev = parent.controller.airmassOverlayRevision
            let weatherStationsGeoJson = (desiredBody.isEarthWgs84 && desiredLayers.weather && desiredLayers.flightCategories)
                ? parent.controller.airmassStationsGeoJson()
                : EarthStyleBuilder.emptyFeatureCollection
            let initAirborne = (parent.controller.latestFrame?.ownship.groundSpeedKt ?? 0.0) >= 35.0
            let weatherAdvisoriesGeoJson = (desiredBody.isEarthWgs84 && desiredLayers.weather && desiredLayers.weatherAdvisories)
                ? parent.controller.airmassAdvisoriesGeoJson(
                    zoom: initOrbit.zoom,
                    hasPinnedPlate: parent.controller.pinnedMapPlate != nil && parent.controller.pinnedPlateVisible,
                    allAltitudes: false,
                    airborneStage: initAirborne
                )
                : EarthStyleBuilder.emptyFeatureCollection

            let styleJson = desiredBody.isEarthWgs84
                ? EarthStyleBuilder.buildEarthStyleJson(
                    config: desiredLayers,
                    resolvedPacks: desiredPacks ?? currentResolvedPacks(),
                    referenceUtcOverride: parent.controller.dataPackStore.referenceUtcOverride,
                    installedSectionalPaths: refreshCachedSectionalPathsIfNeeded(referenceUtc: refUtc),
                    installedTerrainPaths: parent.controller.dataPackStore.installedTerrainPaths(at: refUtc),
                    initialPrimaryMode: parent.primaryMode,
                    runwaysGeoJson: runwaysGeoJson,
                    trafficGeoJson: trafficGeoJson,
                    aeroNavGeoJson: aeroNavGeoJson,
                    airportBeaconsGeoJson: airportBeaconsGeoJson,
                    enrouteAirwaysGeoJson: airwaysGeoJson,
                    briefingHazardsGeoJson: briefingGeoJson,
                    graphicTfrGeoJson: graphicTfrGeoJson,
                    weatherStationsGeoJson: weatherStationsGeoJson,
                    weatherAdvisoriesGeoJson: weatherAdvisoriesGeoJson,
                    drapedSectionalManifestUrl: desiredDrapeSectionalManifestUrl,
                    pinnedPlate: parent.controller.pinnedMapPlate,
                    pinnedPlateVisible: parent.controller.pinnedPlateVisible,
                    pinnedPlateOpacity: parent.controller.pinnedPlateOpacity,
                    scaleProfile: scaleProfile
                )
                : EarthStyleBuilder.buildPlanetaryStyleJson(
                    for: desiredBody,
                    aeroNavGeoJson: aeroNavGeoJson,
                    scaleProfile: scaleProfile
                )

            let cacheUrl = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
            let cachePath = cacheUrl?.appendingPathComponent("maplibre-pad-cache-\(desiredBody.rawValue)").path
                ?? NSTemporaryDirectory()
            try? FileManager.default.createDirectory(atPath: cachePath, withIntermediateDirectories: true)

            let created: OpaquePointer? = styleJson.withCString { styleCStr in
                cachePath.withCString { cacheCStr in
                    maplibre_visionos_create(styleCStr, width, height, cacheCStr)
                }
            }
            guard let created else { return }

            if !desiredSheets.flatPaths.isEmpty {
                let added = drawFlatSheets(desiredSheets.flatPaths, on: created, layers: desiredLayers)
                NSLog("[chartpack] native Sectional layer %@ (%d sheets)", added ? "added" : "FAILED to open",
                      desiredSheets.flatPaths.count)
            }
            CdtiSpriteProvider.register(on: created)
            BriefingSpriteProvider.register(on: created)
            for pattern in FlightDeckAeroStyleLayers.airspacePatterns() {
                pattern.name.withCString { nameCStr in
                    pattern.rgba.withUnsafeBytes { raw in
                        if let base = raw.bindMemory(to: UInt8.self).baseAddress {
                            _ = maplibre_visionos_add_image(
                                created,
                                nameCStr,
                                UInt32(pattern.width),
                                UInt32(pattern.height),
                                base,
                                pattern.pixelRatio,
                                pattern.sdf
                            )
                        }
                    }
                }
            }
            maplibre_visionos_set_opaque_environment(created, false)
            maplibre_visionos_set_pixel_ratio(created, effectiveRatio)

            let bodyParams = parent.controller.bodyParameters
            maplibre_visionos_set_body(
                created,
                bodyParams.renderRadiusMeters,
                bodyParams.highestGroundMeters,
                bodyParams.lowestGroundMeters
            )

            self.mapPtr = created
            self.configuredBody = desiredBody
            self.configuredLayers = desiredLayers
            self.configuredSheets = desiredSheets
            self.loadedChartOnMap = desiredBody.isEarthWgs84 ? desiredLayers.aeroChart : .none
            self.configuredPackSet = desiredPacks
            self.vfrTerminalActive = activeOrbit.equatorialZoom >= EarthStyleBuilder.vfrTerminalEnterEquatorialZoom
            self.appliedVfrTerminalOpacity = -1.0
            self.appliedSvsPresentationKey = nil
            self.lastSvsRampUpdateMediaTime = -100.0
            syncVfrTerminalVisibility(
                mapPtr: created,
                equatorialZoom: activeOrbit.equatorialZoom,
                layers: desiredLayers,
                packs: desiredPacks
            )
            // Only a style that was just built has these states. Filled in for a running map, the
            // record would claim changes that nobody made, and a layer switched on would stay off.
            self.lastAppliedLayerVisibility = desiredBody.isEarthWgs84
                ? EarthStyleBuilder.initialSvsLayerVisibility(config: desiredLayers, primaryMode: parent.primaryMode)
                : [:]
            syncSvsPresentationIfNeeded(
                mapPtr: created,
                desiredBody: desiredBody,
                layers: desiredLayers,
                packs: desiredPacks,
                ownship: parent.controller.latestFrame?.ownship,
                nowMedia: CACurrentMediaTime(),
                force: true
            )
            self.configuredPrimaryMode = parent.primaryMode
            self.configuredSymbologyScale = scaleProfile
            self.configuredRouteRevision = desiredRouteRev
            self.configuredRunwayRevision = desiredRunwayRev
            self.configuredPlateRevision = desiredPlateRev
            let initPinned = parent.controller.pinnedMapPlate
            self.lastSyncedPlateUrl = (initPinned?.pngFileUrl ?? GeoPdfPlateRenderer.placeholderTransparentPngUrl()).absoluteString
            self.lastSyncedPlateCorners = (initPinned?.cornersLonLat.count == 8)
                ? initPinned?.cornersLonLat
                : EarthStyleBuilder.defaultPlateCornersFlat
            self.weatherSync.reset()
            self.lastRunwayCloseZoom = activeOrbit.zoom >= 11.5
            self.lastUploadedGeoJsonBySource = [
                "airport_runways": runwaysGeoJson,
                "aero_nav_points": aeroNavGeoJson,
                "airport_beacons": airportBeaconsGeoJson,
                "enroute_airways": airwaysGeoJson,
            ]
            if desiredBody.isEarthWgs84 {
                self.lastUploadedGeoJsonBySource[EarthStyleBuilder.briefingHazardsSourceId] = briefingGeoJson
                self.lastUploadedGeoJsonBySource[EarthStyleBuilder.graphicTfrSourceId] = graphicTfrGeoJson
                self.lastUploadedGeoJsonBySource[EarthStyleBuilder.weatherStationsSourceId] = weatherStationsGeoJson
                self.lastUploadedGeoJsonBySource[EarthStyleBuilder.weatherAdvisoriesSourceId] = weatherAdvisoriesGeoJson
            }
            self.configuredBriefingRevision = briefingRev
            self.configuredAirmassRevision = airmassRev
            self.currentMapGeneration &+= 1
            if desiredBody.isEarthWgs84,
               desiredLayers.airportSurface,
               desiredLayers.airportRunways,
               runwaysGeoJson != EarthStyleBuilder.emptyFeatureCollection {
                let labelGen = self.currentMapGeneration
                let labelJson = runwaysGeoJson
                Task.detached(priority: .userInitiated) { [weak self] in
                    let labels = Self.extractAirportLabels(from: labelJson)
                    await MainActor.run {
                        guard let self,
                              self.currentMapGeneration == labelGen,
                              self.lastUploadedGeoJsonBySource["airport_runways"] == labelJson else {
                            return
                        }
                        self.cachedAirportLabels = labels
                        self.noteInteractiveActivity()
                    }
                }
            }
            self.geoJsonPipeline.reset(
                generation: self.currentMapGeneration,
                initialJsonBySource: self.lastUploadedGeoJsonBySource
            )
            self.lastAvailableMemSyncMediaTime = -100.0
            #if FLIGHTDECK_PERF_TRACE
            if perfBenchMapInitMediaTime < 0.0 {
                self.perfBenchMapInitMediaTime = CACurrentMediaTime()
            }
            self.perfTraceFrameCounter = 0
            if perfTraceEnabled {
                Self.resetPerfFiles()
                maplibre_visionos_trace_enable(created, 240)
            }
            #endif
            #if os(iOS) || os(visionOS)
            maplibre_visionos_set_available_memory(created, UInt64(os_proc_available_memory()))
            #endif
            self.mapPixelWidth = width
            self.mapPixelHeight = height
            self.mapPixelRatio = effectiveRatio
            self.needsInitialStarUpload = true
            self.lastQuantizedSkyKey = nil
            self.lastSkySyncMediaTime = -100.0
            self.lastTrackSceneInputsKey = nil
            self.lastUploadedTrackScene = nil
            _ = syncTracksIfNeeded(mapPtr: created)

            if let rawQueue = maplibre_visionos_command_queue(created),
               let mtlQueue = Unmanaged<AnyObject>.fromOpaque(rawQueue).takeUnretainedValue() as? MTLCommandQueue {
                self.commandQueue = mtlQueue
                view.device = mtlQueue.device
                if let metalLayer = view.layer as? CAMetalLayer {
                    metalLayer.contentsGravity = .center
                    metalLayer.presentsWithTransaction = true
                }
                Self.syncBackingScaleAndDrawable(width: width, height: height, for: view)
            }
            let hasAero =
                parent.layers.hasActiveAeroChart
                && parent.controller.celestialBody.isEarthWgs84
                && !isSvsTerrainActive(layers: parent.layers)
            syncCelestialSkyAndStarfield(mapPtr: created, hasAero: hasAero)
            noteInteractiveActivity()
        }

        private static func chartStyleCode(for layers: PadLayerConfiguration) -> AeroChartStyleCode {
            guard layers.chartOpacity >= 0.35 else { return .base }
            return switch layers.aeroChart {
            case .none: .base
            case .usVfr: .vfrPaper
            case .ifrLow: .ifrLow
            case .ifrHigh: .ifrHigh
            }
        }

        private struct SurveyedAirportBeacon: Sendable {
            let latDeg: Double
            let lonDeg: Double
        }

        nonisolated private static let surveyedBeaconsByIdent: [String: SurveyedAirportBeacon] = {
            guard let url = Bundle.main.url(forResource: "airport_beacons", withExtension: "json"),
                  let data = try? Data(contentsOf: url),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let rows = obj["beacons"] as? [[String: Any]] else {
                return [:]
            }
            var map: [String: SurveyedAirportBeacon] = [:]
            map.reserveCapacity(rows.count * 2)
            for row in rows {
                guard let lat = row["lat"] as? Double,
                      let lon = row["lon"] as? Double else {
                    continue
                }
                let entry = SurveyedAirportBeacon(latDeg: lat, lonDeg: lon)
                if let icao = (row["icao_id"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
                   !icao.isEmpty {
                    map[icao] = entry
                }
                if let faa = (row["faa_id"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
                   !faa.isEmpty {
                    map[faa] = entry
                }
            }
            return map
        }()

        nonisolated private static func stripAttachedBeaconToken(from iconId: String) -> String {
            let hasAeroPrefix = iconId.hasPrefix("aero:")
            let raw = hasAeroPrefix ? String(iconId.dropFirst(5)) : iconId
            var parts = raw.split(separator: "_", omittingEmptySubsequences: false).map(String.init)
            if parts.count >= 4, parts[0] == "apt" {
                var removed = false
                parts = parts.enumerated().compactMap { idx, tok in
                    if idx >= 3, !removed, tok == "b" {
                        removed = true
                        return nil
                    }
                    return tok
                }
            }
            let rebuilt = parts.joined(separator: "_")
            return hasAeroPrefix ? "aero:\(rebuilt)" : rebuilt
        }

        nonisolated private static func stableBeaconFeatureId(_ key: String) -> UInt64 {
            var hash: UInt64 = 0xcbf2_9ce4_8422_2325
            for byte in key.utf8 {
                hash ^= UInt64(byte)
                hash = hash &* 0x0100_0000_01b3
            }
            return (hash & 0x001F_FFFF_FFFF_FFFF) | 1
        }

        private static let aeroNavSpanGrowth = 1.35
        private static let aeroNavZoomCutoffs: [Double] = [3.45, 5.0, 6.5, 8.2, 9.8, 11.5]
        /// The first band with fixes on the map.
        private static let aeroNavFixBand = 5
        private static let aeroNavBandQueryZooms: [Double] = [3.0, 4.3, 5.8, 7.4, 9.0, 10.6, 12.2]

        private static func aeroNavZoomBand(for zoom: Double, previousBand: Int? = nil) -> Int {
            let z = min(max(zoom.isFinite ? zoom : 4.0, 0.5), 16.0)
            var raw = 0
            for cutoff in aeroNavZoomCutoffs {
                if z >= cutoff {
                    raw += 1
                }
            }
            if let prev = previousBand, prev >= 0, prev <= aeroNavZoomCutoffs.count, abs(raw - prev) == 1 {
                if prev == 0 && raw == 1 {
                    // Enter band 1 immediately at 3.45 so airports preload before aero-point-* layers fade in at 3.5.
                    return 1
                }
                if prev == 1 && raw == 0 {
                    // Keep band 1 alive down to 3.15 (-0.30 below 3.45) to prevent flicker near zoom 3.5.
                    return (z < 3.15) ? 0 : 1
                }
                let boundary = (raw > prev) ? aeroNavZoomCutoffs[prev] : aeroNavZoomCutoffs[raw]
                if abs(z - boundary) < 0.35 {
                    return prev
                }
            }
            return raw
        }

        private static func aeroNavQueryZoom(forBand band: Int) -> Double {
            let clamped = min(max(band, 0), aeroNavBandQueryZooms.count - 1)
            return aeroNavBandQueryZooms[clamped]
        }

        private static func nextBeaconSplitTier(for zoom: Double, previousTier: Int) -> Int {
            switch previousTier {
            case 0:
                if zoom >= 11.65 { return 2 }
                if zoom >= 9.35 { return 1 }
                return 0
            case 1:
                if zoom >= 11.65 { return 2 }
                if zoom <= 9.05 { return 0 }
                return 1
            default:
                if zoom <= 9.05 { return 0 }
                if zoom <= 11.35 { return 1 }
                return 2
            }
        }

        nonisolated private static func splitPhysicalBeacons(
            from aeroNavGeoJson: String,
            beaconSplitTier: Int
        ) -> (pointsGeoJson: String, beaconsGeoJson: String) {
            guard beaconSplitTier >= 1,
                  let data = aeroNavGeoJson.data(using: .utf8),
                  var root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  var features = root["features"] as? [[String: Any]] else {
                return (aeroNavGeoJson, EarthStyleBuilder.emptyFeatureCollection)
            }

            var beaconFeatures: [[String: Any]] = []
            var didModifyPoints = false
            for idx in features.indices {
                guard var props = features[idx]["properties"] as? [String: Any],
                      (props["kind"] as? String) == "airport",
                      let ident = (props["ident"] as? String)?.uppercased() else {
                    continue
                }
                let useTrueRunway = (props["use_true_runway"] as? Bool) ?? false
                let hasBeacon = (props["has_beacon"] as? Bool) ?? false
                let surveyed = surveyedBeaconsByIdent[ident]

                let emitTrueRunwayBeacon = useTrueRunway && hasBeacon
                let emitDetachedBeacon = (beaconSplitTier >= 2 && surveyed != nil)
                guard emitTrueRunwayBeacon || emitDetachedBeacon else {
                    continue
                }

                let rawIconId = (props["icon_id"] as? String) ?? ""
                if !useTrueRunway && emitDetachedBeacon {
                    let strippedIcon = stripAttachedBeaconToken(from: rawIconId)
                    if strippedIcon != rawIconId {
                        props["icon_id"] = strippedIcon
                        if let rawSymId = props["symbol_id"] as? String {
                            props["symbol_id"] = stripAttachedBeaconToken(from: rawSymId)
                        }
                        features[idx]["properties"] = props
                        didModifyPoints = true
                    }
                }

                let coords = (features[idx]["geometry"] as? [String: Any])?["coordinates"] as? [Double]
                let arpLon = coords?.first ?? (props["lon"] as? Double)
                let northLat = props["beacon_north_lat"] as? Double
                let (bcnLon, bcnLat): (Double, Double)
                if let surveyed {
                    bcnLon = surveyed.lonDeg
                    bcnLat = surveyed.latDeg
                } else if let arpLon, let northLat {
                    bcnLon = arpLon
                    bcnLat = northLat
                } else {
                    continue
                }

                let isLightHalo = rawIconId.hasSuffix("_lh")
                let inkTok: String
                if rawIconId.contains("_c_") || rawIconId.hasSuffix("_c") || rawIconId.hasSuffix("_c_lh") {
                    inkTok = "c"
                } else if (props["towered"] as? Bool) == true {
                    inkTok = "b"
                } else {
                    inkTok = "m"
                }
                let bcnIcon = isLightHalo ? "aero:apt_beacon_\(inkTok)_lh" : "aero:apt_beacon_\(inkTok)"
                let priority = (props["priority"] as? Int) ?? 500
                let tier = (props["tier"] as? Int) ?? 4
                beaconFeatures.append([
                    "type": "Feature",
                    "id": Self.stableBeaconFeatureId("bcn:\(ident)"),
                    "properties": [
                        "ident": ident,
                        "icon_id": bcnIcon,
                        "priority": priority,
                        "tier": tier,
                    ],
                    "geometry": [
                        "type": "Point",
                        "coordinates": [bcnLon, bcnLat],
                    ],
                ])
            }

            let updatedPointsJson: String
            if didModifyPoints {
                root["features"] = features
                if let outData = try? JSONSerialization.data(withJSONObject: root, options: [.sortedKeys]),
                   let str = String(data: outData, encoding: .utf8) {
                    updatedPointsJson = str
                } else {
                    updatedPointsJson = aeroNavGeoJson
                }
            } else {
                updatedPointsJson = aeroNavGeoJson
            }

            let beaconsJson: String
            if beaconFeatures.isEmpty {
                beaconsJson = EarthStyleBuilder.emptyFeatureCollection
            } else {
                let fc: [String: Any] = ["type": "FeatureCollection", "features": beaconFeatures]
                if let bData = try? JSONSerialization.data(withJSONObject: fc, options: [.sortedKeys]),
                   let bStr = String(data: bData, encoding: .utf8) {
                    beaconsJson = bStr
                } else {
                    beaconsJson = EarthStyleBuilder.emptyFeatureCollection
                }
            }
            return (updatedPointsJson, beaconsJson)
        }

        private func buildInitialAeroNavAndBeaconsGeoJson(
            desiredBody: CelestialBody,
            desiredLayers: PadLayerConfiguration,
            desiredPacks: ResolvedAeroPackSet?,
            drapedSectionalManifestUrl: String?,
            centerLat: Double,
            centerLon: Double,
            viewport: CGSize
        ) -> (pointsGeoJson: String, beaconsGeoJson: String) {
            let initOrb = activeOrbit
            let storeRev = parent.controller.dataPackStore.storeRevision
            let chartStyle = Self.chartStyleCode(for: desiredLayers)
            let pitchBoost = max(0.0, min((initOrb.pitchDeg - 20.0) / 50.0, 1.0)) * 1.4
            let effectiveQueryZoom = initOrb.zoom + pitchBoost
            let band = Self.aeroNavZoomBand(for: effectiveQueryZoom)
            let queryZoom = Self.aeroNavQueryZoom(forBand: band)
            let bboxZoom = min(initOrb.zoom, queryZoom)
            lastAeroNavStoreRevision = storeRev
            lastAeroNavFetchLat = centerLat
            lastAeroNavFetchLon = centerLon
            lastAeroNavFetchSpanLat = .nan
            lastAeroNavFetchSpanLon = .nan
            lastAeroNavFetchZoom = initOrb.zoom
            lastAeroNavBboxZoom = bboxZoom
            lastAeroNavZoomBand = band
            lastAeroNavMaskRaw = desiredLayers.aeroNavCategoryMask.rawValue
            lastAeroNavChartStyleRaw = chartStyle.rawValue

            if !desiredBody.isEarthWgs84 {
                lastAeroNavFetchSpanLat = 180.0
                lastAeroNavFetchSpanLon = 360.0
                let pts = desiredLayers.aeroNavOverlay
                    ? parent.controller.aeroPointsGeoJson(
                        minLat: -90,
                        minLon: -180,
                        maxLat: 90,
                        maxLon: 180,
                        zoom: queryZoom,
                        enabledMask: .all,
                        chartStyle: .base,
                        opaquePaperChart: false
                    )
                    : EarthStyleBuilder.emptyFeatureCollection
                return (pts, EarthStyleBuilder.emptyFeatureCollection)
            }
            guard desiredLayers.aeroNavOverlay,
                  desiredPacks?.waypoints != nil,
                  !desiredLayers.aeroNavCategoryMask.isEmpty,
                  band > 0 else {
                return (EarthStyleBuilder.emptyFeatureCollection, EarthStyleBuilder.emptyFeatureCollection)
            }
            let bbox: (minLat: Double, minLon: Double, maxLat: Double, maxLon: Double)
            if band == 1 || band == 2 {
                bbox = (-85.0, -180.0, 85.0, 180.0)
            } else {
                bbox = Self.viewportBbox(
                    centerLatDeg: centerLat,
                    centerLonDeg: centerLon,
                    zoom: bboxZoom,
                    pitchDeg: initOrb.pitchDeg,
                    viewport: viewport
                )
            }
            lastAeroNavFetchSpanLat = max(bbox.maxLat - bbox.minLat, 0.5)
            lastAeroNavFetchSpanLon = max(
                bbox.minLon <= bbox.maxLon
                    ? (bbox.maxLon - bbox.minLon)
                    : ((360.0 - bbox.minLon) + bbox.maxLon),
                0.5
            )
            let onPaperChart = EarthStyleBuilder.hasValidAeroChart(
                config: desiredLayers,
                resolvedPacks: desiredPacks ?? currentResolvedPacks(),
                drapedSectionalManifestUrl: drapedSectionalManifestUrl,
                hasNativeSectional: !cachedInstalledSectionalPaths.isEmpty && !desiredLayers.terrain3D
            )
            let rawGeoJson = parent.controller.aeroPointsGeoJson(
                minLat: bbox.minLat,
                minLon: bbox.minLon,
                maxLat: bbox.maxLat,
                maxLon: bbox.maxLon,
                zoom: queryZoom,
                enabledMask: desiredLayers.aeroNavCategoryMask,
                chartStyle: chartStyle,
                opaquePaperChart: onPaperChart && desiredLayers.chartOpacity >= 0.85
            )
            let initialBeaconTier = initOrb.zoom >= 11.5 ? 2 : (initOrb.zoom >= 9.2 ? 1 : 0)
            lastBeaconSplitTier = initialBeaconTier
            return Self.splitPhysicalBeacons(from: rawGeoJson, beaconSplitTier: initialBeaconTier)
        }

        private func syncAeroNavPointsIfNeeded(
            mapPtr: OpaquePointer,
            desiredBody: CelestialBody,
            desiredLayers: PadLayerConfiguration,
            desiredPacks: ResolvedAeroPackSet?,
            viewport: CGSize
        ) {
            let storeRev = parent.controller.dataPackStore.storeRevision
            let curOrb = activeOrbit
            let refLat = (parent.primaryMode == .map)
                ? curOrb.latitude
                : (parent.controller.latestFrame?.ownship.latitudeDeg ?? curOrb.latitude)
            let refLon = (parent.primaryMode == .map)
                ? curOrb.longitude
                : (parent.controller.latestFrame?.ownship.longitudeDeg ?? curOrb.longitude)
            let zoom = curOrb.zoom
            let pitchBoost = max(0.0, min((curOrb.pitchDeg - 20.0) / 50.0, 1.0)) * 1.4
            let effectiveQueryZoom = zoom + pitchBoost
            let prevBand = (lastAeroNavZoomBand == Int.min) ? nil : lastAeroNavZoomBand
            let band = Self.aeroNavZoomBand(for: effectiveQueryZoom, previousBand: prevBand)
            let queryZoom = Self.aeroNavQueryZoom(forBand: band)
            let bboxZoom = (zoom < lastAeroNavFetchZoom)
                ? min(max(zoom - 0.45, 0.5), queryZoom)
                : min(zoom, queryZoom)
            let maskRaw = desiredLayers.aeroNavCategoryMask.rawValue
            let chartStyle = Self.chartStyleCode(for: desiredLayers)
            let resolvedPreset = desiredLayers.resolvedStylePreset()
            let styleOverrides = desiredLayers.styleOverrides

            let bbox: (minLat: Double, minLon: Double, maxLat: Double, maxLon: Double)
            if band == 1 || band == 2 {
                bbox = (-85.0, -180.0, 85.0, 180.0)
            } else {
                bbox = Self.viewportBbox(
                    centerLatDeg: refLat,
                    centerLonDeg: refLon,
                    zoom: bboxZoom,
                    pitchDeg: curOrb.pitchDeg,
                    viewport: viewport,
                    prefetchNavTilt: isCameraMoving
                )
            }
            let spanLat = max(bbox.maxLat - bbox.minLat, 0.5)
            let spanLon = max(
                bbox.minLon <= bbox.maxLon
                    ? (bbox.maxLon - bbox.minLon)
                    : ((360.0 - bbox.minLon) + bbox.maxLon),
                0.5
            )
            let refSpanLat = lastAeroNavFetchSpanLat.isFinite ? min(spanLat, lastAeroNavFetchSpanLat) : spanLat
            let refSpanLon = lastAeroNavFetchSpanLon.isFinite ? min(spanLon, lastAeroNavFetchSpanLon) : spanLon
            let dLat = abs(refLat - lastAeroNavFetchLat)
            let rawDLon = abs(refLon - lastAeroNavFetchLon)
            let dLon = min(rawDLon, abs(360.0 - rawDLon))
            let isOverviewBand = (band == 1 || band == 2) && lastAeroNavZoomBand == band
            let movedPastSafety = !isOverviewBand && (
                !lastAeroNavFetchLat.isFinite
                    || !lastAeroNavFetchLon.isFinite
                    || dLat > refSpanLat * 0.45
                    || dLon > refSpanLon * 0.45
            )
            let zoomExpandedPastSafety = !lastAeroNavBboxZoom.isFinite || (zoom < lastAeroNavBboxZoom - 0.35)
            let movedSettled = !isOverviewBand && (dLat > refSpanLat * 0.40 || dLon > refSpanLon * 0.40)
            let bandChanged = (band != lastAeroNavZoomBand)
            let enteredVisibleBand = (lastAeroNavZoomBand == 0 && band > 0)
            let enteredOverviewBand = (band == 1 || band == 2) && lastAeroNavZoomBand > 2
            let bboxExpandedPastSafety = lastAeroNavFetchSpanLat.isFinite
                && lastAeroNavFetchSpanLon.isFinite
                && (spanLat > lastAeroNavFetchSpanLat * Self.aeroNavSpanGrowth
                    || spanLon > lastAeroNavFetchSpanLon * Self.aeroNavSpanGrowth)
            let nextBeaconTier = Self.nextBeaconSplitTier(for: zoom, previousTier: lastBeaconSplitTier)
            let crossedBeaconSplit = (nextBeaconTier != lastBeaconSplitTier)
            let configChanged = storeRev != lastAeroNavStoreRevision
                || maskRaw != lastAeroNavMaskRaw
                || chartStyle.rawValue != lastAeroNavChartStyleRaw
                || resolvedPreset != lastAeroNavStylePreset
                || styleOverrides != lastAeroNavStyleOverrides

            if isCameraMoving {
                guard configChanged || movedPastSafety || zoomExpandedPastSafety || enteredVisibleBand || enteredOverviewBand || bboxExpandedPastSafety else { return }
            } else {
                let settledSinceGesture = (CACurrentMediaTime() - lastGestureEndMediaTime) >= 0.22
                guard configChanged || movedPastSafety || zoomExpandedPastSafety || enteredOverviewBand || bboxExpandedPastSafety || (settledSinceGesture && (movedSettled || bandChanged || crossedBeaconSplit)) else { return }
            }

            if configChanged, let cfgData = desiredLayers.toRustConfigJson(controller: parent.controller) {
                parent.controller.syncLayerConfigurationJson(cfgData)
            }
            lastAeroNavStoreRevision = storeRev
            lastAeroNavMaskRaw = maskRaw
            lastAeroNavChartStyleRaw = chartStyle.rawValue
            lastAeroNavStylePreset = resolvedPreset
            lastAeroNavStyleOverrides = styleOverrides
            lastAeroNavFetchLat = refLat
            lastAeroNavFetchLon = refLon
            lastAeroNavFetchSpanLat = (!desiredBody.isEarthWgs84 || band > 0) ? spanLat : .nan
            lastAeroNavFetchSpanLon = (!desiredBody.isEarthWgs84 || band > 0) ? spanLon : .nan
            lastAeroNavFetchZoom = zoom
            lastAeroNavBboxZoom = bboxZoom
            lastAeroNavZoomBand = band

            let emptyJson = EarthStyleBuilder.emptyFeatureCollection
            let query: @Sendable () -> String
            var splitBeacons = false
            if desiredBody.isEarthWgs84, band == 0 {
                query = { emptyJson }
            } else if !desiredBody.isEarthWgs84 {
                if desiredLayers.aeroNavOverlay {
                    query = parent.controller.makeAeroPointsQuery(
                        minLat: -90,
                        minLon: -180,
                        maxLat: 90,
                        maxLon: 180,
                        zoom: queryZoom,
                        enabledMask: .all,
                        chartStyle: .base,
                        opaquePaperChart: false
                    )
                } else {
                    query = { emptyJson }
                }
            } else if desiredLayers.aeroNavOverlay,
                      desiredPacks?.waypoints != nil,
                      !desiredLayers.aeroNavCategoryMask.isEmpty {
                lastBeaconSplitTier = nextBeaconTier
                let onPaperChart = EarthStyleBuilder.hasValidAeroChart(
                    config: desiredLayers,
                    resolvedPacks: desiredPacks ?? currentResolvedPacks(),
                    drapedSectionalManifestUrl: configuredSheets?.drapedUrl,
                    hasNativeSectional: !cachedInstalledSectionalPaths.isEmpty && !desiredLayers.terrain3D
                )
                query = parent.controller.makeAeroPointsQuery(
                    minLat: bbox.minLat,
                    minLon: bbox.minLon,
                    maxLat: bbox.maxLat,
                    maxLon: bbox.maxLon,
                    zoom: queryZoom,
                    enabledMask: desiredLayers.aeroNavCategoryMask,
                    chartStyle: chartStyle,
                    opaquePaperChart: onPaperChart && desiredLayers.chartOpacity >= 0.85
                )
                splitBeacons = true
            } else {
                query = { emptyJson }
            }

            let pointsSnap = "aero_nav_points".withCString { cStr in
                maplibre_visionos_snapshot_geojson_source(mapPtr, cStr)
            }.map(SendableSnapshotBox.init)
            let beaconsSnap: SendableSnapshotBox? = desiredBody.isEarthWgs84
                ? "airport_beacons".withCString { cStr in
                    maplibre_visionos_snapshot_geojson_source(mapPtr, cStr)
                }.map(SendableSnapshotBox.init)
                : nil
            geoJsonPipeline.enqueueAeroNav(
                AsyncGeoJsonPipeline.AeroNavJob(
                    generation: currentMapGeneration,
                    pointsSnapshot: pointsSnap,
                    beaconsSnapshot: beaconsSnap,
                    splitBeacons: splitBeacons,
                    beaconSplitTier: nextBeaconTier,
                    query: query,
                    splitFn: { Self.splitPhysicalBeacons(from: $0, beaconSplitTier: $1) }
                )
            )
        }

        private func buildInitialEnrouteAirwaysGeoJson(
            desiredBody: CelestialBody,
            desiredLayers: PadLayerConfiguration,
            desiredPacks: ResolvedAeroPackSet?,
            centerLat: Double,
            centerLon: Double,
            viewport: CGSize
        ) -> String {
            let initOrb = activeOrbit
            let storeRev = parent.controller.dataPackStore.storeRevision
            let bands = desiredLayers.resolvedAirwayBands
            lastAirwaysStoreRevision = storeRev
            lastAirwaysIncludeLow = bands.includeLow
            lastAirwaysIncludeHigh = bands.includeHigh
            lastAirwaysFetchLat = centerLat
            lastAirwaysFetchLon = centerLon
            lastAirwaysFetchZoom = initOrb.zoom

            guard desiredBody.isEarthWgs84,
                  (bands.includeLow || bands.includeHigh),
                  desiredPacks?.cifpProcedures != nil,
                  initOrb.zoom >= (bands.includeHigh && !bands.includeLow ? 4.8 : 6.0) else {
                return EarthStyleBuilder.emptyFeatureCollection
            }
            let bbox = Self.viewportBbox(
                centerLatDeg: centerLat,
                centerLonDeg: centerLon,
                zoom: initOrb.zoom,
                viewport: viewport
            )
            return parent.controller.enrouteAirwaysGeoJson(
                minLat: bbox.minLat,
                minLon: bbox.minLon,
                maxLat: bbox.maxLat,
                maxLon: bbox.maxLon,
                includeLow: bands.includeLow,
                includeHigh: bands.includeHigh
            )
        }

        /// Briefing airport badges for the SVS overlay, rebuilt only when the briefing overlay changes.
        private func currentSvsBriefingBadges() -> [BriefingAirportBadge] {
            let controller = parent.controller
            let rev = controller.briefingOverlayRevision
            if rev != cachedSvsBadgeRevision {
                cachedSvsBadgeRevision = rev
                cachedSvsSelectedAirport = controller.briefingSelectedItemId.flatMap { id in
                    controller.activeBriefing?.attentionItems.first { $0.id == id }
                }.map { BriefingGeoJsonBuilder.airportKey($0.code) }
                if controller.primaryBody == .earth, controller.briefingOverlayVisible,
                   let bundle = controller.activeBriefing {
                    cachedSvsBadges = BriefingGeoJsonBuilder.airportBadges(
                        items: bundle.attentionItems,
                        visibleGroups: controller.briefingVisibleCategories
                    )
                } else {
                    cachedSvsBadges = []
                }
            }
            return cachedSvsBadges
        }

        /// Updates `briefingOverlayRevision` and pushes hazards.
        private func stepBriefingClosurePulse(
            mapPtr: OpaquePointer,
            desiredBody: CelestialBody,
            layers: PadLayerConfiguration,
            nowMedia: CFTimeInterval
        ) -> (updated: Bool, active: Bool) {
            guard desiredBody.isEarthWgs84,
                  activeOrbit.zoom >= 8.8,
                  (layers.briefingOverlayVisible || layers.noticesTfrVisible),
                  parent.controller.activeBriefing != nil,
                  let geoJson = lastUploadedGeoJsonBySource[EarthStyleBuilder.briefingHazardsSourceId],
                  geoJson.contains("\"runway_closed\"") else {
                return (false, false)
            }
            guard !isCameraMoving,
                  nowMedia - lastRunwayPulseMediaTime >= 0.15 else {
                return (false, !isCameraMoving)
            }
            lastRunwayPulseMediaTime = nowMedia
            let wave = 0.5 + 0.5 * sin(nowMedia * 2.0 * .pi * 1.4)
            let lineAlpha = 0.25 + 0.70 * wave
            let ringAlpha = 0.20 + 0.75 * wave
            let lineJson = String(format: "%.2f", lineAlpha)
            let ringJson = String(format: "%.2f", ringAlpha)
            "briefing-runway-closed-flash".withCString { layerCStr in
                "line-opacity".withCString { propCStr in
                    lineJson.withCString { valCStr in
                        _ = maplibre_visionos_set_paint_property(mapPtr, layerCStr, propCStr, valCStr)
                    }
                }
            }
            "briefing-runway-closed-x-flash".withCString { layerCStr in
                "circle-stroke-opacity".withCString { propCStr in
                    ringJson.withCString { valCStr in
                        _ = maplibre_visionos_set_paint_property(mapPtr, layerCStr, propCStr, valCStr)
                    }
                }
                "circle-opacity".withCString { propCStr in
                    String(format: "%.2f", ringAlpha * 0.45).withCString { valCStr in
                        _ = maplibre_visionos_set_paint_property(mapPtr, layerCStr, propCStr, valCStr)
                    }
                }
            }
            return (true, true)
        }

        /// Pushes Leidos briefing hazards into the `briefing_hazards` source when the controller's
        /// `briefingOverlayRevision` moves (new briefing, cleared, visibility or category filter changed).
        private func syncBriefingHazardsIfNeeded(mapPtr: OpaquePointer, desiredBody: CelestialBody) {
            guard desiredBody.isEarthWgs84 else { return }
            let rev = parent.controller.briefingOverlayRevision
            guard rev != configuredBriefingRevision else { return }
            configuredBriefingRevision = rev
            updateGeoJsonSourceInPlace(
                mapPtr: mapPtr,
                sourceName: EarthStyleBuilder.graphicTfrSourceId,
                geoJson: parent.controller.graphicTfrGeoJson
            )
            updateGeoJsonSourceInPlace(
                mapPtr: mapPtr,
                sourceName: EarthStyleBuilder.briefingHazardsSourceId,
                geoJson: parent.controller.briefingHazardsGeoJson()
            )
        }

        private func syncInspectedAirspaceIfNeeded(mapPtr: OpaquePointer, desiredBody: CelestialBody) {
            #if FLIGHTDECK_PERF_TRACE
            let outline = perfInspectedOutline ?? parent.inspectedAirspaceOutlineGeoJson
            #else
            let outline = parent.inspectedAirspaceOutlineGeoJson
            #endif
            let target = (desiredBody.isEarthWgs84 ? outline : nil)?
                .trimmingCharacters(in: .whitespacesAndNewlines)
            let effective = (target?.isEmpty == false ? target : nil) ?? EarthStyleBuilder.emptyFeatureCollection
            guard effective != lastInspectedAirspaceGeoJson else { return }
            lastInspectedAirspaceGeoJson = effective
            updateGeoJsonSourceInPlace(
                mapPtr: mapPtr,
                sourceName: EarthStyleBuilder.inspectedAirspaceSourceId,
                geoJson: effective
            )
        }

        private func syncSelectedPlaceIfNeeded(mapPtr: OpaquePointer) {
            // Synthetic vision shows what is ahead of the aircraft, and not what is looked up on the map.
            let place = parent.primaryMode == .map ? parent.selectedPlace : nil
            guard place != shownSelectedPlace else { return }
            shownSelectedPlace = place
            updateGeoJsonSourceInPlace(
                mapPtr: mapPtr,
                sourceName: EarthStyleBuilder.selectedPlaceSourceId,
                geoJson: parent.controller.selectedPlaceGeoJson(place)
            )
        }

        private func syncWeatherIfNeeded(
            mapPtr: OpaquePointer,
            desiredBody: CelestialBody,
            desiredLayers: PadLayerConfiguration,
            viewport: CGSize
        ) {
            let svsActive = isSvsTerrainActive(layers: desiredLayers)
            let wantStations = desiredBody.isEarthWgs84
                && !svsActive
                && desiredLayers.weather
                && desiredLayers.flightCategories
            let wantAdvisories = desiredBody.isEarthWgs84
                && !svsActive
                && desiredLayers.weather
                && desiredLayers.weatherAdvisories
            for id in EarthStyleBuilder.weatherStationLayerIds {
                setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: wantStations)
            }
            for id in EarthStyleBuilder.weatherAdvisoryLayerIds {
                setLayerVisibility(mapPtr: mapPtr, layerId: id, visible: wantAdvisories)
            }
            guard desiredBody.isEarthWgs84 else { return }
            if weatherSync.sync(
                map: mapPtr, controller: parent.controller, layers: desiredLayers, isAllowed: !svsActive,
                camera: activeOrbit, viewport: viewport, now: CACurrentMediaTime()
            ) {
                noteInteractiveActivity()
            }

            let rev = parent.controller.airmassOverlayRevision
            let revChanged = rev != configuredAirmassRevision
            if wantStations && (revChanged || lastUploadedGeoJsonBySource[EarthStyleBuilder.weatherStationsSourceId] == EarthStyleBuilder.emptyFeatureCollection) {
                updateGeoJsonSourceInPlace(
                    mapPtr: mapPtr,
                    sourceName: EarthStyleBuilder.weatherStationsSourceId,
                    geoJson: parent.controller.airmassStationsGeoJson()
                )
            } else if !wantStations {
                updateGeoJsonSourceInPlace(
                    mapPtr: mapPtr,
                    sourceName: EarthStyleBuilder.weatherStationsSourceId,
                    geoJson: EarthStyleBuilder.emptyFeatureCollection
                )
            }

            if wantAdvisories && (revChanged || lastUploadedGeoJsonBySource[EarthStyleBuilder.weatherAdvisoriesSourceId] == EarthStyleBuilder.emptyFeatureCollection) {
                let airborne = (parent.controller.latestFrame?.ownship.groundSpeedKt ?? 0.0) >= 35.0
                let pinned = parent.controller.pinnedMapPlate != nil && parent.controller.pinnedPlateVisible
                updateGeoJsonSourceInPlace(
                    mapPtr: mapPtr,
                    sourceName: EarthStyleBuilder.weatherAdvisoriesSourceId,
                    geoJson: parent.controller.airmassAdvisoriesGeoJson(
                        zoom: activeOrbit.zoom,
                        hasPinnedPlate: pinned,
                        allAltitudes: false,
                        airborneStage: airborne
                    )
                )
            } else if !wantAdvisories {
                updateGeoJsonSourceInPlace(
                    mapPtr: mapPtr,
                    sourceName: EarthStyleBuilder.weatherAdvisoriesSourceId,
                    geoJson: EarthStyleBuilder.emptyFeatureCollection
                )
            }
            if revChanged {
                configuredAirmassRevision = rev
            }
        }

        private func syncEnrouteAirwaysIfNeeded(
            mapPtr: OpaquePointer,
            desiredBody: CelestialBody,
            desiredLayers: PadLayerConfiguration,
            desiredPacks: ResolvedAeroPackSet?,
            viewport: CGSize
        ) {
            let storeRev = parent.controller.dataPackStore.storeRevision
            let curOrb = activeOrbit
            let refLat = (parent.primaryMode == .map)
                ? curOrb.latitude
                : (parent.controller.latestFrame?.ownship.latitudeDeg ?? curOrb.latitude)
            let refLon = (parent.primaryMode == .map)
                ? curOrb.longitude
                : (parent.controller.latestFrame?.ownship.longitudeDeg ?? curOrb.longitude)
            let zoom = curOrb.zoom
            let bands = desiredLayers.resolvedAirwayBands
            let queryZoom = (lastAirwaysFetchZoom.isFinite && zoom < lastAirwaysFetchZoom)
                ? max(zoom - 0.40, 0.5)
                : zoom

            let bbox = Self.viewportBbox(
                centerLatDeg: refLat,
                centerLonDeg: refLon,
                zoom: queryZoom,
                pitchDeg: curOrb.pitchDeg,
                viewport: viewport,
                prefetchNavTilt: isCameraMoving
            )
            let spanLat = max(bbox.maxLat - bbox.minLat, 0.5)
            let spanLon = max(
                bbox.minLon <= bbox.maxLon
                    ? (bbox.maxLon - bbox.minLon)
                    : ((360.0 - bbox.minLon) + bbox.maxLon),
                0.5
            )
            let bboxExpandedPastSafety = lastAirwaysFetchSpanLat.isFinite
                && lastAirwaysFetchSpanLon.isFinite
                && (spanLat > lastAirwaysFetchSpanLat * Self.aeroNavSpanGrowth
                    || spanLon > lastAirwaysFetchSpanLon * Self.aeroNavSpanGrowth)
            let dLat = abs(refLat - lastAirwaysFetchLat)
            let rawDLon = abs(refLon - lastAirwaysFetchLon)
            let dLon = min(rawDLon, abs(360.0 - rawDLon))
            let movedPastSafety = !lastAirwaysFetchLat.isFinite
                || !lastAirwaysFetchLon.isFinite
                || dLat > spanLat * 0.42
                || dLon > spanLon * 0.42
            let movedSettled = dLat > spanLat * 0.30 || dLon > spanLon * 0.30
            let zoomLeapt = !lastAirwaysFetchZoom.isFinite
                || (zoom < lastAirwaysFetchZoom - 0.40)
                || (zoom > lastAirwaysFetchZoom + 1.2)
            let zoomChanged = !lastAirwaysFetchZoom.isFinite
                || (zoom < lastAirwaysFetchZoom - 0.25)
                || (zoom > lastAirwaysFetchZoom + 0.85)
            let configChanged = storeRev != lastAirwaysStoreRevision
                || bands.includeLow != lastAirwaysIncludeLow
                || bands.includeHigh != lastAirwaysIncludeHigh

            if isCameraMoving {
                guard configChanged || movedPastSafety || zoomLeapt || bboxExpandedPastSafety else { return }
            } else {
                guard configChanged || movedSettled || zoomChanged || bboxExpandedPastSafety else { return }
            }

            lastAirwaysStoreRevision = storeRev
            lastAirwaysIncludeLow = bands.includeLow
            lastAirwaysIncludeHigh = bands.includeHigh
            lastAirwaysFetchLat = refLat
            lastAirwaysFetchLon = refLon
            lastAirwaysFetchSpanLat = spanLat
            lastAirwaysFetchSpanLon = spanLon
            lastAirwaysFetchZoom = queryZoom

            let emptyJson = EarthStyleBuilder.emptyFeatureCollection
            let query: @Sendable () -> String
            if desiredBody.isEarthWgs84,
               (bands.includeLow || bands.includeHigh),
               desiredPacks?.cifpProcedures != nil,
               zoom >= (bands.includeHigh && !bands.includeLow ? 4.8 : 6.0) {
                query = parent.controller.makeEnrouteAirwaysQuery(
                    minLat: bbox.minLat,
                    minLon: bbox.minLon,
                    maxLat: bbox.maxLat,
                    maxLon: bbox.maxLon,
                    includeLow: bands.includeLow,
                    includeHigh: bands.includeHigh
                )
            } else {
                query = { emptyJson }
            }
            let snap = "enroute_airways".withCString { cStr in
                maplibre_visionos_snapshot_geojson_source(mapPtr, cStr)
            }.map(SendableSnapshotBox.init)
            geoJsonPipeline.enqueueAirways(
                AsyncGeoJsonPipeline.AirwaysJob(
                    generation: currentMapGeneration,
                    snapshot: snap,
                    query: query
                )
            )
        }

        static func viewportBbox(
            centerLatDeg: Double,
            centerLonDeg: Double,
            zoom: Double,
            pitchDeg: Double = 0.0,
            viewport: CGSize,
            prefetchNavTilt: Bool = false
        ) -> (minLat: Double, minLon: Double, maxLat: Double, maxLon: Double) {
            let clampedZoom = min(max(zoom, 0.5), 16.0)
            let degPerPx = 360.0 / (512.0 * pow(2.0, clampedZoom))
            let stretch = 1.0 / max(cos(pitchDeg * .pi / 180.0), 0.22)
            // Once the tilt outgrows the current query, cover a 60° view in one
            // fetch. Each intermediate GeoJSON change forces new symbol tiles.
            let pitchStretch = prefetchNavTilt && stretch > aeroNavSpanGrowth ? max(stretch, 2.0) : stretch
            let diagRadiusPx = hypot(max(Double(viewport.width), 640.0), max(Double(viewport.height), 480.0)) * 2.10 * pitchStretch
            let cosLat = max(cos(centerLatDeg * .pi / 180.0), 0.22)
            let spanLat = min(max(diagRadiusPx * degPerPx, 0.35), 75.0)
            let spanLon = min(max((diagRadiusPx * degPerPx) / cosLat, 0.40), 178.0)

            let minLat = max(centerLatDeg - spanLat, -85.0)
            let maxLat = min(centerLatDeg + spanLat, 85.0)
            if spanLon >= 170.0 {
                return (minLat, -180.0, maxLat, 180.0)
            }
            var minLon = centerLonDeg - spanLon
            var maxLon = centerLonDeg + spanLon
            if minLon < -180.0 { minLon += 360.0 }
            if maxLon > 180.0 { maxLon -= 360.0 }
            return (minLat, minLon, maxLat, maxLon)
        }

        nonisolated private static func extractAirportLabels(from runwaysGeoJson: String) -> [PadMapLabelAnchor] {
            guard let data = runwaysGeoJson.data(using: .utf8),
                  let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let features = root["features"] as? [[String: Any]] else {
                return []
            }
            var anchors: [PadMapLabelAnchor] = []
            anchors.reserveCapacity(features.count / 6)
            for feat in features {
                guard let props = feat["properties"] as? [String: Any],
                      (props["kind"] as? String) == "label",
                      let name = props["name"] as? String,
                      !name.isEmpty,
                      let geom = feat["geometry"] as? [String: Any],
                      let coords = geom["coordinates"] as? [Double],
                      coords.count >= 2 else {
                    continue
                }
                let lon = coords[0]
                let lat = coords[1]
                guard lat.isFinite, lon.isFinite else { continue }
                let destInt = (props["dest"] as? Int) ?? (props["dest"] as? NSNumber)?.intValue ?? 0
                let groupKey = name.split(separator: " ").first.map(String.init) ?? name
                anchors.append(
                    PadMapLabelAnchor(
                        text: name,
                        groupKey: groupKey,
                        latDeg: lat,
                        lonDeg: lon,
                        isPriority: destInt == 1
                    )
                )
            }
            anchors.sort { a, b in
                if a.isPriority != b.isPriority {
                    return a.isPriority && !b.isPriority
                }
                if a.groupKey != b.groupKey {
                    return a.groupKey < b.groupKey
                }
                return a.text < b.text
            }
            return anchors
        }

        private static func planetaryLabels(for body: CelestialBody) -> [PadMapLabelAnchor] {
            guard !body.isEarthWgs84 else { return [] }
            let raw: [(String, Double, Double)] = (body == .moonIauSphere)
                ? [
                    ("Mare Tranquillitatis · Apollo 11", 23.473, 0.674),
                    ("Mare Imbrium", -15.6, 32.8),
                    ("Oceanus Procellarum", -54.0, 18.4),
                    ("Mare Serenitatis", 17.5, 28.0),
                    ("Tycho Crater", -11.36, -43.31),
                    ("Copernicus Crater", -20.08, 9.62),
                    ("Mare Crisium", 59.1, 17.0),
                ]
                : [
                    ("Olympus Mons", -133.8, 18.65),
                    ("Valles Marineris", -59.2, -13.9),
                    ("Jezero Crater", 77.45, 18.44),
                    ("Hellas Planitia", 70.0, -42.4),
                    ("Gale Crater", 137.8, -5.4),
                ]
            return raw.map { name, lon, lat in
                PadMapLabelAnchor(text: name, groupKey: name, latDeg: lat, lonDeg: lon, isPriority: false)
            }
        }
    }
}
