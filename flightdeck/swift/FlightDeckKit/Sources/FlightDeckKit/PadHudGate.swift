import Foundation
import IndicateAppleDisplay
import QuartzCore
import Metal
@preconcurrency import Dispatch

/// A single health owner for both views. The timer can advance during scene production or encoding.
final class PadHudGate: @unchecked Sendable {
    private let lock = NSLock()
    private var active = false
    private var health: PanelHealth

    // In compressed glance the miniature attitude moves into Tapes and there is
    // no separate Attitude band. Guidance is also optional in unusual attitudes.
    private static let requirements = PanelRequirements(
        id: "flightdeck.hud", title: "Conformal HUD", criticalLayers: [.tapes, .annunciation],
        frameMin: HudRegistration.designFrame, frameMax: HudRegistration.designFrame,
        canonicalFrame: HudRegistration.designFrame
    )

    // The producer omits the attitude band in two glance layouts. Require
    // their specific tape content and annunciations in the validated layers.
    private static func hasGlanceAttitude(_ bytes: [UInt8]) throws -> Bool {
        var decoder = try SceneDecoder(bytes)
        var layer: SceneLayer?
        var recoveryAlert = false
        var recovery = false
        var miniature = false
        var reduced = false
        var missing = false
        while let command = try decoder.next() {
            switch command {
            case .beginLayer(let value): layer = value
            case .endLayer: layer = nil
            case .text(_, _, _, _, let run):
                if layer == .tapes {
                    if run.elementsEqual("UNUSUAL ATTITUDE".utf8) || run.elementsEqual("   SET LEVEL    ".utf8) {
                        recoveryAlert = true
                    }
                    if run.elementsEqual("AIRCRAFT ATTITUDE".utf8) { miniature = true }
                } else if layer == .annunciation {
                    if run.elementsEqual("GLANCE PRIMARY RECOVERY".utf8) { recovery = true }
                    if run.elementsEqual("GLANCE PRIMARY FLIGHT REDUCED".utf8) { reduced = true }
                    if run.elementsEqual("ATT MISSING".utf8) { missing = true }
                }
            default: break
            }
        }
        return (recovery && recoveryAlert) || (reduced && miniature && missing)
    }

    init(nowMs: Double) {
        health = PanelHealth(nowMs: nowMs)
    }

    func monitor(_ visible: Bool) {
        lock.withLock { active = visible }
    }

    func checkDeadline(nowMs: Double = CACurrentMediaTime() * 1000) -> Bool {
        lock.withLock {
            guard active else { return false }
            let wasFailed = health.display.showFailure
            return health.tick(nowMs: nowMs).showFailure && !wasFailed
        }
    }

    var display: PanelHealthDisplay { lock.withLock { health.display } }

    @discardableResult
    func fail(_ reason: DisplayReason, nowMs: Double) -> PanelHealthDisplay {
        lock.withLock { health.reportFailure(nowMs: nowMs, reason: reason) }
    }

    /// A nil result skips presentation without advancing or latching health.
    /// Validate first so backpressure cannot disguise a malformed scene.
    func submit(
        _ frame: SceneFrame?, nowMs: Double, paint: ([UInt8]) throws -> HudPaintResult
    ) -> PanelHealthDisplay? {
        guard let frame else { return fail(.renderTrap, nowMs: nowMs) }
        do {
            let report = try SceneValidator.validate(frame.bytes)
            if let reason = report.rejection(Self.requirements) { return fail(reason, nowMs: nowMs) }
            if !report.layersPresent.contains(.attitude), try !Self.hasGlanceAttitude(frame.bytes) {
                return fail(.sceneCriticalLayersMissing, nowMs: nowMs)
            }
            guard try paint(frame.bytes) == .encoded else { return nil }
        } catch let fault as SceneLayerError {
            return fail(fault.displayReason, nowMs: nowMs)
        } catch let fault as SceneRenderError {
            return fail(fault.displayReason, nowMs: nowMs)
        } catch {
            return fail(.paintFailed, nowMs: nowMs)
        }
        return lock.withLock { health.reportSuccess(nowMs: nowMs, generation: frame.generation) }
    }
}

/// The failure cover has no scene or GPU dependency. It can obscure a stopped drawable.
@MainActor
public final class PadHudMonitor {
    private let cover = CALayer()
    private var reason = DisplayReason.ok
    private let gate = PadHudGate(nowMs: CACurrentMediaTime() * 1000)
    private let timer = DispatchSource.makeTimerSource(queue: DispatchQueue(label: "FlightDeck.HudHealth"))
    private var enabled = false

    public init(layer: CALayer) {
        cover.isHidden = true
        cover.backgroundColor = CGColor(gray: 0, alpha: 1)
        cover.contentsGravity = .resizeAspect
        cover.zPosition = 100
        cover.frame = layer.bounds
        layer.addSublayer(cover)
        let gate = gate
        let interval = DispatchTimeInterval.milliseconds(Int(PanelHealthPolicy().tickIntervalMs))
        timer.schedule(deadline: .now() + interval, repeating: interval)
        timer.setEventHandler { [weak self] in
            if gate.checkDeadline() {
                Task { @MainActor [weak self] in self?.refresh() }
            }
        }
        timer.resume()
    }

    deinit { timer.cancel() }

    /// Stop monitoring an intentionally hidden instrument without clearing an existing latch.
    public func setVisible(_ visible: Bool) {
        guard visible != enabled else { return }
        enabled = visible
        gate.monitor(visible)
        refresh()
    }

    private func refresh() {
        let display = gate.display
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        cover.isHidden = !enabled || !display.showFailure
        if let parent = cover.superlayer { cover.frame = parent.bounds }
        if !cover.isHidden && reason != display.reason {
            reason = display.reason
            cover.contents = FailurePage.image(pixelWidth: 640, pixelHeight: 360, reason: reason)
        }
    }

    /// Latch an actual renderer setup or encoding fault.
    public func failed() {
        gate.fail(.contextUnavailable, nowMs: CACurrentMediaTime() * 1000)
        refresh()
    }

    /// Returns false if the entire drawable must be skipped. A failed encode
    /// is covered by the independent failure page.
    public func draw(
        _ frame: SceneFrame?, painter: PadHudPainter, into texture: MTLTexture,
        command: MTLCommandBuffer, room: CGSize, clear: Bool
    ) -> Bool {
        let gate = gate
        let submission = gate.submit(frame, nowMs: CACurrentMediaTime() * 1000) { bytes in
            try painter.draw(bytes, into: texture, command: command, room: room, clear: clear)
        }
        guard let state = submission else { return false }
        if state.showFailure { refresh() }
        let recovering = !state.showFailure && !cover.isHidden
        command.addCompletedHandler { [weak self] buffer in
            if buffer.status == .error {
                gate.fail(.paintFailed, nowMs: CACurrentMediaTime() * 1000)
            } else if !recovering { return }
            Task { @MainActor [weak self] in self?.refresh() }
        }
        return true
    }
}
