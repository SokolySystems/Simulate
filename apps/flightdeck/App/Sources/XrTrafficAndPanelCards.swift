import RealityKit
import SwiftUI
import FlightDeckKit
import simd

/// Live 3D conformal XR target & Synthetic Vision preview viewport embedded in `CockpitControlView`,
/// rendering the exact `SvsRealityScene` 3D swept airframe chevrons, co-altitude reference stems,
/// CPA intercept markers, two-line `AvionicsColorSystem` data blocks, and off-boresight `2.4 m` HWD
/// perimeter target locators prior to or alongside full Mixed-Reality `ImmersiveSpace`.
struct XrConformalTargetViewport: View {
    @Bindable var controller: FlightDeckController
    @State private var previewScene: SvsRealityScene = {
        let s = SvsRealityScene()
        s.cockpitEyeHeightM = 0.0
        s.collimationScale = 0.00055
        return s
    }()
    @State private var gazeYawDeg: Double = 0.0

    var body: some View {
        let _ = controller.latestFrame?.generation
        let targetCount = controller.latestFrame?.traffic.count ?? 0

        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Label("3D XR Conformal Target & HWD Tabletop Preview", systemImage: "view.3d")
                    .font(.caption.bold())
                Spacer()
                if previewScene.offAxisCueCount > 0 {
                    Text("OFF-AXIS CUES: \(previewScene.offAxisCueCount)")
                        .font(.caption2.monospaced().bold())
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(xrSwiftColor(AvionicsColorSystem.caution).opacity(0.24))
                        .foregroundStyle(xrSwiftColor(AvionicsColorSystem.caution))
                        .clipShape(RoundedRectangle(cornerRadius: 4))
                }
                Text("TARGETS: \(targetCount)")
                    .font(.caption2.monospaced().bold())
                    .foregroundStyle(xrSwiftColor(AvionicsColorSystem.commanded))
            }

            RealityView { content in
                content.add(previewScene.rootEntity)
                syncPreviewScene()
            } update: { _ in
                syncPreviewScene()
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
            .frame(minHeight: 250)
            .clipped()
            .background(xrSwiftColor(AvionicsColorSystem.background).opacity(0.78))
            .clipShape(RoundedRectangle(cornerRadius: 12))

            HStack(spacing: 10) {
                Text("Head Gaze Yaw: \(Int(gazeYawDeg.rounded()))°")
                    .font(.caption2.monospaced())
                    .frame(width: 126, alignment: .leading)
                Slider(value: $gazeYawDeg, in: -75.0...75.0)
                Button("Center 0°") {
                    gazeYawDeg = 0.0
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }
            .onAppear {
                gazeYawDeg = Double(controller.headPose.yawRad * 180.0 / .pi)
            }
            .onChange(of: gazeYawDeg) { _, deg in
                controller.updateHeadPose(
                    yawRad: Float(deg * .pi / 180.0),
                    pitchRad: controller.headPose.pitchRad,
                    rollRad: controller.headPose.rollRad
                )
            }
        }
    }

    @MainActor
    private func syncPreviewScene() {
        guard let frame = controller.latestFrame else { return }
        previewScene.update(
            with: frame,
            designatedTrackId: controller.designatedTrackId,
            headPose: controller.headPose,
            declutterMode: controller.xrDeclutterMode,
            showAltitudeStems: controller.showCoAltitudeStems,
            showOffAxisCues: controller.showOffAxisTargetCues,
            xrFrameMode: controller.xrReferenceFrameMode,
            boresightYawRad: 0.0
        )
        // Scale miniature 3D tabletop preview (`0.024x`) so the full 25 NM airspace & 3D chevrons stay strictly inside the center card.
        previewScene.rootEntity.scale = SIMD3<Float>(repeating: 0.024)
        previewScene.rootEntity.position = SIMD3<Float>(0, -0.01, -0.04)
    }
}

/// Multi-source `world-surveillance` controls (`Garmin Panel` + `GDL-90` + `Internet ADS-B`),
/// ownship ADS-B shadow omission, deduplication metrics, and bidirectional Garmin Panel `FPN` sync for `FlightDeckXR`.
struct XrMultiSourceSurveillanceCard: View {
    @Bindable var controller: FlightDeckController

