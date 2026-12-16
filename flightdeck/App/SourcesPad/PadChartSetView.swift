import SwiftUI
import UIKit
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
/// kept current: its next edition is fetched as soon as it is published. Supports map and list
/// multi-selection with batch download and removal.
struct PadChartSetView: View {
    let store: AeroDataPackStore
    let set: ChartSet
    @State private var query = ""
    @State private var confirmingRemoveAll = false
    @State private var confirmingRemoveSelected = false
    @State private var selectedIds: Set<String> = []
    @State private var mapFocusRequest: CoverageFocusRequest?

    private var text: PadChartSetText { .of(set) }
    private var listedIds: [String] { store.listedSheetIds(in: set) }
    private var supportsMultiSelect: Bool { listedIds.count > 1 }

    var body: some View {
        List {
            if listedIds.isEmpty {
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
                    Section {
                        ForEach(kept, id: \.self, content: row)
                    } header: {
                        sectionHeader(title: "On This iPad", ids: kept)
                    }
                }
                if !other.isEmpty {
                    Section {
                        ForEach(other, id: \.self, content: row)
                    } header: {
                        sectionHeader(title: "Available", ids: other)
                    }
                }
            }
        }
        .listStyle(.insetGrouped)
        .navigationTitle(text.title)
        .searchable(text: $query, prompt: "Search \(text.plural)")
        .refreshable { await store.refreshRemoteCatalog() }
        .safeAreaInset(edge: .bottom) {
            if supportsMultiSelect, !selectedIds.isEmpty {
                batchActionBar
            }
        }
        .onChange(of: listedIds) { _, currentIds in
            let valid = Set(currentIds)
            selectedIds = selectedIds.intersection(valid)
        }
        .confirmationDialog(
            "Remove all \(text.title) from this iPad?",
            isPresented: $confirmingRemoveAll,
            titleVisibility: .visible
        ) {
            Button("Remove All", role: .destructive) { store.removeAllSheets(in: set) }
        } message: {
            Text("They stop updating. You can download them again at any time.")
        }
        .confirmationDialog(
            "Remove \(installedSelectedIds.count) selected \(installedSelectedIds.count == 1 ? text.singular : text.plural)?",
            isPresented: $confirmingRemoveSelected,
            titleVisibility: .visible
        ) {
            Button("Remove Selected", role: .destructive) { removeSelected() }
        } message: {
            Text("They stop updating. You can download them again at any time.")
        }
    }

    private var filtered: [String] {
        guard !query.isEmpty else { return listedIds }
        return listedIds.filter { id in
            let sheet = listed(id)
            return (sheet?.title ?? id).localizedCaseInsensitiveContains(query)
                || (sheet?.states ?? []).contains { $0.caseInsensitiveCompare(query) == .orderedSame }
        }
    }

    private func listed(_ id: String) -> ChartSheets.Sheet? {
        store.currentSheet(id: id, in: set) ?? store.upcomingSheet(id: id, in: set)
    }

    private func toggleSelection(_ id: String) {
        guard supportsMultiSelect else { return }
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        if selectedIds.contains(id) {
            selectedIds.remove(id)
        } else {
            selectedIds.insert(id)
        }
    }

    // MARK: - Selection Summaries

    private var selectedOrderedIds: [String] {
        listedIds.filter { selectedIds.contains($0) }
    }

    private var missingSelectedIds: [String] {
        selectedOrderedIds.filter { id in
            let phase = store.activity.phase(of: .sheet(set.keyPrefix + id))
            if let phase, phase.isActive { return false }
            let subscribed = store.isSubscribed(id, in: set)
            let currentReady = store.currentSheet(id: id, in: set).map(store.isSheetInstalled) ?? true
            let upcomingReady = store.upcomingSheet(id: id, in: set).map(store.isSheetInstalled) ?? true
            return !(subscribed && currentReady && upcomingReady)
        }
    }

    private var activeSelectedIds: [String] {
        selectedOrderedIds.filter { id in
            store.activity.phase(of: .sheet(set.keyPrefix + id))?.isActive == true
        }
    }

    private var installedSelectedIds: [String] {
        selectedOrderedIds.filter { id in
            store.isSubscribed(id, in: set)
        }
    }

    private var missingSelectedBytes: Int64 {
        missingSelectedIds.reduce(Int64(0)) { total, id in
            let currentBytes = store.currentSheet(id: id, in: set).flatMap {
                store.isSheetInstalled($0) ? nil : $0.bytes
            } ?? 0
            let upcomingBytes = store.upcomingSheet(id: id, in: set).flatMap {
                store.isSheetInstalled($0) ? nil : $0.bytes
            } ?? 0
            return total + (currentBytes > 0 ? currentBytes : (listed(id)?.bytes ?? 0)) + upcomingBytes
        }
    }

    private func removeSelected() {
        let targets = installedSelectedIds
        for id in targets {
            store.removeSheet(id: id, in: set)
            selectedIds.remove(id)
        }
    }

    // MARK: - Section Headers & Batch Bar

    @ViewBuilder
    private func sectionHeader(title: String, ids: [String]) -> some View {
        HStack {
            Text(title)
            Spacer()
            if supportsMultiSelect, ids.count > 1 {
                let allPicked = ids.allSatisfy { selectedIds.contains($0) }
                Button(allPicked ? "Deselect \(query.isEmpty ? "All" : "Visible")" : "Select \(query.isEmpty ? "All" : "Visible") (\(ids.count))") {
                    if allPicked {
                        selectedIds.subtract(ids)
                    } else {
                        selectedIds.formUnion(ids)
                    }
                }
                .font(.caption.weight(.medium))
                .textCase(nil)
            }
        }
    }

    private var batchActionBar: some View {
        let missing = missingSelectedIds
        let active = activeSelectedIds
        let installed = installedSelectedIds
        let subtitle: String = {
            if !active.isEmpty && missing.isEmpty {
                return "\(active.count) downloading"
            }
            if !missing.isEmpty {
                return "\(missing.count) to download · \(PadDownloadProductStyle.size(missingSelectedBytes))"
            }
            return "Already downloaded"
        }()

        return VStack(spacing: 0) {
            Divider()
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("\(selectedIds.count) selected")
                        .font(.subheadline.weight(.semibold))
                        .monospacedDigit()
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                }
                Spacer()
                if !active.isEmpty {
                    Button("Stop (\(active.count))", role: .cancel) {
                        for id in active {
                            store.stopSheetDownload(id: id, in: set)
                        }
                    }
                    .buttonStyle(.bordered)
                }
                if !installed.isEmpty && active.isEmpty {
                    Button("Remove (\(installed.count))", role: .destructive) {
                        if installed.count > 1 {
                            confirmingRemoveSelected = true
                        } else {
                            removeSelected()
                        }
                    }
                    .buttonStyle(.bordered)
                }
                if !missing.isEmpty {
                    Button("Download (\(missing.count))") {
                        store.downloadSheets(ids: missing, in: set)
                        selectedIds.subtract(missing)
                    }
                    .buttonStyle(.borderedProminent)
                }
                Button("Clear") {
                    selectedIds.removeAll()
                }
                .buttonStyle(.borderless)
                .font(.subheadline)
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
        }
        .background(.ultraThinMaterial)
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

    /// Progress of the shared queue, which may also hold products or members of another set.
    private func queueProgress(active _: [AeroDownloadItem: AeroDownloadPhase]) -> some View {
        let activity = store.activity
        let totalItems = max(activity.totalBatchItems, activity.queueEntries.count)
        let current = activity.currentTransfers.first
        let waiting = activity.queuedTransfers.count
        let currentText: String = if let current {
            if case .verifying = current.phase {
                "Verifying \(current.category) · \(current.title)"
            } else {
                "\(current.category) · \(current.title) (\(Int(current.fraction * 100))%)"
            }
        } else if let firstQueued = activity.queuedTransfers.first {
            "Waiting: \(firstQueued.category) · \(firstQueued.title)"
        } else {
            "Starting…"
        }
        return VStack(alignment: .leading, spacing: 6) {
            ProgressView(value: activity.overallFraction)
            HStack {
                Text(waiting > 0 ? "\(currentText) · +\(waiting) queued" : currentText)
                    .lineLimit(1)
                Spacer()
                Text(
                    totalItems > 0
                        ? "\(activity.completedBatchItems)/\(totalItems) · \(PadDownloadProductStyle.size(activity.remainingBytes)) left"
                        : "\(PadDownloadProductStyle.size(activity.remainingBytes)) left"
                )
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

    /// The set on a `maplibre-rs` globe: tapping toggles multi-selection for batch downloads.
    @ViewBuilder private var coverageSection: some View {
        let items = PadCoverageItem.members(of: set, in: store)
        if items.count == 1 || CoverageArea.distinguish(items.map(\.area)) {
            Section {
                PadCoverageMap(
                    items: items,
                    selectedIds: $selectedIds,
                    focusRequest: mapFocusRequest
                )
                .frame(height: 380)
                .listRowInsets(EdgeInsets())
            } footer: {
                HStack(spacing: 12) {
                    legend("Downloaded", .installed)
                    legend("Downloading", .downloading)
                    legend("Available", .available)
                    if items.count > 1 {
                        selectedLegend
                        Spacer()
                        Text("Tap regions to multi-select")
                    } else {
                        Spacer()
                    }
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

    private var selectedLegend: some View {
        HStack(spacing: 5) {
            RoundedRectangle(cornerRadius: 2)
                .fill(Color.yellow.opacity(0.35))
                .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(Color.yellow, lineWidth: 1.4))
                .frame(width: 12, height: 9)
            Text("Selected")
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
        let isSelected = supportsMultiSelect && selectedIds.contains(id)
        let status = PadChartSetRowStatus(
            phase: phase, bytes: sheet?.bytes ?? 0, subscribed: subscribed,
            currentReady: currentReady, upcoming: upcoming, upcomingReady: upcomingReady
        )
        return HStack(spacing: 12) {
            if supportsMultiSelect {
                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                    .font(.title3)
                    .foregroundStyle(isSelected ? Color.yellow : Color.secondary.opacity(0.45))
            }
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
        .listRowBackground(isSelected ? Color.yellow.opacity(0.08) : nil)
        .contentShape(Rectangle())
        .onTapGesture { toggleSelection(id) }
        .swipeActions(edge: .trailing) {
            if subscribed {
                Button("Remove", role: .destructive) { store.removeSheet(id: id, in: set) }
            }
        }
        .contextMenu {
            if supportsMultiSelect {
                Button(
                    isSelected ? "Deselect" : "Select for Batch Action",
                    systemImage: isSelected ? "checkmark.circle.badge.xmark" : "checkmark.circle"
                ) {
                    toggleSelection(id)
                }
            }
            if let sheet,
               let area = CoverageArea(id: id, bounds: sheet.bounds, coverage: sheet.coverage),
               area.isLocalized {
                Button("Show on Map", systemImage: "scope") {
                    mapFocusRequest = CoverageFocusRequest(areas: [area])
                }
            }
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
            return PadCoverageItem(area: area, title: sheet.title, state: state)
        }
    }
}
