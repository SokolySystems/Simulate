import FlightDeckKit
import SwiftUI

/// Bar at the bottom of the map: the data link, the flight plan, and what the aircraft is doing.
struct PadDockBar: View {
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    let camera: PadMapCamera
    @Binding var isPlanPresented: Bool
    @Binding var isReceiverPresented: Bool

    @Environment(\.dynamicTypeSize) private var textSize
    @Environment(\.padLayoutContext) private var layoutContext

    var body: some View {
        PadGlassContainer(spacing: PadStyle.Space.small) {
            VStack(spacing: PadStyle.Space.small) {
                if controller.isPreviewingTrack {
                    PadTrackPreviewStrip(controller: controller) {
                        controller.closeKmlPreview()
                        primaryMode = .map
                        camera.move(to: PadMapCameraMove(to: .wholeGlobeDefault))
                    }
                }
                let stacked = layoutContext.isCompact || textSize.isAccessibilitySize
                let layout = stacked
                    ? AnyLayout(VStackLayout(spacing: PadMetrics.controlSpacing))
                    : AnyLayout(HStackLayout(alignment: .bottom, spacing: PadMetrics.controlSpacing))
                layout {
                    HStack(spacing: PadMetrics.controlSpacing) {
                        link
                        plan
                    }
                    PadDockOwnship(controller: controller)
                }
            }
        }
        .frame(maxWidth: 1080)
    }

    private var link: some View {
        Button { isReceiverPresented = true } label: {
            PadDockLink(controller: controller).padDockButton()
        }
        .buttonStyle(.plain)
        .fixedSize(horizontal: true, vertical: false)
        .accessibilityHint("Opens receivers and sensors")
    }

    private var plan: some View {
        Button { isPlanPresented = true } label: {
            PadDockPlan(controller: controller).padDockButton()
        }
        .buttonStyle(.plain)
        .accessibilityHint("Opens the flight plan")
    }
}

/// Where traffic comes from and how much of it is on the map.
private struct PadDockLink: View {
    let controller: FlightDeckController

    var body: some View {
        HStack(spacing: PadStyle.Space.small) {
            Image(systemName: isLinked ? "antenna.radiowaves.left.and.right" : "antenna.radiowaves.left.and.right.slash")
                .foregroundStyle(isLinked ? PadTheme.active : .secondary)
            Text(isLinked ? "\(count)" : "Off")
        }
        .font(.padDetail.weight(.medium))
        .accessibilityElement()
        .accessibilityLabel("Traffic")
        .accessibilityValue(isLinked ? "\(count) aircraft from \(sources.joined(separator: " and "))" : "No receiver")
    }

    private var isLinked: Bool { controller.isPreviewingTrack || !sources.isEmpty }

    private var count: Int {
        let status = controller.panelStatus
        return max(status.totalTracks - status.omittedOwnshipTracks, 0)
    }

    private var sources: [String] {
        let status = controller.panelStatus
        return [
            controller.isGarminAccessoryConnected || controller.isConnextConnected || status.panelTracks > 0
                ? "the panel" : nil,
            // The app always listens for a receiver, so only its aircraft show that there is one.
            status.hardwareAdsbTracks > 0 ? "the receiver" : nil,
            controller.internetAdsbEnabled || status.internetAdsbTracks > 0 ? "the internet" : nil,
        ].compactMap { $0 }
    }
}

/// The presentation anchor survives a change of layout when the screen folds.
private struct PadDockOwnship: View {
    let controller: FlightDeckController
    @State private var isOpen = false
    @AppStorage("sokoly.efb.altimeterUnit") private var unit: AltimeterUnit = .inHg

