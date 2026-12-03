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
                    ForEach([AeroDataAuthority.faaNasrAirspace, .faaNasrWaypoints, .faaCifp]) { productRow($0) }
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
        let active = store.activity.phases.values.filter(\.isActive)
        let done = active.reduce(0.0) { sum, phase in
            if case .downloading(let fraction) = phase { return sum + fraction }
            if case .verifying = phase { return sum + 1 }
            return sum
        }
        return VStack(alignment: .leading, spacing: 6) {
            ProgressView(value: active.isEmpty ? 0 : done / Double(active.count))
            Text("Downloading \(active.count) \(active.count == 1 ? "item" : "items")")
                .font(.footnote)
                .foregroundStyle(.secondary)
        }
        .padding(.vertical, 2)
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
        let products = store.subscriptions.products.filter { authority in
            switch store.validity(for: authority) {
            case .valid, .notYetEffective: false
            case .expiredInvalid, .notDownloaded: true
            }
        }.count
        let sheets = ChartSet.all.flatMap { store.currentSheets(of: $0) }.filter {
            store.subscriptions.sheets.contains($0.key) && !store.isSheetInstalled($0)
        }.count
        return products + sheets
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
        let busy = store.isDownloading(in: set)
        let detail: String = if listed.isEmpty {
            store.lastCatalogCheckUtc == nil ? "Checking for \(text.plural)…" : "No \(text.plural) published yet"
        } else if installed.isEmpty {
            "\(listed.count) \(text.plural) · choose which to download"
        } else {
            "\(installed.count) of \(listed.count) \(text.plural) · "
                + PadDownloadProductStyle.size(installed.reduce(Int64(0)) { $0 + $1.bytes })
        }
        return HStack(spacing: 12) {
            PadCoverageThumbnail(items: PadCoverageItem.members(of: set, in: store)) {
                PadDownloadIcon(symbol: text.symbol, tint: text.tint)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(text.title)
                Text(detail)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            if busy {
                ProgressView().controlSize(.small)
            }
        }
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
                cancel: nil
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
