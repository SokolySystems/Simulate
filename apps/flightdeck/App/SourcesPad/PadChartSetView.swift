import SwiftUI
import FlightDeckKit

/// How a chart set is named on screen.
struct PadChartSetText {
    let title: String
    let singular: String
    let plural: String
    let symbol: String
    let tint: Color

    static func of(_ set: ChartSet) -> PadChartSetText {
        switch set {
        case .dtppVolumes:
            PadChartSetText(title: "Procedure Charts", singular: "volume", plural: "volumes",
                            symbol: "doc.richtext", tint: .indigo)
        case .terrainGlobal:
            PadChartSetText(title: "World Terrain", singular: "pack", plural: "packs",
                            symbol: "mountain.2", tint: .brown)
        case .terrainRegions:
            PadChartSetText(title: "Detailed Terrain", singular: "region", plural: "regions",
                            symbol: "mountain.2.fill", tint: .brown)
        default:
            PadChartSetText(title: "Sectional Charts", singular: "sheet", plural: "sheets",
                            symbol: "map", tint: .teal)
        }
    }
}

/// One chart set, member by member: Sectional sheets or d-TPP volumes. Each downloaded member is
/// kept current: its next edition is fetched as soon as it is published. Members download one at
/// a time with progress.
struct PadChartSetView: View {
    let store: AeroDataPackStore
    let set: ChartSet
    @State private var query = ""
    @State private var confirmingRemoveAll = false
    @State private var selectedId: String?

    private var text: PadChartSetText { .of(set) }

    var body: some View {
        List {
            if store.listedSheetIds(in: set).isEmpty {
                ContentUnavailableView(
                    "No \(text.plural.capitalized) Published",
                    systemImage: text.symbol,
                    description: Text("Pull down to check again.")
                )
            } else {
                summarySection
                coverageSection
                let kept = filtered.filter { store.isSubscribed($0, in: set) }
                let other = filtered.filter { !store.isSubscribed($0, in: set) }
                if !kept.isEmpty {
                    Section("On This iPad") { ForEach(kept, id: \.self, content: row) }
                }
                if !other.isEmpty {
                    Section("Available") { ForEach(other, id: \.self, content: row) }
                }
            }
        }
        .listStyle(.insetGrouped)
        .navigationTitle(text.title)
        .searchable(text: $query, prompt: "Search \(text.plural)")
        .refreshable { await store.refreshRemoteCatalog() }
        .confirmationDialog(
            "Remove all \(text.title) from this iPad?",
            isPresented: $confirmingRemoveAll,
            titleVisibility: .visible
        ) {
            Button("Remove All", role: .destructive) { store.removeAllSheets(in: set) }
        } message: {
            Text("They stop updating. You can download them again at any time.")
        }
    }

    private var filtered: [String] {
        let ids = store.listedSheetIds(in: set)
        guard !query.isEmpty else { return ids }
        return ids.filter { id in
            let sheet = listed(id)
            return (sheet?.title ?? id).localizedCaseInsensitiveContains(query)
                || (sheet?.states ?? []).contains { $0.caseInsensitiveCompare(query) == .orderedSame }
        }
    }

    private func listed(_ id: String) -> ChartSheets.Sheet? {
        store.currentSheet(id: id, in: set) ?? store.upcomingSheet(id: id, in: set)
    }

    // MARK: - Summary

    private var summarySection: some View {
        let current = store.currentSheets(of: set)
        let installed = current.filter(store.isSheetInstalled)
        let missing = current.filter { !store.isSheetInstalled($0) }
        let missingBytes = missing.reduce(Int64(0)) { $0 + $1.bytes }
        let active = store.activity.phases.filter { item, phase in
            if case .sheet = item { return phase.isActive }
            return false
        }
        let busyHere = store.isDownloading(in: set)
        return Section {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("\(installed.count) of \(current.count) \(text.plural) downloaded")
                            .font(.headline)
                        Text(validityLine)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    if busyHere {
                        Button("Stop", role: .cancel) { store.stopSheetDownloads(in: set) }
                            .buttonStyle(.bordered)
                    } else if !missing.isEmpty {
                        Button("Download All") { store.downloadAllSheets(in: set) }
                            .buttonStyle(.borderedProminent)
                    }
                }
                if !active.isEmpty {
                    queueProgress(active: active)
                } else if !missing.isEmpty {
                    Text("Download All fetches the remaining \(missing.count) \(text.plural) (\(PadDownloadProductStyle.size(missingBytes))) and keeps every \(text.singular) updated.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.vertical, 4)
        } footer: {
            if !installed.isEmpty {
                Button("Remove All \(text.plural.capitalized)…", role: .destructive) { confirmingRemoveAll = true }
                    .font(.footnote)
                    .padding(.top, 4)
            }
        }
    }

    /// Progress of the shared queue, which may also hold members of another set.
    private func queueProgress(active: [AeroDownloadItem: AeroDownloadPhase]) -> some View {
        let current = active.first { _, phase in
            if case .downloading = phase { return true }
            if case .verifying = phase { return true }
            return false
        }
        let name: String = {
            guard case .sheet(let key)? = current?.key else { return "Starting" }
            for other in ChartSet.all where other.ownsKey(key) {
                let id = other.memberId(ofKey: key)
                return (store.currentSheet(id: id, in: other) ?? store.upcomingSheet(id: id, in: other))?.title ?? id
            }
            return key
        }()
        let waiting = active.count - (current == nil ? 0 : 1)
        let activity = store.activity
        let left = max(activity.sheetQueueBytesTotal - activity.sheetQueueBytesDone, 0)
        return VStack(alignment: .leading, spacing: 6) {
            ProgressView(value: activity.sheetQueueFraction)
            HStack {
                Text(waiting > 0 ? "\(name), then \(waiting) more" : name)
                Spacer()
                Text("\(PadDownloadProductStyle.size(left)) left")
            }
            .font(.footnote)
            .foregroundStyle(.secondary)
            .monospacedDigit()
        }
    }

    private var validityLine: String {
        guard let first = store.currentSheets(of: set).first else { return "Next edition published" }
        var line = "Valid until \(PadDownloadProductStyle.day(first.effectiveUntilUtc))"
        if let next = store.upcomingSheets(of: set).first {
            line += " · next edition \(PadDownloadProductStyle.day(next.effectiveFromUtc)) published"
        }
        return line
    }

    // MARK: - Coverage

    /// The set on a globe, when it can tell members apart (or is one world-wide pack): a tap on
    /// a region selects it and shows its row under the map.
    @ViewBuilder private var coverageSection: some View {
        let items = PadCoverageItem.members(of: set, in: store)
        if items.count == 1 || CoverageArea.distinguish(items.map(\.area)) {
            Section {
                PadCoverageMap(items: items, selection: $selectedId)
                    .frame(height: 380)
                    .listRowInsets(EdgeInsets())
                if let selectedId, listed(selectedId) != nil {
                    row(selectedId)
                }
            } footer: {
                HStack(spacing: 14) {
                    legend("Downloaded", .installed)
                    legend("Downloading", .downloading)
                    legend("Available", .available)
                    Spacer()
                    if items.count > 1 { Text("Tap a region to select it") }
                }
                .font(.footnote)
            }
        }
    }

    private func legend(_ label: String, _ state: PadCoverageState) -> some View {
        HStack(spacing: 5) {
            RoundedRectangle(cornerRadius: 2)
                .fill(state.fill)
                .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(state.stroke, lineWidth: 1))
                .frame(width: 12, height: 9)
            Text(label)
        }
    }

