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

/// Download progress of every item, observed by the Downloads screens.
@MainActor
@Observable
public final class AeroDownloadActivity {
    /// Current phase per item; idle items are absent.
    public internal(set) var phases: [AeroDownloadItem: AeroDownloadPhase] = [:]

    /// Creates an empty activity record.
    public init() {}

    /// The phase of `item`, or `nil` when idle.
    public func phase(of item: AeroDownloadItem) -> AeroDownloadPhase? {
        phases[item]
    }

    /// Whether any item is queued or in progress.
    public var isBusy: Bool {
        phases.values.contains(where: \.isActive)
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
}
