import Foundation
import Observation

/// Something the Downloads screen can fetch: a whole product, or one Sectional chart-pack sheet.
public enum AeroDownloadItem: Hashable, Sendable {
    /// A product archive (navigation data, procedures, TAC, IFR enroute).
    case product(AeroDataAuthority)
    /// One Sectional chart-pack sheet, by its slug (e.g. `los-angeles`).
    case sheet(String)
}

/// Where one item's download stands. An item with no phase is idle.
public enum AeroDownloadPhase: Equatable, Sendable {
    /// Waiting for an earlier item in the queue.
    case queued
    /// Transferring; the fraction runs from 0 to 1.
    case downloading(Double)
    /// Checking the SHA-256 and archive header before installing.
    case verifying
    /// The last attempt failed with this message.
    case failed(String)

    /// Whether the item is queued or in progress.
    public var isActive: Bool {
        switch self {
        case .queued, .downloading, .verifying: true
        case .failed: false
        }
    }
}

/// What the user keeps on the device. A subscribed product or sheet is downloaded and kept
/// current: each new edition is fetched ahead of its effective date. Downloading subscribes;
/// removing unsubscribes.
@MainActor
@Observable
public final class AeroSubscriptions {
    /// Subscribed products.
    public private(set) var products: Set<AeroDataAuthority>
    /// Subscribed Sectional sheets, by slug.
    public private(set) var sheets: Set<String>
    /// Whether the user's choice has been stored before; `false` on a first launch.
    public private(set) var isStored: Bool

    @ObservationIgnored private let defaults: UserDefaults
    private static let productsKey = "flightdeck.aeroData.subscribedProducts"
    private static let sheetsKey = "flightdeck.aeroData.subscribedSheets"
    private static let seedVersionKey = "flightdeck.aeroData.subscriptionSeedVersion"

    /// The last migration step applied to these subscriptions; 0 before the first launch.
    public var seedVersion: Int {
        get { defaults.integer(forKey: Self.seedVersionKey) }
        set { defaults.set(newValue, forKey: Self.seedVersionKey) }
    }

    /// Loads the stored subscriptions from `defaults`.
    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        let storedProducts = defaults.stringArray(forKey: Self.productsKey)
        let storedSheets = defaults.stringArray(forKey: Self.sheetsKey)
        products = Set((storedProducts ?? []).compactMap(AeroDataAuthority.init(rawValue:)))
        sheets = Set(storedSheets ?? [])
        isStored = storedProducts != nil || storedSheets != nil
    }

    /// Whether `item` is subscribed.
    public func contains(_ item: AeroDownloadItem) -> Bool {
        switch item {
        case .product(let authority): products.contains(authority)
        case .sheet(let id): sheets.contains(id)
        }
    }

    /// Subscribes to or unsubscribes from `item`.
    public func set(_ item: AeroDownloadItem, subscribed: Bool) {
        switch item {
        case .product(let authority):
            if subscribed { products.insert(authority) } else { products.remove(authority) }
        case .sheet(let id):
            if subscribed { sheets.insert(id) } else { sheets.remove(id) }
        }
        persist()
    }

    /// Subscribes to every sheet in `ids` at once.
    public func subscribe(sheets ids: some Sequence<String>) {
        sheets.formUnion(ids)
        persist()
    }

    /// Unsubscribes from every sheet.
    public func unsubscribeAllSheets() {
        sheets.removeAll()
        persist()
    }

    private func persist() {
        defaults.set(products.map(\.rawValue).sorted(), forKey: Self.productsKey)
        defaults.set(sheets.sorted(), forKey: Self.sheetsKey)
        isStored = true
    }
}

/// One item in the Downloads queue (a product edition or a chart-set member).
public struct AeroDownloadQueueEntry: Identifiable, Equatable, Sendable {
    public let id: String
    public let item: AeroDownloadItem
    public let title: String
    public let category: String
    public let editionLabel: String?
    public let totalBytes: Int64
    public var completedBytes: Int64
    public var phase: AeroDownloadPhase

    public init(
        id: String,
        item: AeroDownloadItem,
        title: String,
        category: String,
        editionLabel: String? = nil,
        totalBytes: Int64,
        completedBytes: Int64 = 0,
        phase: AeroDownloadPhase = .queued
    ) {
        self.id = id
        self.item = item
        self.title = title
        self.category = category
        self.editionLabel = editionLabel
        self.totalBytes = max(totalBytes, 0)
        self.completedBytes = min(max(completedBytes, 0), max(totalBytes, 0))
        self.phase = phase
    }

    public var fraction: Double {
        switch phase {
        case .queued, .failed: 0
        case .downloading(let value): min(max(value, 0), 1)
        case .verifying: 1
        }
    }
}

/// Download progress of every item, observed by the Downloads screens.
@MainActor
@Observable
public final class AeroDownloadActivity {
    /// Current phase per item; idle items are absent.
    public internal(set) var phases: [AeroDownloadItem: AeroDownloadPhase] = [:]
    /// Unified FIFO queue of active and waiting transfers across products and chart sets.
    public internal(set) var queueEntries: [AeroDownloadQueueEntry] = []
    /// Total bytes across the active download batch (products + chart-set sheets).
    public internal(set) var totalBatchBytes: Int64 = 0
    /// Completed bytes across the active download batch.
    public internal(set) var completedBatchBytes: Int64 = 0
    /// Total number of items in the active batch.
    public internal(set) var totalBatchItems: Int = 0
    /// Number of finished items in the active batch.
    public internal(set) var completedBatchItems: Int = 0

