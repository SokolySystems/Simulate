import FlightDeckKit
import SwiftUI

/// One-line briefing result at the top of the map (design-briefing-map §5.1): five states,
/// per-count colours, never a negative claim ("no closures") unless the briefing is fresh and
/// for the current route. Tap opens the briefing panel.
struct PadBriefingResultBar: View {
    let summary: BriefingSummary
    let isPdfLoading: Bool
    let isFetching: Bool
    let onOpen: () -> Void
    let onRebrief: () -> Void

    var body: some View {
        Button(action: onOpen) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.system(size: 12, weight: .bold))
                    .foregroundStyle(iconColor)
                Text(summary.title)
                    .font(.system(size: 12, weight: .heavy, design: .monospaced))
                    .foregroundStyle(PadTheme.value)
                content
                if isPdfLoading, summary.state == .normal {
                    HStack(spacing: 4) {
                        ProgressView().controlSize(.mini)
                        Text("PDF")
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .foregroundStyle(PadTheme.label)
                    }
                }
                Image(systemName: "chevron.right")
                    .font(.system(size: 10, weight: .bold))
                    .foregroundStyle(PadTheme.label)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
        }
        .buttonStyle(.plain)
        .cockpitFloatingCapsule(borderTint: borderTint)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Opens the briefing panel")
    }

    @ViewBuilder
    private var content: some View {
        switch summary.state {
        case .fetching:
            Text("Getting briefing…")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(PadTheme.label)
        case let .failed(message):
            Text(message)
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(PadTheme.label)
                .lineLimit(1)
        case .normal:
            counts(dimmed: false)
            if let fetched = summary.fetchedAt {
                Text("· \(Self.zulu(fetched))")
                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                    .foregroundStyle(PadTheme.label)
            }
            if let line = summary.closureLine, summary.closedUnsafeCount == 0 {
                Text("· \(line)")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(PadTheme.label)
                    .lineLimit(1)
            }
            weatherChips
        case let .stale(minutes):
            counts(dimmed: true)
            staleTag("\(minutes) min old")
        case .routeChanged:
            counts(dimmed: true)
            staleTag("Route changed")
        }
    }

    private func counts(dimmed: Bool) -> some View {
        HStack(spacing: 8) {
            countChip("Warning", summary.warningCount, PadTheme.warning, dimmed: dimmed)
            countChip("Caution", summary.cautionCount, PadTheme.caution, dimmed: dimmed)
            countChip("Info", summary.advisoryCount, PadTheme.label, dimmed: dimmed)
        }
    }

    private func countChip(_ label: String, _ n: Int, _ color: Color, dimmed: Bool) -> some View {
        HStack(spacing: 3) {
            Text("\(n)")
                .font(.system(size: 12, weight: .heavy, design: .monospaced))
                .foregroundStyle(dimmed || n == 0 ? PadTheme.disabled : color)
            Text(label)
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(dimmed ? PadTheme.disabled : PadTheme.label)
        }
    }

    @ViewBuilder
    private var weatherChips: some View {
        if summary.departureCategory != nil || summary.destinationCategory != nil {
            HStack(spacing: 4) {
                Text("·").foregroundStyle(PadTheme.label)
                categoryChip(summary.departureCategory)
                Text("→").font(.system(size: 10)).foregroundStyle(PadTheme.label)
                categoryChip(summary.destinationCategory)
            }
        }
    }

    private func categoryChip(_ cat: String?) -> some View {
        Text(cat ?? "—")
            .font(.system(size: 10.5, weight: .heavy, design: .monospaced))
            .foregroundStyle(Self.categoryColor(cat))
    }

    private func staleTag(_ text: String) -> some View {
        Button(action: onRebrief) {
            HStack(spacing: 4) {
                Image(systemName: "arrow.clockwise")
                Text("\(text) · Re-brief")
            }
            .font(.system(size: 10.5, weight: .bold))
            .foregroundStyle(isFetching ? PadTheme.disabled : PadTheme.caution)
        }
        .buttonStyle(.plain)
        .disabled(isFetching)
    }

    private var icon: String {
        switch summary.state {
        case .fetching: "arrow.triangle.2.circlepath"
        case .failed: "exclamationmark.icloud"
        case .stale, .routeChanged: "clock.badge.exclamationmark"
        case .normal: summary.warningCount > 0 ? "exclamationmark.octagon.fill" : "doc.text.fill"
        }
    }

    private var iconColor: Color {
        switch summary.state {
        case .normal: summary.warningCount > 0 ? PadTheme.warning : (summary.cautionCount > 0 ? PadTheme.caution : PadTheme.active)
        case .stale, .routeChanged: PadTheme.caution
        default: PadTheme.label
        }
    }

    private var borderTint: Color {
        summary.state == .normal && summary.warningCount > 0 ? PadTheme.warning.opacity(0.6) : PadTheme.separator
    }

    static func categoryColor(_ cat: String?) -> Color {
        switch cat {
        case "VFR": Color(red: 0.18, green: 0.75, blue: 0.36)
        case "MVFR": Color(red: 0.23, green: 0.51, blue: 0.96)
        case "IFR": Color(red: 0.94, green: 0.27, blue: 0.27)
        case "LIFR": Color(red: 0.85, green: 0.27, blue: 0.94)
        default: PadTheme.label
        }
    }

    static func zulu(_ date: Date) -> String {
        let f = DateFormatter()
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "HHmm'Z'"
        return f.string(from: date)
    }
}