    var body: some View {
        let st = controller.panelStatus
        let visibleCount = max(st.totalTracks - st.omittedOwnshipTracks - st.dedupedGhostTracks, 0)

        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Multi-Source Surveillance & Dedup", systemImage: "dot.radiowaves.left.and.right")
                    .font(.subheadline.bold())
                Spacer()
                Button("3-Source Demo") {
                    controller.seedMultiSourceSurveillanceDemo(continuous: true)
                }
                .buttonStyle(.borderedProminent)
                .tint(xrSwiftColor(AvionicsColorSystem.commanded))
                .controlSize(.mini)
            }

            HStack(spacing: 6) {
                statPill("SHOWN", "\(visibleCount)", AvionicsColorSystem.value)
                statPill("DEDUP", "\(st.dedupedGhostTracks)", st.dedupedGhostTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("MULTI", "\(st.multiSourceTracks)", st.multiSourceTracks > 0 ? AvionicsColorSystem.commanded : AvionicsColorSystem.label)
                statPill("OWN OMIT", "\(st.omittedOwnshipTracks)", st.omittedOwnshipTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
            }

            HStack(spacing: 6) {
                statPill("PNL", "\(st.panelTracks)", st.panelTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("GDL", "\(st.hardwareAdsbTracks)", st.hardwareAdsbTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("NET", "\(st.internetAdsbTracks)", st.internetAdsbTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
            }

            Picker("Primary Mode", selection: $controller.sourceMode) {
                ForEach(TelemetrySourceMode.allCases) { mode in
                    Text(mode.title).tag(mode)
                }
            }
            .pickerStyle(.menu)

            Toggle(
                "GDL-90 UDP :\(String(controller.gdl90Port))",
                isOn: Binding(
                    get: { controller.isGdl90Listening },
                    set: { _ in controller.toggleGdl90Listener() }
                )
            )
            .font(.caption)

            Toggle(
                "Internet ADS-B (\(controller.internetAdsbRadiusNm) NM)",
                isOn: Binding(
                    get: { controller.internetAdsbEnabled },
                    set: { controller.setInternetAdsbEnabled($0) }
                )
            )
            .font(.caption)

            HStack(spacing: 8) {
                TextField("Panel TCP Host", text: $controller.connextHost)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption.monospaced())
                Button(controller.isConnextConnected ? "Disconnect" : "Panel TCP") {
                    controller.toggleConnextConnection()
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            Divider()

            Toggle(
                "Omit Ownship ADS-B Shadow",
                isOn: Binding(
                    get: { controller.omitOwnshipAdsb },
                    set: { controller.setOwnshipAdsbFilter(omit: $0) }
                )
            )
            .font(.caption.weight(.semibold))

            Text("Ownship: \(st.ownshipBadgeText)")
                .font(.caption2.monospaced())
                .foregroundStyle(xrSwiftColor(AvionicsColorSystem.active))

            Divider()

            HStack {
                Text("ForeFlight / Garmin FPL")
                    .font(.caption.bold())
                Spacer()
                Button("Paste FPL") {
                    #if canImport(UIKit)
                    if let clip = UIPasteboard.general.string, !clip.isEmpty {
                        _ = controller.importExternalFlightPlan(textOrUrlString: clip)
                    }
                    #endif
                }
                Button("↓ Get Panel") {
                    _ = controller.getPlanFromPanel()
                }
                Button("↑ Send Panel") {
                    _ = controller.sendPlanToPanel()
                }
            }
            .buttonStyle(.bordered)
            .controlSize(.mini)

            Text(controller.panelSyncNote.isEmpty ? st.panelRoutePreview : controller.panelSyncNote)
                .font(.caption2.monospaced())
                .foregroundStyle(.secondary)
                .lineLimit(2)
        }
        .padding(14)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
    }

    private func statPill(_ title: String, _ val: String, _ tok: AvionicsRgb) -> some View {
        VStack(spacing: 1) {
            Text(title)
                .font(.system(size: 9, weight: .semibold, design: .monospaced))
                .foregroundStyle(.secondary)
            Text(val)
                .font(.caption.monospaced().bold())
                .foregroundStyle(xrSwiftColor(tok))
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 4)
        .background(xrSwiftColor(AvionicsColorSystem.surface).opacity(0.65), in: RoundedRectangle(cornerRadius: 6))
    }
}

func xrSwiftColor(_ tok: AvionicsRgb) -> Color {
    Color(red: tok.redUnit, green: tok.greenUnit, blue: tok.blueUnit)
}
