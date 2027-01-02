import FlightDeckKit
import SwiftUI

/// Compact dual-mode telemetry source card for the `FlightDeckXR` Pre-Flight window.
/// - **Live Cockpit**: encrypted `CockpitFeed` status/Hz/ms, Panel vs GDL-90 track counts,
///   ownship shadow omission, Travel Mode reminder, explicit Internet ADS-B XR toggle, and
///   collapsible GDL-90 `:4000` / Connext TCP fallback.
/// - **Simulator**: LAN discovery list (`SimulatorBeaconReceiver`) for one-tap connect,
///   X-Plane `:49002` + GDL-90 `:4000` status, and desktop vs immersive frame recommendation.
struct XrMultiSourceSurveillanceCard: View {
    @Bindable var controller: FlightDeckController
    var onOpenAccountSync: (() -> Void)? = nil
    @State private var showHardwareFallback = false

    var body: some View {
        let st = controller.panelStatus

        return VStack(alignment: .leading, spacing: 10) {
            Picker("Operating Mode", selection: $controller.xrOperatingMode) {
                ForEach(XrOperatingMode.allCases) { mode in
                    Text(mode.title).tag(mode)
                }
            }
            .pickerStyle(.segmented)

            switch controller.xrOperatingMode {
            case .liveCockpit:
                liveCockpitSection(st: st)
            case .simulator:
                simulatorSection
            }
        }
        .padding(14)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
    }

    @ViewBuilder
    private func liveCockpitSection(st: PanelAndSurveillanceStatus) -> some View {
        let cf = controller.cockpitFeedSummary

        // Vision Pro Travel Mode safety reminder
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: "airplane.circle.fill")
                .foregroundStyle(xrSwiftColor(AvionicsColorSystem.caution))
                .font(.callout)
            Text("Enable visionOS Travel Mode before flying so cabin motion never breaks head tracking.")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(xrSwiftColor(AvionicsColorSystem.caution).opacity(0.14), in: RoundedRectangle(cornerRadius: 8))

