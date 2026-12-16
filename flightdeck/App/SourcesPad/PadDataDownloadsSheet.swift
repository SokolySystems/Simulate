import SwiftUI
import FlightDeckKit

/// Charts, navigation data and terrain kept on the iPad. Each product or chart-set member the user downloads
/// is a subscription: it is verified against its published SHA-256, used offline, and replaced by
/// each new edition ahead of its effective date. An edition past its validity is never drawn.
struct PadDataDownloadsSheet: View {
    @Bindable var controller: FlightDeckController
    var mapCenterLatitude: Double = 39.5
    var mapCenterLongitude: Double = -105.0
    @Environment(\.dismiss) private var dismiss
    @State private var path: [PadDownloadsPage] = PadDownloadsPage.launchPath
    @State private var showQueue = false

    private var store: AeroDataPackStore { controller.dataPackStore }

    var body: some View {
        NavigationStack(path: $path) {
            List {
                statusSection
                Section("Charts") {
                    NavigationLink(value: PadDownloadsPage.chartSet(.sectional)) { chartSetRow(.sectional) }
                    ForEach([AeroDataAuthority.faaVfrTerminal, .faaIfrLow, .faaIfrHigh]) { productRow($0) }
                }
                Section {
                    nasrBundleRow
                    productRow(.faaCifp)
                    if store.listedSheetIds(in: .dtppVolumes).isEmpty {
                        productRow(.faaDtpp)
                    } else {
                        NavigationLink(value: PadDownloadsPage.chartSet(.dtppVolumes)) { chartSetRow(.dtppVolumes) }
                    }
                } header: {
                    Text("Navigation Data")
                } footer: {
                    Text("Downloaded items are checked against their published SHA-256 and update automatically when the FAA publishes a new edition. Navigation data changes every 28 days, charts every 56.")
                }
                Section {
                    NavigationLink(value: PadDownloadsPage.chartSet(.terrainGlobal)) { chartSetRow(.terrainGlobal) }
                    NavigationLink(value: PadDownloadsPage.chartSet(.terrainRegions)) { chartSetRow(.terrainRegions) }
                } header: {
                    Text("Terrain")
                } footer: {
                    Text("World Terrain gives 3D terrain anywhere without a connection. Detailed Terrain adds full resolution for the regions you fly; online, terrain the iPad does not hold is streamed.")
                }
                Section {
                    NavigationLink(value: PadDownloadsPage.advanced) {
                        Label("Advanced", systemImage: "gearshape")
                    }
                }
            }
            .listStyle(.insetGrouped)
            .navigationTitle("Downloads")
            .navigationBarTitleDisplayMode(.large)
            .navigationDestination(for: PadDownloadsPage.self) { page in
                switch page {
                case .chartSet(let set): PadChartSetView(store: store, set: set)
                case .advanced: PadDownloadsAdvancedView(store: store)
                }
            }
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .refreshable { await store.refreshRemoteCatalog() }
            .task { await store.refreshRemoteCatalog() }
        }
        .preferredColorScheme(.dark)
    }

    // MARK: - Status