    var body: some View {
        let tape = controller.hudAltimetry
        let wantsWeather = isOpen || tape?.setting != nil
        VStack(alignment: .trailing, spacing: PadMetrics.controlSpacing) {
            if let tape {
                PadAltimeterLine(controller: controller, tape: tape, unit: unit) { isOpen = true }
            }
            if UIDevice.current.userInterfaceIdiom == .pad {
                box(tape)
                    .popover(isPresented: $isOpen, arrowEdge: .bottom) {
                        PadBaroDial(controller: controller, unit: $unit)
                            .frame(idealWidth: 420, idealHeight: 620)
                            .presentationCompactAdaptation(.popover)
                    }
            } else {
                box(tape)
                    .sheet(isPresented: $isOpen) {
                        PadBaroDial(controller: controller, unit: $unit)
                            .padSheetHeights([.fraction(0.38), .large])
                            .presentationCompactAdaptation(.sheet)
                    }
            }
        }
        .task(id: wantsWeather) {
            guard wantsWeather else { return }
            while !Task.isCancelled {
                await controller.refreshAltimeterWeather(pageOpen: isOpen)
                do { try await Task.sleep(for: .seconds(10)) } catch { return }
            }
        }
        .transaction { $0.animation = nil }
    }

    private func box(_ tape: HudAltimetry?) -> some View {
        let values = DockValues(controller: controller, tape: tape, unit: unit)
        return Button { isOpen = true } label: {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: PadStyle.Space.medium) {
                    values.speed
                    values.height
                    values.track
                }
                .fixedSize()
                VStack(spacing: PadStyle.Space.tight) {
                    Text(values.height.label).font(.padNote).foregroundStyle(.secondary)
                    Text(values.height.value ?? "–").font(.padDetail.weight(.semibold))
                    HStack(spacing: PadStyle.Space.large) {
                        values.speed
                        values.track
                    }
                }
                .multilineTextAlignment(.center)
                .padding(.vertical, PadStyle.Space.small)
            }
            .padDockButton()
        }
        .buttonStyle(.plain)
        .disabled(tape == nil)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Ownship")
        .accessibilityValue(values.spoken)
        .accessibilityHint(tape == nil ? "" : "Opens the altimeter")
    }
}

@MainActor
private struct DockValues {
    let speed: PadDockValue
    let height: PadDockValue
    let track: PadDockValue
    let spoken: String

    init(controller: FlightDeckController, tape: HudAltimetry?, unit: AltimeterUnit) {
        let frame = controller.latestFrame
        let status = frame?.readings
        speed = PadDockValue(
            label: status?.speed == .held ? "GS held" : "GS",
            value: status?.speed == .lost ? nil : frame?.ownship.groundSpeedKt.map { String(format: "%.0f kt", $0) }
        )
        track = PadDockValue(
            label: status?.track == .held ? "Track held" : "Track",
            value: status?.track == .lost ? nil : frame?.ownship.groundTrackTrueDeg.map(PadFormat.course)
        )
        if let tape {
            let label = tape.altitudeLabel(unit: unit, device: PadDevice.name)
            let held = status?.height == .held && tape.source == .gps
            let approximate = status?.approximate == true && tape.source == .gps
            height = PadDockValue(
                label: held ? "\(label) held" : label,
                value: status?.height == .lost ? nil : tape.feet.map { (approximate ? "≈" : "") + PadFormat.feet($0) }
            )
        } else {
            // Only replay and other bodies use the non-altimeter frame value.
            let replay = controller.isPreviewingTrack
            let earth = controller.primaryBody == .earth
            let metres = status?.height == .lost || (earth && !replay) ? nil : status?.tapeMetres
            height = PadDockValue(label: "Altitude", value: metres.map {
                earth ? PadFormat.feet($0 / 0.3048) : String(format: "%.0f m", $0)
            })
        }
        let source = tape?.source == .panel ? "Panel" : nil
        let note = tape?.note(device: PadDevice.name)
        spoken = [speed.label, speed.value ?? "–", source, height.label, height.value ?? "–",
                  track.label, track.value ?? "–", note].compactMap { $0 }.joined(separator: ", ")
    }
}

extension View {
    /// Room and glass of a button in the dock.
    func padDockButton() -> some View {
        padding(.horizontal, PadStyle.Space.large)
            .frame(minHeight: PadStyle.target)
            .contentShape(Rectangle())
            .padGlass()
    }
}

/// A number under its name, small enough for the dock.
struct PadDockValue: View {
    let label: String
    let value: String?
    var tint: Color = .primary

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(label).font(.caption2).foregroundStyle(.secondary)
            Text(value ?? "–").font(.padDetail.weight(.semibold)).foregroundStyle(tint)
        }
        .lineLimit(1)
        .fixedSize()
        .accessibilityElement(children: .combine)
    }
}
