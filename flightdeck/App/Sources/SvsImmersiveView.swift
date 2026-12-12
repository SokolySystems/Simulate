import ARKit
import QuartzCore
import RealityKit
import SwiftUI
import FlightDeckKit
import simd

/// Mixed-Reality `ImmersiveSpace` overlaying conformal 3D Synthetic Vision terrain (`<= 85%` opacity,
/// `>= 15%` real outside passthrough), 3D airspace curtains, ADS-B traffic callsigns, and collimated HWD strokes.
///
/// On Apple Vision Pro (`visionOS` 2.0), turning the physical Digital Crown adjusts
/// `ProgressiveImmersionStyle(immersion: 0.10...0.85)` — hard-capped at `85%` so at least `15%`
/// real-world cockpit/outside passthrough is preserved at all times — and feeds `.onImmersionChange`
/// directly into `FlightDeckController.crownTurn`.
struct SvsImmersiveView: View {
    private static let minCrownImmersion: Double = 0.10
    private static let maxCrownImmersion: Double = Double(SvsBlendWeights.maxVirtualOpacity)

    @Bindable var controller: FlightDeckController
    @Binding var isImmersiveOpen: Bool

    @State private var sceneBuilder = SvsRealityScene()
    @State private var arSession = ARKitSession()
    @State private var worldTracking = WorldTrackingProvider()

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30.0)) { timeline in
            let _ = timeline.date
            RealityView { content, attachments in
                content.add(sceneBuilder.rootEntity)
                // Numerical readouts follow the eyes. World strokes stay in the scene root.
                if let overlay = attachments.entity(for: "flight-readouts") {
                    let head = AnchorEntity(.head, trackingMode: .continuous)
                    overlay.position = [0, 0, -1.5]
                    head.addChild(overlay)
                    content.add(head)
                }
                refreshImmersiveFrame()
            } update: { _, _ in
                refreshImmersiveFrame()
            } attachments: {
                Attachment(id: "flight-readouts") {
                    TransparentHudOverlay(display: controller.hwdOverlayDisplay)
                        .frame(width: 1200, height: 600)
                        .allowsHitTesting(false)
                }
            }
            .gesture(
                SpatialTapGesture()
                    .targetedToAnyEntity()
                    .onEnded { value in
                        if let hit = SvsRealityScene.resolveTrafficHit(from: value.entity) {
                            controller.toggleDesignatedTrack(hit.trackId)
                        }
                    }
            )
        }
        .onImmersionChange { _, newContext in
            if let amount = newContext.amount {
                let span = max(Self.maxCrownImmersion - Self.minCrownImmersion, 0.01)
                let normalized = min(max((amount - Self.minCrownImmersion) / span, 0.0), 1.0)
                controller.crownTurn = Float(normalized)
            }
        }
        .task {
            isImmersiveOpen = true
            if WorldTrackingProvider.isSupported {
                try? await arSession.run([worldTracking])
            }
        }
        .onDisappear {
            arSession.stop()
            isImmersiveOpen = false
        }
    }

    @MainActor
    private func refreshImmersiveFrame() {
        let nowSec = CACurrentMediaTime()
        if worldTracking.state == .running,
           let anchor = worldTracking.queryDeviceAnchor(atTimestamp: nowSec) {
            let m = anchor.originFromAnchorTransform
            sceneBuilder.cockpitEyePositionM = SIMD3<Float>(m.columns.3.x, m.columns.3.y, m.columns.3.z)
            let euler = Self.extractHeadEulerRadians(from: m)
            controller.rawHeadYawRad = euler.yaw
            let hasLiveRotation = abs(euler.yaw) > 0.001 || abs(euler.pitch) > 0.001 || abs(euler.roll) > 0.001
            if hasLiveRotation || !ProcessInfo.processInfo.arguments.contains("--head-yaw-deg") {
                controller.updateHeadPose(
                    yawRad: euler.yaw - controller.cockpitBoresightYawRad,
                    pitchRad: euler.pitch,
                    rollRad: euler.roll
                )
            }
        }
        if let frame = controller.stepFrame(nowMs: UInt64(max(nowSec * 1000.0, 0))) {
            sceneBuilder.update(
                with: frame,
                designatedTrackId: controller.designatedTrackId,
                headPose: controller.headPose,
                declutterMode: controller.xrDeclutterMode,
                showAltitudeStems: controller.showCoAltitudeStems,
                showOffAxisCues: controller.showOffAxisTargetCues,
                xrFrameMode: controller.xrReferenceFrameMode,
                boresightYawRad: controller.cockpitBoresightYawRad
            )
        }
    }

    /// Extracts cockpit-relative `(yaw, pitch, roll)` in radians from `originFromAnchorTransform`
    /// (`visionOS` camera convention: `+X` right, `+Y` up, `-Z` forward).
    private static func extractHeadEulerRadians(
        from m: simd_float4x4
    ) -> (yaw: Float, pitch: Float, roll: Float) {
        let forward = simd_normalize(SIMD3<Float>(-m.columns.2.x, -m.columns.2.y, -m.columns.2.z))
        let right = simd_normalize(SIMD3<Float>(m.columns.0.x, m.columns.0.y, m.columns.0.z))
        let yaw = atan2(forward.x, -forward.z)
        let pitch = asin(min(max(forward.y, -1.0), 1.0))
        let roll = atan2(-right.y, m.columns.1.y)
        return (yaw, pitch, roll)
    }
}