        // Encrypted CockpitFeed card
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: cf.activeSenderId != 0 ? "lock.shield.fill" : (cf.hasKey ? "antenna.radiowaves.left.and.right" : "lock.slash"))
                    .font(.caption)
                    .foregroundStyle(xrSwiftColor(cf.activeSenderId != 0 ? AvionicsColorSystem.active : (cf.hasKey ? AvionicsColorSystem.commanded : AvionicsColorSystem.caution)))
                Text("CockpitFeed")
                    .font(.caption.bold())
                Spacer()
                if cf.activeSenderId != 0 {
                    Text(String(format: "%.1f Hz · %.1f ms", cf.rxRateHz, cf.estimatedLatencyMs))
                        .font(.caption2.monospaced())
                        .foregroundStyle(xrSwiftColor(AvionicsColorSystem.active))
                } else if cf.hasKey {
                    Text("Listening")
                        .font(.caption2.monospaced())
                        .foregroundStyle(xrSwiftColor(AvionicsColorSystem.label))
                } else {
                    Button("Unlock") {
                        onOpenAccountSync?()
                    }
                    .font(.caption2.bold())
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }
            }
            Text(cockpitFeedDetailText(cf))
                .font(.caption2.monospaced())
                .foregroundStyle(xrSwiftColor(AvionicsColorSystem.label))

            HStack(spacing: 6) {
                statPill("PNL", "\(st.panelTracks)", st.panelTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("GDL", "\(st.hardwareAdsbTracks)", st.hardwareAdsbTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("OMIT", "\(st.omittedOwnshipTracks)", st.omittedOwnshipTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("DEDUP", "\(st.dedupedGhostTracks)", st.dedupedGhostTracks > 0 ? AvionicsColorSystem.active : AvionicsColorSystem.label)
            }

            Text("Ownship: \(st.ownshipBadgeText)")
                .font(.system(size: 10, design: .monospaced))
                .foregroundStyle(xrSwiftColor(AvionicsColorSystem.active))
        }
        .padding(10)
        .background(xrSwiftColor(AvionicsColorSystem.background).opacity(0.45), in: RoundedRectangle(cornerRadius: 10))

        // Explicit opt-in for high-latency Internet ADS-B in conformal XR (default OFF)
        Toggle("Overlay Internet ADS-B in XR", isOn: $controller.overlayInternetAdsbInXr)
            .font(.caption.weight(.semibold))

        DisclosureGroup("Fallback Links (GDL-90 / Panel TCP)", isExpanded: $showHardwareFallback) {
            VStack(alignment: .leading, spacing: 8) {
                Toggle(
                    "GDL-90 UDP :\(String(controller.gdl90Port))",
                    isOn: Binding(
                        get: { controller.isGdl90Listening },
                        set: { _ in controller.toggleGdl90Listener() }
                    )
                )
                .font(.caption)

                HStack(spacing: 8) {
                    TextField("Panel host", text: $controller.connextHost)
                        .textFieldStyle(.roundedBorder)
                        .font(.caption.monospaced())
                    Button(controller.isConnextConnected ? "Disconnect" : "Connect") {
                        controller.toggleConnextConnection()
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }

                Toggle(
                    "Omit Ownship ADS-B Shadow",
                    isOn: Binding(
                        get: { controller.omitOwnshipAdsb },
                        set: { controller.setOwnshipAdsbFilter(omit: $0) }
                    )
                )
                .font(.caption)
            }
            .padding(.top, 6)
        }
        .font(.caption.weight(.semibold))
        .foregroundStyle(.secondary)
    }

    @ViewBuilder
    private var simulatorSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label("Discovered Simulators", systemImage: "desktopcomputer")
                    .font(.caption.bold())
                Spacer()
                Button {
                    controller.refreshDiscoveredSimulators()
                } label: {
                    Image(systemName: "arrow.clockwise")
                        .font(.caption2)
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
            }

            if controller.discoveredSimulators.isEmpty {
                Text("Listening for Simulate, X-Plane & MSFS (:63093 / :\(controller.xplaneUdpPort))…")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .padding(.vertical, 4)
            } else {
                ForEach(controller.discoveredSimulators) { sim in
                    HStack(spacing: 8) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text("\(sim.host) · \(sim.vehicle)")
                                .font(.caption.monospaced().bold())
                                .lineLimit(1)
                            Text("\(sim.address) · GDL :\(sim.gdl90Port)\(sim.connextPort > 0 ? " · TCP :\(sim.connextPort)" : "")")
                                .font(.system(size: 10, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button(isConnected(to: sim) ? "Connected" : "Connect") {
                            controller.connectDiscoveredSimulator(sim)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(xrSwiftColor(isConnected(to: sim) ? AvionicsColorSystem.active : AvionicsColorSystem.commanded))
                        .controlSize(.mini)
                    }
                    .padding(8)
                    .background(xrSwiftColor(AvionicsColorSystem.background).opacity(0.45), in: RoundedRectangle(cornerRadius: 8))
                    if isConnected(to: sim) { XrSimulatorCodeRow(controller: controller) }
                }
            }

            HStack(spacing: 6) {
                statPill("XP :\(controller.xplaneUdpPort)", controller.isXPlaneUdpListening ? "ON" : "OFF", controller.isXPlaneUdpListening ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("GDL :\(controller.gdl90Port)", controller.isGdl90Listening ? "ON" : "OFF", controller.isGdl90Listening ? AvionicsColorSystem.active : AvionicsColorSystem.label)
                statPill("PKTS", "\(controller.externalSimPacketsReceived)", controller.externalSimPacketsReceived > 0 ? AvionicsColorSystem.commanded : AvionicsColorSystem.label)
            }

            VStack(alignment: .leading, spacing: 4) {
                Text("Reference Frame")
                    .font(.caption2.bold())
                    .foregroundStyle(.secondary)
                HStack(spacing: 6) {
                    Button {
                        controller.xrReferenceFrameMode = .gravityHorizon
                    } label: {
                        VStack(spacing: 1) {
                            Text("Gravity Horizon")
                                .font(.caption2.bold())
                            Text("Desktop sim")
                                .font(.system(size: 9))
                                .opacity(0.8)
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                    .tint(controller.xrReferenceFrameMode == .gravityHorizon ? xrSwiftColor(AvionicsColorSystem.active) : nil)
                    .controlSize(.small)

                    Button {
                        controller.xrReferenceFrameMode = .cabinWindshield
                    } label: {
                        VStack(spacing: 1) {
                            Text("Cabin Windshield")
                                .font(.caption2.bold())
                            Text("Immersive sim")
                                .font(.system(size: 9))
                                .opacity(0.8)
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                    .tint(controller.xrReferenceFrameMode == .cabinWindshield ? xrSwiftColor(AvionicsColorSystem.active) : nil)
                    .controlSize(.small)
                }
            }
        }
    }

    private func cockpitFeedDetailText(_ cf: CockpitFeedSummary) -> String {
        if cf.activeSenderId != 0 {
            let source = cf.activeSourceLabel.isEmpty ? "iPhone / iPad" : cf.activeSourceLabel
            let cage = cf.mountCagedFallback ? " · Caged IMU" : ""
            return "\(source) · ChaCha20-Poly1305\(cage)"
        }
        if cf.hasKey {
            return "Waiting for same-account iPhone or iPad (_sokoly-feed._udp)"
        }
        return "Sign in with Passkey in Account & Sync to unlock"
    }

    private func isConnected(to sim: DiscoveredSimulatorPanel) -> Bool {
        let label = "\(sim.host) (\(sim.vehicle))"
        return controller.connectedSimulatorLabel == label && (controller.isConnextConnected || controller.externalSimPacketsReceived > 0)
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
