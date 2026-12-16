import Foundation

extension AeroDataPackStore {
    /// Authorities grouped into the unified "FAA NASR" product (28-day Airspace, Waypoints/Navaids, and Airport Surfaces).
    public static let nasrBundleAuthorities: [AeroDataAuthority] = [
        .faaNasrAirspace, .faaNasrWaypoints, .faaAirportSurface,
    ]

    /// Products the Downloads screen offers. The whole-US raster Sectional is left out: the
    /// Sectional is offered as per-sheet chart packs instead.
    public static let downloadableProducts: [AeroDataAuthority] = [
        .faaNasrAirspace, .faaNasrWaypoints, .faaAirportSurface, .faaCifp, .faaDtpp,
        .faaVfrTerminal, .faaIfrLow, .faaIfrHigh,
    ]

    /// Subscribes to `authority` and downloads its current and next editions.
    public func downloadProduct(_ authority: AeroDataAuthority) {
        subscriptions.set(.product(authority), subscribed: true)
        enqueueProductSync([authority])
    }

    /// Subscribes to every authority in `authorities` and downloads their current and next editions.
    public func downloadProductBundle(_ authorities: [AeroDataAuthority]) {
        for authority in authorities {
            subscriptions.set(.product(authority), subscribed: true)
        }
        enqueueProductSync(Set(authorities))
    }

    /// Unsubscribes from `authority` and deletes its downloaded editions.
    public func removeProduct(_ authority: AeroDataAuthority) {
        subscriptions.set(.product(authority), subscribed: false)
        activity.phases[.product(authority)] = nil
        removeOrOffloadPack(for: authority)
    }

    /// Unsubscribes from every authority in `authorities` and deletes or offloads their packs.
    public func removeProductBundle(_ authorities: [AeroDataAuthority]) {
        for authority in authorities {
            removeProduct(authority)
        }
    }

    /// Whether every authority in `authorities` is currently subscribed.
    public func isProductBundleSubscribed(_ authorities: [AeroDataAuthority]) -> Bool {
        !authorities.isEmpty && authorities.allSatisfy { subscriptions.products.contains($0) }
    }

    /// Whether any authority in `authorities` has a downloaded or bundled edition installed.
    public func hasInstalledEdition(in authorities: [AeroDataAuthority]) -> Bool {
        authorities.contains(where: hasInstalledEdition(of:))
    }

    /// Aggregated download phase across a multi-authority product bundle.
    public func bundleDownloadPhase(for authorities: [AeroDataAuthority]) -> AeroDownloadPhase? {
        let phases = authorities.compactMap { activity.phase(of: .product($0)) }
        guard !phases.isEmpty else { return nil }
        for phase in phases {
            if case .failed(let message) = phase {
                return .failed(message)
            }
        }
        var progressSum = 0.0
        var hasStarted = false
        for phase in phases {
            switch phase {
            case .downloading(let fraction):
                progressSum += fraction
                hasStarted = true
            case .verifying:
                progressSum += 1.0
                hasStarted = true
            case .queued:
                break
            case .failed:
                break
            }
        }
        guard hasStarted else { return .queued }
        return .downloading(min(max(progressSum / Double(max(phases.count, 1)), 0.0), 1.0))
    }

    /// Brings every subscription up to date now: products first, then sheets.
    public func updateAllSubscriptions() {
        var productTargets = subscriptions.products
        if !listedSheetIds(in: .dtppVolumes).isEmpty, !installedDtppVolumePaths().isEmpty {
            productTargets.remove(.faaDtpp)
        }
        enqueueProductSync(productTargets)
        startSheetQueue(for: subscribedSheetsMissing())
    }

    /// Stops downloading `authority` and keeps any remaining product downloads moving.
    public func stopProductDownload(_ authority: AeroDataAuthority) {
        stopProductBundleDownload([authority])
    }

    /// Stops downloading all `authorities` in a bundle and lets the rest of the queue continue.
    public func stopProductBundleDownload(_ authorities: [AeroDataAuthority]) {
        let drop = Set(authorities)
        let remaining = productQueuePending.filter { !drop.contains($0) }
        productQueueTask?.cancel()
        productQueueTask = nil
        productQueuePending = []
        for authority in drop {
            if !hasInstalledEdition(of: authority) {
                subscriptions.set(.product(authority), subscribed: false)
            }
            activity.phases[.product(authority)] = nil
            let entryIds = activity.queueEntries.compactMap { entry -> String? in
                if case .product(let itemAuth) = entry.item, itemAuth == authority { return entry.id }
                return nil
            }
            for id in entryIds {
                activity.cancelEntry(id: id)
            }
        }
        activity.resetBatchIfIdle()
        if !remaining.isEmpty {
            enqueueProductSync(Set(remaining))
        }
    }

    /// Stops all active product and chart-set downloads while keeping subscriptions and installed editions intact.
    public func stopAllDownloads() {
        productQueueTask?.cancel()
        productQueueTask = nil
        productQueuePending = []
        for item in activity.phases.keys {
            if case .product = item { activity.phases[item] = nil }
        }
        let productEntryIds = activity.queueEntries.compactMap { entry -> String? in
            if case .product = entry.item { return entry.id }
            return nil
        }
        for id in productEntryIds {
            activity.cancelEntry(id: id)
        }
        cancelSheetQueue()
        activity.resetBatchIfIdle()
    }