    private var statusSection: some View {
        let pending = itemsNeedingDownload
        let upToDate = pending == 0
        return Section {
            HStack(spacing: 14) {
                Image(systemName: upToDate ? "checkmark.circle.fill" : "exclamationmark.circle.fill")
                    .font(.system(size: 34))
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(.white, upToDate ? Color.green : Color.orange)
                VStack(alignment: .leading, spacing: 2) {
                    Text(upToDate ? "Up to Date" : "\(pending) \(pending == 1 ? "Item" : "Items") to Download")
                        .font(.headline)
                    Text(statusDetail)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                if upToDate {
                    Button("Check Now") {
                        Task {
                            await store.refreshRemoteCatalog()
                            store.updateAllSubscriptions()
                        }
                    }
                    .buttonStyle(.bordered)
                    .disabled(store.activity.isBusy)
                } else {
                    Button("Update Now") { store.updateAllSubscriptions() }
                        .buttonStyle(.borderedProminent)
                        .disabled(store.activity.isBusy)
                }
            }
            .padding(.vertical, 4)
            if store.activity.isBusy {
                overallProgress
            }
        }
    }

    private var overallProgress: some View {
        let activity = store.activity
        let totalItems = max(activity.totalBatchItems, activity.queueEntries.count)
        let pct = Int(activity.overallFraction * 100)
        let transfers = activity.currentTransfers
        let queued = activity.queuedTransfers
        return VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(totalItems > 0 ? "Downloading · \(activity.completedBatchItems)/\(totalItems) done · \(pct)%" : "Downloading…")
                        .font(.subheadline.weight(.semibold))
                        .monospacedDigit()
                    if activity.totalBatchBytes > 0 {
                        Text("\(PadDownloadProductStyle.size(activity.completedBatchBytes)) of \(PadDownloadProductStyle.size(activity.totalBatchBytes)) · \(PadDownloadProductStyle.size(activity.remainingBytes)) left")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .monospacedDigit()
                    }
                }
                Spacer()
                Button("Stop All", role: .cancel) {
                    store.stopAllDownloads()
                }
                .font(.caption.weight(.semibold))
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            ProgressView(value: activity.overallFraction)

            ForEach(transfers) { entry in
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text("\(entry.category) · \(entry.title)")
                            .font(.caption.weight(.semibold))
                            .lineLimit(1)
                        if let edition = entry.editionLabel {
                            Text(edition)
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                        Spacer(minLength: 4)
                        Text(entryStatusText(entry))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .monospacedDigit()
                        Button {
                            cancelQueueEntry(entry)
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Stop \(entry.title)")
                    }
                    ProgressView(value: entry.fraction)
                        .controlSize(.mini)
                }
            }

            if !queued.isEmpty {
                DisclosureGroup(isExpanded: $showQueue) {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(queued) { entry in
                            HStack(spacing: 8) {
                                Text("\(entry.category) · \(entry.title)")
                                    .font(.caption)
                                    .lineLimit(1)
                                if let edition = entry.editionLabel {
                                    Text(edition)
                                        .font(.caption2)
                                        .foregroundStyle(.secondary)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 4)
                                if entry.totalBytes > 0 {
                                    Text(PadDownloadProductStyle.size(entry.totalBytes))
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                        .monospacedDigit()
                                }
                                Button {
                                    cancelQueueEntry(entry)
                                } label: {
                                    Image(systemName: "xmark.circle")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel("Remove \(entry.title) from queue")
                            }
                        }
                    }
                    .padding(.top, 4)
                } label: {
                    VStack(alignment: .leading, spacing: 1) {
                        Text("Up Next · \(queued.count) queued")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.primary)
                        Text(queuePreviewLine(queued))
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                }
            }
        }
        .padding(.vertical, 2)
    }

    private func entryStatusText(_ entry: AeroDownloadQueueEntry) -> String {
        if case .verifying = entry.phase {
            return "Verifying…"
        }
        let pct = Int(entry.fraction * 100)
        if entry.totalBytes > 0 {
            return "\(pct)% · \(PadDownloadProductStyle.size(entry.completedBytes)) / \(PadDownloadProductStyle.size(entry.totalBytes))"
        }
        return "\(pct)%"
    }

    private func queuePreviewLine(_ queued: [AeroDownloadQueueEntry]) -> String {
        let names = queued.prefix(2).map(\.title).joined(separator: ", ")
        return queued.count > 2 ? "\(names), +\(queued.count - 2) more" : names
    }

    private func cancelQueueEntry(_ entry: AeroDownloadQueueEntry) {
        switch entry.item {
        case .product(let authority):
            store.stopProductDownload(authority)
        case .sheet(let key):
            for set in ChartSet.all where set.ownsKey(key) {
                store.stopSheetDownload(id: set.memberId(ofKey: key), in: set)
                break
            }
        }
    }

    private var statusDetail: String {
        var parts: [String] = []
        if let checked = store.lastCatalogCheckUtc {
            parts.append("Checked \(checked.formatted(.relative(presentation: .named)))")
        }
        let used = storageUsed
        parts.append(used > 0 ? "\(PadDownloadProductStyle.size(used)) on this iPad" : "Nothing downloaded yet")
        return parts.joined(separator: " · ")
    }

    /// Subscribed products without a valid edition, plus subscribed sheets missing the edition in effect.
    private var itemsNeedingDownload: Int {
        let nasr = AeroDataPackStore.nasrBundleAuthorities
        let nasrSubscribed = nasr.contains { store.subscriptions.products.contains($0) }
        let nasrMissing = nasr.contains { !isCurrent($0) }
        let hideDtppProduct = !store.listedSheetIds(in: .dtppVolumes).isEmpty
        let otherProducts = store.subscriptions.products.filter {
            !nasr.contains($0) && !(hideDtppProduct && $0 == .faaDtpp) && !isCurrent($0)
        }.count
        let sheets = ChartSet.all.flatMap { store.currentSheets(of: $0) }.filter {
            store.subscriptions.sheets.contains($0.key) && !store.isSheetInstalled($0)
        }.count
        return (nasrSubscribed && nasrMissing ? 1 : 0) + otherProducts + sheets
    }

    private var storageUsed: Int64 {
        let packs = store.installedPacks.filter { !$0.isBundledSeed }.reduce(Int64(0)) { $0 + $1.sizeBytes }
        let sheets = ChartSet.all
            .flatMap { store.currentSheets(of: $0) + store.upcomingSheets(of: $0) }
            .filter(store.isSheetInstalled)
            .reduce(Int64(0)) { $0 + $1.bytes }
        return packs + sheets
    }

    // MARK: - Rows

    private func chartSetRow(_ set: ChartSet) -> some View {
        let text = PadChartSetText.of(set)
        let listed = store.currentSheets(of: set)
        let installed = listed.filter(store.isSheetInstalled)
        let setEntries = store.activity.queueEntries.filter { entry in
            if case .sheet(let key) = entry.item { return set.ownsKey(key) }
            return false
        }
        let activeEntry = setEntries.first {
            if case .downloading = $0.phase { return true }
            if case .verifying = $0.phase { return true }
            return false
        }
        let waitingCount = setEntries.filter { $0.phase == .queued }.count
        let detail: String = if let activeEntry {
            if case .verifying = activeEntry.phase {
                "Verifying \(activeEntry.title)…" + (waitingCount > 0 ? " · \(waitingCount) queued" : "")
            } else {
                "Downloading \(activeEntry.title) (\(Int(activeEntry.fraction * 100))%)" + (waitingCount > 0 ? " · \(waitingCount) queued" : "")
            }
        } else if !setEntries.isEmpty {
            "\(setEntries.count) \(setEntries.count == 1 ? text.singular : text.plural) waiting in queue"
        } else if listed.isEmpty {
            store.lastCatalogCheckUtc == nil ? "Checking for \(text.plural)…" : "No \(text.plural) published yet"
        } else if installed.isEmpty {
            "\(listed.count) \(text.plural) · choose which to download"
        } else {
            "\(installed.count) of \(listed.count) \(text.plural) · "
                + PadDownloadProductStyle.size(installed.reduce(Int64(0)) { $0 + $1.bytes })
        }
        let rowPhase: AeroDownloadPhase? = activeEntry?.phase ?? (setEntries.isEmpty ? (store.isDownloading(in: set) ? .queued : nil) : .queued)
        return HStack(spacing: 12) {
            PadCoverageThumbnail(items: PadCoverageItem.members(of: set, in: store)) {
                PadDownloadIcon(symbol: text.symbol, tint: text.tint)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(text.title)
                Text(detail)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                    .monospacedDigit()
            }
            Spacer()
            if let rowPhase {
                PadDownloadControl(
                    phase: rowPhase,
                    isInstalled: false,
                    download: {},
                    cancel: nil
                )
            }
        }
    }

    private var nasrBundleRow: some View {
        let authorities = AeroDataPackStore.nasrBundleAuthorities
        let phase = store.bundleDownloadPhase(for: authorities)
        let status = nasrBundleStatus(authorities, phase: phase)
        let installed = authorities.allSatisfy(isCurrent) && store.isProductBundleSubscribed(authorities)
        return HStack(spacing: 12) {
            PadCoverageThumbnail(items: nasrBundleCoverage(installed: installed, phase: phase)) {
                PadDownloadIcon(symbol: "square.stack.3d.up", tint: .indigo)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text("FAA NASR")
                Text(status.text)
                    .font(.subheadline)
                    .foregroundStyle(status.color)
                    .lineLimit(2)
            }
            Spacer()
            PadDownloadControl(
                phase: phase,
                isInstalled: installed,
                download: { store.downloadProductBundle(authorities) },
                cancel: { store.stopProductBundleDownload(authorities) }
            )
        }
        .swipeActions(edge: .trailing) {
            if store.hasInstalledEdition(in: authorities) {
                Button("Remove", role: .destructive) { store.removeProductBundle(authorities) }
            }
        }
        .contextMenu {
            if store.hasInstalledEdition(in: authorities) {
                Button("Remove Download", systemImage: "trash", role: .destructive) {
                    store.removeProductBundle(authorities)
                }
            } else {
                Button("Download", systemImage: "arrow.down.circle") {
                    store.downloadProductBundle(authorities)
                }
            }
        }
    }

    private func nasrBundleCoverage(installed: Bool, phase: AeroDownloadPhase?) -> [PadCoverageItem] {
        guard let entry = AeroDataPackStore.nasrBundleAuthorities.compactMap({
            store.availableCycles(for: $0).first
        }).first,
              let area = CoverageArea(id: "faa-nasr", bounds: entry.bounds, coverage: entry.coverage)
        else { return [] }
        let state: PadCoverageState = switch phase {
        case .failed: .failed
        case .some: .downloading
        case nil: installed ? .installed : .available
        }
        return [PadCoverageItem(area: area, title: "FAA NASR", state: state)]
    }

    private func nasrBundleStatus(
        _ authorities: [AeroDataAuthority],
        phase: AeroDownloadPhase?
    ) -> (text: String, color: Color) {
        switch phase {
        case .queued: return ("Waiting…", .secondary)
        case .downloading(let fraction): return ("Downloading… \(Int(fraction * 100))%", .secondary)
        case .verifying: return ("Verifying…", .secondary)
        case .failed(let message): return ("Download failed: \(message)", .red)
        case nil: break
        }
        let day = PadDownloadProductStyle.day
        let validities = authorities.map { ($0, store.validity(for: $0)) }
        for (_, validity) in validities {
            if case .expiredInvalid(let last, _) = validity {
                return ("Expired \(day(last.effectiveUntilUtc)) · download the current edition", .red)
            }
        }
        if validities.allSatisfy({ $0.1.activePack != nil }) {
            let validPacks = validities.compactMap { $0.1.activePack }
            let earliestUntil = validPacks.map(\.effectiveUntilUtc).min() ?? Date()
            let allBundled = validPacks.allSatisfy(\.isBundledSeed)
            let hasNextAll = validities.allSatisfy {
                if case .valid(_, _, let hasNext) = $0.1 { return hasNext }
                return false
            }
            var text = "Airspace, Waypoints & Surfaces · "
                + (allBundled ? "Built-in, valid until " : "Valid until ") + day(earliestUntil)
            if !store.isProductBundleSubscribed(authorities) {
                text += " · download to keep updated"
            } else if hasNextAll {
                text += " · next edition ready"
            }
            return (text, .secondary)
        }
        let totalBytes = authorities.compactMap { store.availableCycles(for: $0).first?.bytes }.reduce(Int64(0), +)
        if totalBytes > 0 {
            return ("Airspace, Waypoints & Surfaces · \(PadDownloadProductStyle.size(totalBytes))", .secondary)
        }
        return ("Airspace, Waypoints & Surfaces · checking availability", .secondary)
    }

    private func productRow(_ authority: AeroDataAuthority) -> some View {
        let item = AeroDownloadItem.product(authority)
        let phase = store.activity.phase(of: item)
        let status = productStatus(authority, phase: phase)
        let installed = isCurrent(authority) && store.subscriptions.products.contains(authority)
        return HStack(spacing: 12) {
            PadCoverageThumbnail(items: productCoverage(authority, installed: installed, phase: phase)) {
                PadDownloadIcon(
                    symbol: PadDownloadProductStyle.symbol(authority),
                    tint: PadDownloadProductStyle.tint(authority)
                )
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(PadDownloadProductStyle.title(authority))
                Text(status.text)
                    .font(.subheadline)
                    .foregroundStyle(status.color)
                    .lineLimit(2)
            }
            Spacer()
            PadDownloadControl(
                phase: phase,
                isInstalled: installed,
                download: { store.downloadProduct(authority) },
                cancel: { store.stopProductDownload(authority) }
            )
        }
        .swipeActions(edge: .trailing) {
            if store.hasInstalledEdition(of: authority) {
                Button("Remove", role: .destructive) { store.removeProduct(authority) }
            }
        }
        .contextMenu {
            if store.hasInstalledEdition(of: authority) {
                Button("Remove Download", systemImage: "trash", role: .destructive) { store.removeProduct(authority) }
            } else {
                Button("Download", systemImage: "arrow.down.circle") { store.downloadProduct(authority) }
            }
        }
    }

    /// Where a product's latest published edition is, for its row's map.
    private func productCoverage(
        _ authority: AeroDataAuthority, installed: Bool, phase: AeroDownloadPhase?
    ) -> [PadCoverageItem] {
        guard let entry = store.availableCycles(for: authority).first,
              let area = CoverageArea(id: authority.rawValue, bounds: entry.bounds, coverage: entry.coverage)
        else { return [] }
        let state: PadCoverageState = switch phase {
        case .failed: .failed
        case .some: .downloading
        case nil: installed ? .installed : .available
        }
        return [PadCoverageItem(
            area: area,
            title: PadDownloadProductStyle.title(authority),
            state: state
        )]
    }

    private func isCurrent(_ authority: AeroDataAuthority) -> Bool {
        if case .valid = store.validity(for: authority) { return true }
        if case .notYetEffective = store.validity(for: authority) { return true }
        return false
    }

    private func productStatus(_ authority: AeroDataAuthority, phase: AeroDownloadPhase?) -> (text: String, color: Color) {
        switch phase {
        case .queued: return ("Waiting…", .secondary)
        case .downloading(let fraction): return ("Downloading… \(Int(fraction * 100))%", .secondary)
        case .verifying: return ("Verifying…", .secondary)
        case .failed(let message): return ("Download failed: \(message)", .red)
        case nil: break
        }
        let day = PadDownloadProductStyle.day
        switch store.validity(for: authority) {
        case .valid(let pack, _, let hasNext):
            var text = (pack.isBundledSeed ? "Built-in edition, valid until " : "Valid until ") + day(pack.effectiveUntilUtc)
            if !store.subscriptions.products.contains(authority) {
                text += " · download to keep it updated"
            } else if hasNext {
                text += " · next edition ready"
            } else if store.subscriptions.products.contains(authority),
                      store.availableCycles(for: authority).contains(where: { $0.effectiveOn > pack.effectiveDate }) {
                text += " · next edition waiting"
            }
            return (text, .secondary)
        case .expiredInvalid(let last, _):
            return ("Expired \(day(last.effectiveUntilUtc)) · download the current edition", .red)
        case .notYetEffective(let next, _):
            return ("Downloaded edition starts \(day(next.effectiveFromUtc))", .orange)
        case .notDownloaded:
            if let latest = store.availableCycles(for: authority).first {
                return (PadDownloadProductStyle.size(latest.bytes), .secondary)
            }
            return ("Not published yet", .secondary)
        }
    }
}

/// Pages pushed from the Downloads screen.
enum PadDownloadsPage: Hashable {
    case chartSet(ChartSet)
    case advanced

    /// `--downloads-page sectional|dtpp|terrain|advanced` opens a page directly, for screenshots and checks.
    static var launchPath: [PadDownloadsPage] {
        let args = ProcessInfo.processInfo.arguments
        guard let flag = args.firstIndex(of: "--downloads-page"), args.indices.contains(flag + 1) else { return [] }
        switch args[flag + 1] {
        case "sectional": return [.chartSet(.sectional)]
        case "dtpp": return [.chartSet(.dtppVolumes)]
        case "terrain": return [.chartSet(.terrainRegions)]
        case "advanced": return [.advanced]
        default: return []
        }
    }
}