    /// Creates an empty activity record.
    public init() {}

    /// The phase of `item`, or `nil` when idle.
    public func phase(of item: AeroDownloadItem) -> AeroDownloadPhase? {
        phases[item]
    }

    /// Whether any item is queued or in progress.
    public var isBusy: Bool {
        phases.values.contains(where: \.isActive) || !queueEntries.isEmpty
    }

    /// Overall monotonic progress across the entire batch, from 0 to 1.
    public var overallFraction: Double {
        if totalBatchBytes > 0 {
            return min(max(Double(completedBatchBytes) / Double(totalBatchBytes), 0), 1)
        }
        if totalBatchItems > 0 {
            return min(max(Double(completedBatchItems) / Double(totalBatchItems), 0), 1)
        }
        return 0
    }

    /// Transfers currently downloading or verifying.
    public var currentTransfers: [AeroDownloadQueueEntry] {
        queueEntries.filter { entry in
            switch entry.phase {
            case .downloading, .verifying: true
            case .queued, .failed: false
            }
        }
    }

    /// Transfers waiting behind the active item(s).
    public var queuedTransfers: [AeroDownloadQueueEntry] {
        queueEntries.filter { $0.phase == .queued }
    }

    /// Estimated bytes remaining in the active batch.
    public var remainingBytes: Int64 {
        max(totalBatchBytes - completedBatchBytes, 0)
    }

    /// Bytes of every sheet added to the queue since it was last empty.
    public internal(set) var sheetQueueBytesTotal: Int64 = 0
    /// Bytes of the queued sheets already installed, plus the transferred part of the current one.
    public internal(set) var sheetQueueBytesDone: Int64 = 0

    /// Progress across the whole sheet queue, from 0 to 1.
    public var sheetQueueFraction: Double {
        sheetQueueBytesTotal > 0 ? min(Double(sheetQueueBytesDone) / Double(sheetQueueBytesTotal), 1) : 0
    }

    /// Bytes of the sheet in transfer that are already counted in ``sheetQueueBytesDone``.
    var sheetBytesInFlight: Int64 = 0

    func resetSheetQueueProgress() {
        sheetQueueBytesTotal = 0
        sheetQueueBytesDone = 0
        sheetBytesInFlight = 0
    }

    func enqueueEntry(_ entry: AeroDownloadQueueEntry) {
        guard !queueEntries.contains(where: { $0.id == entry.id }) else { return }
        let normalized = AeroDownloadQueueEntry(
            id: entry.id,
            item: entry.item,
            title: entry.title,
            category: entry.category,
            editionLabel: entry.editionLabel,
            totalBytes: max(entry.totalBytes, 0),
            completedBytes: 0,
            phase: entry.phase
        )
        queueEntries.append(normalized)
        totalBatchBytes += normalized.totalBytes
        totalBatchItems += 1
    }

    func updateEntryProgress(id: String, fraction: Double) {
        guard let idx = queueEntries.firstIndex(where: { $0.id == id }) else { return }
        let clamped = min(max(fraction, 0), 1)
        let total = queueEntries[idx].totalBytes
        let targetDone = min(max(Int64(Double(total) * clamped), queueEntries[idx].completedBytes), total)
        completedBatchBytes += (targetDone - queueEntries[idx].completedBytes)
        queueEntries[idx].completedBytes = targetDone
        queueEntries[idx].phase = clamped >= 0.999 ? .verifying : .downloading(clamped)
    }

    func markEntryVerifying(id: String) {
        guard let idx = queueEntries.firstIndex(where: { $0.id == id }) else { return }
        let total = queueEntries[idx].totalBytes
        let delta = max(total - queueEntries[idx].completedBytes, 0)
        completedBatchBytes += delta
        queueEntries[idx].completedBytes = total
        queueEntries[idx].phase = .verifying
    }

    func finishEntry(id: String) {
        if let idx = queueEntries.firstIndex(where: { $0.id == id }) {
            let entry = queueEntries.remove(at: idx)
            let delta = max(entry.totalBytes - entry.completedBytes, 0)
            completedBatchBytes += delta
            completedBatchItems += 1
        }
        resetBatchIfIdle()
    }

    func cancelEntry(id: String) {
        if let idx = queueEntries.firstIndex(where: { $0.id == id }) {
            let entry = queueEntries.remove(at: idx)
            totalBatchBytes = max(totalBatchBytes - entry.totalBytes, 0)
            completedBatchBytes = max(completedBatchBytes - entry.completedBytes, 0)
            totalBatchItems = max(totalBatchItems - 1, completedBatchItems)
        }
        resetBatchIfIdle()
    }

    func resetBatchIfIdle() {
        let hasActivePhases = phases.values.contains(where: \.isActive)
        guard queueEntries.isEmpty && !hasActivePhases else { return }
        totalBatchBytes = 0
        completedBatchBytes = 0
        totalBatchItems = 0
        completedBatchItems = 0
    }
}