    /// Whether a downloaded or bundled edition of `authority` is installed.
    public func hasInstalledEdition(of authority: AeroDataAuthority) -> Bool {
        switch validity(for: authority) {
        case .valid, .notYetEffective, .expiredInvalid: true
        case .notDownloaded: false
        }
    }

    static func productEntryId(_ authority: AeroDataAuthority, edition: String = "pending") -> String {
        "product:\(authority.rawValue):\(edition)"
    }

    static func productDisplayTitle(_ authority: AeroDataAuthority) -> String {
        switch authority {
        case .faaNasrAirspace: "NASR Airspace"
        case .faaNasrWaypoints: "NASR Waypoints & Navaids"
        case .faaAirportSurface: "NASR Airport Surfaces"
        case .faaCifp: "Procedures & Airways"
        case .faaDtpp: "Approach Plates & Diagrams"
        case .faaVfrSectional: "Sectional (whole US)"
        case .faaVfrTerminal: "Terminal Area Charts"
        case .faaIfrLow: "IFR Enroute Low"
        case .faaIfrHigh: "IFR Enroute High"
        }
    }

    static func productCategory(_ authority: AeroDataAuthority) -> String {
        authority.isChartSeries ? "Chart" : "Navdata"
    }

    /// Product syncs run one after another, since each reports through the shared `syncState`.
    private func enqueueProductSync(_ authorities: Set<AeroDataAuthority>) {
        let wanted = AeroDataAuthority.allCases.filter {
            authorities.contains($0) && !(activity.phase(of: .product($0))?.isActive ?? false)
        }
        guard !wanted.isEmpty else { return }
        for authority in wanted {
            if !productQueuePending.contains(authority) {
                productQueuePending.append(authority)
            }
            activity.phases[.product(authority)] = .queued
            let estBytes = availableCycles(for: authority).first?.bytes ?? 0
            activity.enqueueEntry(AeroDownloadQueueEntry(
                id: Self.productEntryId(authority),
                item: .product(authority),
                title: Self.productDisplayTitle(authority),
                category: Self.productCategory(authority),
                editionLabel: nil,
                totalBytes: estBytes,
                phase: .queued
            ))
        }
        let wantedSet = Set(wanted)
        let previous = productQueueTask
        productQueueTask = Task { @MainActor [weak self] in
            await previous?.value
            guard let self, !Task.isCancelled else { return }
            await self.syncFromManifest(onlyAuthorities: wantedSet)
            for authority in wanted where self.activity.phase(of: .product(authority)) == .queued {
                self.activity.phases[.product(authority)] = nil
            }
            self.activity.resetBatchIfIdle()
        }
    }

    /// Keeps current what the device already holds, once per migration step, so an update never
    /// stops refreshing data the user relied on. Step 1: the navigation data every flight needs,
    /// downloaded products, and every installed Sectional sheet. Step 3: every offered product
    /// with an edition on the device, downloaded or built in, including packs whose index records
    /// were only recovered after step 1 ran. A step never re-adds what the user removed after it.
    /// Step 4 adds `.faaAirportSurface` under the unified NASR subscription. A step never
    /// re-adds what the user removed after it.
    func seedSubscriptionsIfNeeded() {
        if subscriptions.seedVersion < 1 && !subscriptions.isStored {
            let navigation: [AeroDataAuthority] = Self.nasrBundleAuthorities + [.faaCifp, .faaDtpp]
            for authority in navigation {
                subscriptions.set(.product(authority), subscribed: true)
            }
            subscribeProductsHeld { !$0.isBundledSeed }
            subscriptions.subscribe(sheets: SectionalChartpack.installedSheetIds())
        }
        if subscriptions.seedVersion < 3 {
            subscribeProductsHeld { !$0.isBundledSeed || !self.disabledSeedAuthorities.contains($0.authority) }
        }
        if subscriptions.seedVersion < 4 {
            subscribeProductsHeld { !$0.isBundledSeed || !self.disabledSeedAuthorities.contains($0.authority) }
            if !Set(Self.nasrBundleAuthorities).isDisjoint(with: subscriptions.products) {
                for authority in Self.nasrBundleAuthorities where !disabledSeedAuthorities.contains(authority) {
                    subscriptions.set(.product(authority), subscribed: true)
                }
            }
        }
        subscriptions.seedVersion = 4
    }

    private func subscribeProductsHeld(where matches: (InstalledAeroPack) -> Bool) {
        for authority in Self.downloadableProducts where installedPacks.contains(where: {
            $0.authority == authority && !$0.isOfflineTileCacheSentinel && matches($0)
        }) {
            subscriptions.set(.product(authority), subscribed: true)
        }
    }

    /// Downloaded data the Downloads screen no longer offers: the whole-US raster Sectional and
    /// regional chart tile caches.
    public var legacyChartPacks: [InstalledAeroPack] {
        installedPacks.filter {
            !$0.isBundledSeed && ($0.authority == .faaVfrSectional || $0.isOfflineTileCacheSentinel)
        }
    }

    /// Deletes every pack in ``legacyChartPacks``.
    public func removeLegacyChartPacks() {
        for authority in Set(legacyChartPacks.map(\.authority)) {
            let seedWasEnabled = !disabledSeedAuthorities.contains(authority)
            removeOrOffloadPack(for: authority)
            // Removing a download must not also hide the edition built into the app.
            if seedWasEnabled { restoreBundledSeedIfPresent(for: authority) }
        }
    }
}
