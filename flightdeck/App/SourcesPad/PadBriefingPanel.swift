import FlightDeckKit
import SwiftUI

/// Briefing panel (design-briefing-map §5.3): groups in route order (departure → en route →
/// destination → other). Warning and caution items are always listed one by one; advisory and
/// info items fold into one line per group until opened. Tapping an item expands its text and,
/// on the ground, flies the map to it.
struct PadBriefingPanel: View {
    let summary: BriefingSummary
    let filters: Set<BriefingItemFilter>
    let filterCounts: [BriefingItemFilter: Int]
    let selectedItemId: String?
    let onToggleFilter: (BriefingItemFilter) -> Void
    let onSoloFilter: (BriefingItemFilter) -> Void
    /// Group to scroll to and open (a tapped airport badge).
    @Binding var focusGroupId: String?
    let onSelect: (BriefingAttentionItem) -> Void
    /// Opens the official PDF (nil = from the start); nil when the PDF has not arrived yet.
    let onOpenPdf: ((BriefingAttentionItem?) -> Void)?
    let isPdfLoading: Bool
    let pdfErrorMessage: String?
    let onRetryPdf: (() -> Void)?
    let onClose: () -> Void

    @State private var openFolds: Set<String> = []
    @State private var expandedItem: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            filterChips
            Divider().overlay(PadTheme.separator)
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 12) {
                        ForEach(summary.groups) { group in
                            groupView(group).id(group.id)
                        }
                    }
                    .padding(12)
                }
                .onAppear { scroll(proxy) }
                .onChange(of: focusGroupId) { _, _ in scroll(proxy) }
            }
        }
        .frame(width: 380)
        .frame(maxHeight: .infinity)
        .cockpitFloatingChrome(cornerRadius: 16)
    }

    private func scroll(_ proxy: ScrollViewProxy) {
        guard let id = focusGroupId else { return }
        openFolds.insert(id)
        withAnimation(.easeOut(duration: 0.2)) { proxy.scrollTo(id, anchor: .top) }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Briefing · \(summary.title)")
                    .font(.system(size: 14, weight: .heavy))
                    .foregroundStyle(PadTheme.value)
                HStack(spacing: 8) {
                    Text("\(summary.warningCount) warning").foregroundStyle(summary.warningCount > 0 ? PadTheme.warning : PadTheme.label)
                    Text("\(summary.cautionCount) caution").foregroundStyle(summary.cautionCount > 0 ? PadTheme.caution : PadTheme.label)
                    Text("\(summary.advisoryCount) info").foregroundStyle(PadTheme.label)
                }
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                if let line = summary.closureLine {
                    Text(line).font(.system(size: 11)).foregroundStyle(PadTheme.label)
                }
            }
            Spacer()
            pdfButton(nil)
            Button(action: onClose) {
                Image(systemName: "xmark.circle.fill")
                    .font(.system(size: 20))
                    .foregroundStyle(PadTheme.label)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close briefing panel")
        }
        .padding(12)
    }

    /// §5.3 filter chips: tap toggles a category, long-press shows only that one. The map follows.
    private var filterChips: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(BriefingItemFilter.allCases) { filter in
                    let on = filters.contains(filter)
                    let n = filterCounts[filter] ?? 0
                    Text("\(filter.rawValue) \(n)")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(on ? PadTheme.background : (n == 0 ? PadTheme.disabled : PadTheme.label))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(Capsule().fill(on ? PadTheme.commanded.opacity(n == 0 ? 0.35 : 0.85) : PadTheme.surface))
                        .overlay(Capsule().strokeBorder(PadTheme.separator, lineWidth: on ? 0 : 1))
                        .onTapGesture { onToggleFilter(filter) }
                        .onLongPressGesture { onSoloFilter(filter) }
                        .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
                }
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 10)
        }
    }

    private func groupView(_ group: BriefingSummary.Group) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(group.title)
                    .font(.system(size: 12, weight: .heavy, design: .monospaced))
                    .foregroundStyle(focusGroupId == group.id ? PadTheme.commanded : PadTheme.value)
                Spacer()
                Text("\(group.attention.count + group.other.count)")
                    .font(.system(size: 11, weight: .bold, design: .monospaced))
                    .foregroundStyle(PadTheme.label)
            }
            ForEach(group.attention) { item in row(item) }
            if !group.other.isEmpty {
                let open = openFolds.contains(group.id)
                Button {
                    withAnimation(.easeOut(duration: 0.15)) {
                        if open { openFolds.remove(group.id) } else { openFolds.insert(group.id) }
                    }
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: open ? "chevron.down" : "chevron.right")
                            .font(.system(size: 10, weight: .bold))
                        Text("\(group.other.count) more · \(group.otherBreakdown)")
                            .font(.system(size: 11, weight: .semibold))
                            .lineLimit(1)
                        Spacer()
                    }
                    .foregroundStyle(PadTheme.label)
                    .padding(.vertical, 4)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                if open {
                    ForEach(group.other) { item in row(item) }
                }
            }
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 10).fill(PadTheme.surface.opacity(0.6)))
    }

    private func row(_ item: BriefingAttentionItem) -> some View {
        let expanded = expandedItem == item.id
        return Button {
            withAnimation(.easeOut(duration: 0.15)) { expandedItem = expanded ? nil : item.id }
            onSelect(item)
        } label: {
            HStack(alignment: .top, spacing: 8) {
                RoundedRectangle(cornerRadius: 2)
                    .fill(Self.color(item.severity))
                    .frame(width: 4)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(item.title)
                            .font(.system(size: 12, weight: .bold, design: .monospaced))
                            .foregroundStyle(PadTheme.value)
                        if let alt = item.altitudeLabel {
                            Text(alt)
                                .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                                .foregroundStyle(PadTheme.label)
                        }
                    }
                    if let passing = item.passing {
                        Text("Passing \(Self.zulu(passing.earliest))–\(Self.zulu(passing.latest))")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(PadTheme.caution)
                    }
                    Text(expanded ? (item.plainText.isEmpty ? item.summary : item.plainText) : item.summary)
                        .font(.system(size: 11.5))
                        .foregroundStyle(PadTheme.value.opacity(0.9))
                        .lineLimit(expanded ? nil : 2)
                        .multilineTextAlignment(.leading)
                    if expanded, !item.encodedText.isEmpty, item.encodedText != item.plainText {
                        Text(item.encodedText)
                            .font(.system(size: 10.5, design: .monospaced))
                            .foregroundStyle(PadTheme.label)
                            .textSelection(.enabled)
                    }
                    if expanded, let effective = item.effective {
                        Text(Self.window(effective))
                            .font(.system(size: 10.5, design: .monospaced))
                            .foregroundStyle(PadTheme.label)
                    }
                    if expanded {
                        pdfButton(item)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.vertical, 4)
            .padding(.horizontal, 4)
            .background(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(PadTheme.commanded, lineWidth: selectedItemId == item.id ? 1.5 : 0)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private func pdfButton(_ item: BriefingAttentionItem?) -> some View {
        if let onOpenPdf {
            Button { onOpenPdf(item) } label: {
                Label(item == nil ? "PDF" : "View in PDF", systemImage: "doc.richtext")
                    .font(.system(size: 11.5, weight: .bold))
                    .foregroundStyle(PadTheme.commanded)
            }
            .buttonStyle(.plain)
            .padding(.trailing, 8)
        } else if isPdfLoading {
            HStack(spacing: 4) {
                ProgressView().controlSize(.mini)
                Text("PDF").font(.system(size: 11, weight: .bold))
            }
            .foregroundStyle(PadTheme.label)
            .padding(.trailing, 8)
        } else if let pdfErrorMessage, let onRetryPdf {
            Button(action: onRetryPdf) {
                Label("Retry PDF", systemImage: "arrow.clockwise.circle")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(PadTheme.caution)
            }
            .buttonStyle(.plain)
            .help(pdfErrorMessage)
            .padding(.trailing, 8)
        }
    }

    static func color(_ severity: BriefingSeverity) -> Color {
        switch severity {
        case .warning: PadTheme.warning
        case .caution: PadTheme.caution
        case .advisory: Color(red: 0.55, green: 0.60, blue: 0.68)
        case .info: PadTheme.disabled
        }
    }

    static func zulu(_ date: Date) -> String { PadBriefingResultBar.zulu(date) }

    static func window(_ e: BriefingEffectiveTime) -> String {
        let f = DateFormatter()
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "MMM d HHmm'Z'"
        let a = e.start.map(f.string(from:)) ?? "…"
        let b = e.end.map(f.string(from:)) ?? "until further notice"
        return "Effective \(a) – \(b)"
    }
}