    // MARK: - Rows

    private func row(_ id: String) -> some View {
        let current = store.currentSheet(id: id, in: set)
        let upcoming = store.upcomingSheet(id: id, in: set)
        let currentReady = current.map(store.isSheetInstalled) ?? true
        let upcomingReady = upcoming.map(store.isSheetInstalled) ?? true
        let subscribed = store.isSubscribed(id, in: set)
        let phase = store.activity.phase(of: .sheet(set.keyPrefix + id))
        let sheet = current ?? upcoming
        let status = PadChartSetRowStatus(
            phase: phase, bytes: sheet?.bytes ?? 0, subscribed: subscribed,
            currentReady: currentReady, upcoming: upcoming, upcomingReady: upcomingReady
        )
        return HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(sheet?.title ?? id)
                if let states = sheet?.states, !states.isEmpty {
                    Text(states.joined(separator: ", "))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Text(status.text)
                    .font(.subheadline)
                    .foregroundStyle(status.isFailure ? Color.red : Color.secondary)
                    .lineLimit(2)
                    .monospacedDigit()
            }
            Spacer()
            PadDownloadControl(
                phase: phase,
                isInstalled: subscribed && currentReady && upcomingReady,
                download: { store.downloadSheets(ids: [id], in: set) },
                cancel: { store.stopSheetDownload(id: id, in: set) }
            )
        }
        .contentShape(Rectangle())
        .onTapGesture { selectedId = id }
        .swipeActions(edge: .trailing) {
            if subscribed {
                Button("Remove", role: .destructive) { store.removeSheet(id: id, in: set) }
            }
        }
        .contextMenu {
            if subscribed {
                Button("Remove Download", systemImage: "trash", role: .destructive) { store.removeSheet(id: id, in: set) }
            } else {
                Button("Download", systemImage: "arrow.down.circle") { store.downloadSheets(ids: [id], in: set) }
            }
        }
    }
}

/// The status line under a chart-set member.
private struct PadChartSetRowStatus {
    let text: String
    let isFailure: Bool

    init(
        phase: AeroDownloadPhase?,
        bytes: Int64,
        subscribed: Bool,
        currentReady: Bool,
        upcoming: ChartSheets.Sheet?,
        upcomingReady: Bool
    ) {
        let size = PadDownloadProductStyle.size(bytes)
        isFailure = if case .failed = phase { true } else { false }
        switch phase {
        case .queued: text = "Waiting · \(size)"; return
        case .downloading(let fraction):
            text = "\(PadDownloadProductStyle.size(Int64(Double(bytes) * fraction))) of \(size)"; return
        case .verifying: text = "Verifying…"; return
        case .failed(let message): text = "Failed: \(message)"; return
        case nil: break
        }
        if !subscribed {
            text = size
        } else if !currentReady {
            text = "\(size) · current edition not downloaded"
        } else if let upcoming {
            let day = PadDownloadProductStyle.day(upcoming.effectiveFromUtc)
            text = upcomingReady ? "\(size) · \(day) edition ready" : "\(size) · \(day) edition waiting"
        } else {
            text = size
        }
    }
}

extension PadCoverageItem {
    /// Every listed member of `set` with a published area, coloured by what this iPad holds.
    @MainActor
    static func members(of set: ChartSet, in store: AeroDataPackStore) -> [PadCoverageItem] {
        store.listedSheetIds(in: set).compactMap { id in
            guard let sheet = store.currentSheet(id: id, in: set) ?? store.upcomingSheet(id: id, in: set),
                  let area = CoverageArea(id: id, bounds: sheet.bounds, coverage: sheet.coverage) else { return nil }
            let state: PadCoverageState = switch store.activity.phase(of: .sheet(sheet.key)) {
            case .failed: .failed
            case .some: .downloading
            case nil: store.isSubscribed(id, in: set) && store.isSheetInstalled(sheet) ? .installed : .available
            }
            return PadCoverageItem(area: area, state: state)
        }
    }
}
