import SwiftUI
import FlightDeckKit

/// The trailing control of a download row, modelled on the App Store: a download arrow, a
/// progress ring while it transfers, and a checkmark once installed.
struct PadDownloadControl: View {
    let phase: AeroDownloadPhase?
    let isInstalled: Bool
    let download: () -> Void
    let cancel: (() -> Void)?

    var body: some View {
        switch phase {
        case .queued:
            ring(progress: nil)
        case .downloading(let fraction):
            ring(progress: fraction)
        case .verifying:
            ProgressView()
                .controlSize(.small)
                .frame(width: 28, height: 28)
                .accessibilityLabel("Verifying")
        case .failed:
            Button(action: download) {
                Image(systemName: "arrow.clockwise.circle")
                    .font(.system(size: 24, weight: .regular))
                    .foregroundStyle(.orange)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Retry download")
        case nil where isInstalled:
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 24))
                .symbolRenderingMode(.palette)
                .foregroundStyle(.white, .green)
                .accessibilityLabel("Downloaded")
        case nil:
            Button(action: download) {
                Image(systemName: "arrow.down.circle")
                    .font(.system(size: 24, weight: .regular))
                    .foregroundStyle(.tint)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Download")
        }
    }

    /// A circular track with a determinate arc, or a slowly spinning partial arc while queued.
    /// Drawn by hand so the look is the same on every iPadOS version.
    private func ring(progress: Double?) -> some View {
        Button {
            cancel?()
        } label: {
            ZStack {
                Circle()
                    .stroke(Color.secondary.opacity(0.3), lineWidth: 2.5)
                if let progress {
                    Circle()
                        .trim(from: 0, to: max(progress, 0.02))
                        .stroke(Color.accentColor, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                        .animation(.linear(duration: 0.2), value: progress)
                } else {
                    QueuedArc()
                }
                RoundedRectangle(cornerRadius: 1.5)
                    .fill(Color.accentColor)
                    .frame(width: 8, height: 8)
                    .opacity(cancel == nil ? 0 : 1)
            }
            .frame(width: 26, height: 26)
            .padding(1)
        }
        .buttonStyle(.plain)
        .disabled(cancel == nil)
        .accessibilityLabel(progress.map { "Downloading, \(Int($0 * 100)) percent" } ?? "Waiting to download")
    }
}

/// A partial arc that turns continuously, shown while an item waits in the queue.
private struct QueuedArc: View {
    @State private var turning = false

    var body: some View {
        Circle()
            .trim(from: 0, to: 0.25)
            .stroke(Color.secondary, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
            .rotationEffect(.degrees(turning ? 360 : 0))
            .animation(.linear(duration: 1.2).repeatForever(autoreverses: false), value: turning)
            .onAppear { turning = true }
    }
}

/// How the Downloads screens name and draw each product.
enum PadDownloadProductStyle {
    static func title(_ authority: AeroDataAuthority) -> String {
        switch authority {
        case .faaNasrAirspace: "Airspace"
        case .faaNasrWaypoints: "Airports, Navaids & Fixes"
        case .faaCifp: "Procedures & Airways"
        case .faaDtpp: "Approach Plates & Diagrams"
        case .faaVfrSectional: "Sectional (whole US)"
        case .faaVfrTerminal: "Terminal Area Charts"
        case .faaIfrLow: "IFR Enroute Low"
        case .faaIfrHigh: "IFR Enroute High"
        }
    }

    static func symbol(_ authority: AeroDataAuthority) -> String {
        switch authority {
        case .faaNasrAirspace: "square.stack.3d.up"
        case .faaNasrWaypoints: "mappin.and.ellipse"
        case .faaCifp: "point.topleft.down.to.point.bottomright.curvepath"
        case .faaDtpp: "doc.text.image"
        case .faaVfrSectional: "map"
        case .faaVfrTerminal: "building.2"
        case .faaIfrLow: "airplane"
        case .faaIfrHigh: "airplane.departure"
        }
    }

    static func tint(_ authority: AeroDataAuthority) -> Color {
        authority.isChartSeries ? .teal : .indigo
    }

    static func size(_ bytes: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
    }

    static func day(_ date: Date) -> String {
        date.formatted(.dateTime.day().month(.abbreviated))
    }
}

/// A rounded, filled icon in the style of Settings.
struct PadDownloadIcon: View {
    let symbol: String
    let tint: Color

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 15, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: 30, height: 30)
            .background(tint.gradient, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
    }
}
