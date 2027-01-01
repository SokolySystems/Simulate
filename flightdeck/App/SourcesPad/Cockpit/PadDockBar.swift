import FlightDeckKit
import SwiftUI

/// Bar at the bottom of the map: the data link, the flight plan, and what the aircraft is doing.
struct PadDockBar: View {
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    let camera: PadMapCamera
    @Binding var isPlanPresented: Bool
    @Binding var isReceiverPresented: Bool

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
                if layoutContext.isCompact {
                    HStack(spacing: PadStyle.Space.small) {
                        link
                        Spacer(minLength: PadStyle.Space.small)
                        PadDockOwnship(controller: controller)
                    }
                    plan
                } else {
                    HStack(spacing: PadStyle.Space.small) {
                        link
                        plan
                        PadDockOwnship(controller: controller)
                    }
                }
            }
        }
        .frame(maxWidth: 1080)
        // The bar floats over the map and has to leave most of it free.
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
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

/// Speed, altitude and track, or that there is no position.
private struct PadDockOwnship: View {
    let controller: FlightDeckController

    var body: some View {
        let frame = controller.latestFrame
        HStack(spacing: PadStyle.Space.medium) {
            if let frame, frame.readings.position != .lost || frame.readings.speed != .lost || frame.readings.height != .lost {
                let status = frame.readings
                let speed = status.speed == .lost ? nil : frame.ownship.groundSpeedKt
                let height = status.height == .lost ? nil : status.tapeMetres
                PadDockValue(
                    label: status.speed == .held ? "GS held" : "GS",
                    value: speed.map { String(format: "%.0f kt", $0) }
                )
                PadDockValue(
                    label: status.height == .held ? "Alt held" : "Altitude",
                    value: height.map { (status.approximate ? "≈" : "") + altitude($0) }
                )
                PadDockValue(
                    label: status.track == .held ? "Track held" : "Track",
                    value: status.track == .lost ? nil : frame.ownship.groundTrackTrueDeg.map(PadFormat.course)
                )
            } else {
                Text("No position").font(.padDetail).foregroundStyle(.secondary)
            }
        }
        .fixedSize()
        .padding(.horizontal, PadStyle.Space.large)
        .frame(minHeight: PadStyle.target)
        .padGlass(isInteractive: false)
        .accessibilityElement(children: .combine)
    }

    private func altitude(_ meters: Double) -> String {
        controller.primaryBody == .earth
            ? PadFormat.feet(meters / 0.3048) : String(format: "%.0f m", meters)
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
