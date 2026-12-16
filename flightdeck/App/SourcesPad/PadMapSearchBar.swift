import FlightDeckAuth
import FlightDeckKit
import SwiftUI

/// Unified Apple Maps iOS 26 Liquid Glass search bar & floating explorer dropdown
/// anchored beside `[Layers]` in the top-left map corner (`⌘K`).
///
/// Supports multi-format coordinates, PBD radials (`SBJ090015`), facility names, viewport-weighted
/// airports/navaids/fixes, offline FAA airspaces, persisted Recents, and non-destructive
/// multi-token route detection (`Load Route`).
struct PadMapSearchBar: View {
    @Bindable var controller: FlightDeckController
    @Binding var isExpanded: Bool
    let viewportBbox: () -> (minLat: Double, minLon: Double, maxLat: Double, maxLon: Double)
    let onFocusPoint: (NavigationPoint) -> Void
    let onInspectAirspace: (InspectedAirspace) -> Void
    let onLoadRouteTokens: ([String]) -> Void
    let onOpenAccount: () -> Void

    @State private var queryText: String = ""
    @State private var navResults: [NavigationPoint] = []
    @State private var airspaceResults: [InspectedAirspace] = []
    @State private var recentItems: [RecentSearchEntry] = RecentSearchEntry.loadAll()
    @State private var accountSignedIn = false
    @State private var accountInitial: String?
    @State private var accountEmailUnverified = false
    @FocusState private var isSearchFocused: Bool

    private var detectedRouteTokens: [String]? {
        guard let normalized = RouteAsciiInput.normalized(queryText) else { return nil }
        let words = RouteAsciiInput.words(from: normalized)
        guard words.count >= 2 else { return nil }
        return words
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            searchBarChrome
                .frame(width: isExpanded ? 404 : 336)

            if isExpanded {
                expandedResultsCard
                    .frame(width: 404)
                    .transition(.move(edge: .top).combined(with: .opacity))
            }
        }
        .onAppear {
            refreshAccountBadge()
        }
        .onReceive(NotificationCenter.default.publisher(for: .oidcSessionDidChange)) { _ in
            refreshAccountBadge()
        }
        .onReceive(NotificationCenter.default.publisher(for: .briefingSignInRequired)) { _ in
            refreshAccountBadge()
        }
        .onChange(of: isExpanded) { _, expanded in
            if expanded {
                recentItems = RecentSearchEntry.loadAll()
                isSearchFocused = true
                runSearch()
            } else {
                isSearchFocused = false
            }
        }
        .onChange(of: queryText) { _, _ in
            runSearch()
        }
    }

    // MARK: - iOS 26 Apple Maps Smoked Liquid Glass Chrome

    private var searchBarChrome: some View {
        HStack(spacing: 6) {
            HStack(spacing: 7) {
                Image(systemName: "magnifyingglass")
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundStyle(.white.opacity(0.76))

                if isExpanded {
                    TextField("Search airports, navaids, airspace, coords…", text: $queryText)
                        .focused($isSearchFocused)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                        .font(.system(size: 13.5, weight: .medium))
                        .foregroundStyle(.white)
                        .submitLabel(.search)
                        .onSubmit {
                            commitPrimaryResultOrRoute()
                        }
                } else {
                    Text("Search airports, navaids, coords…")
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(.white.opacity(0.68))
                        .lineLimit(1)
                    Spacer(minLength: 0)
                }

                if !queryText.isEmpty && isExpanded {
                    Button {
                        queryText = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .font(.system(size: 14))
                            .foregroundStyle(.white.opacity(0.60))
                    }
                    .buttonStyle(.plain)
                } else if !isExpanded {
                    Text("⌘K")
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(.white.opacity(0.45))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 2)
                        .background(Color.white.opacity(0.10), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                } else {
                    Button {
                        withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                            isExpanded = false
                        }
                    } label: {
                        Image(systemName: "chevron.up.circle.fill")
                            .font(.system(size: 15))
                            .foregroundStyle(.white.opacity(0.65))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .background(Color.white.opacity(0.10), in: Capsule())
            .overlay(Capsule().strokeBorder(Color.white.opacity(0.16), lineWidth: 0.5))
            .contentShape(Rectangle())
            .onTapGesture {
                guard !isExpanded else { return }
                withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                    isExpanded = true
                }
            }

            accountCircleButton
        }
        .padding(5)
        .padClearGlassRounded(cornerRadius: 24, interactive: true)
    }

    private var accountCircleButton: some View {
        Button {
            onOpenAccount()
        } label: {
            ZStack(alignment: .bottomTrailing) {
                Circle()
                    .fill(accountSignedIn ? Color.green.opacity(0.24) : Color.white.opacity(0.12))
                    .frame(width: 32, height: 32)
                    .overlay(
                        Circle().strokeBorder(
                            accountSignedIn ? Color.green.opacity(0.48) : Color.white.opacity(0.18),
                            lineWidth: 0.75
                        )
                    )
                    .overlay {
                        if accountSignedIn, let accountInitial {
                            Text(accountInitial)
                                .font(.system(size: 13.5, weight: .semibold, design: .rounded))
                                .foregroundStyle(.white)
                        } else {
                            Image(systemName: accountSignedIn ? "person.fill" : "person.crop.circle")
                                .font(.system(size: accountSignedIn ? 14 : 16, weight: .medium))
                                .foregroundStyle(.white.opacity(accountSignedIn ? 0.95 : 0.78))
                        }
                    }
                if accountSignedIn {
                    Circle()
                        .fill(accountEmailUnverified ? Color.orange : Color.green)
                        .frame(width: 8, height: 8)
                        .overlay(Circle().strokeBorder(Color.black.opacity(0.65), lineWidth: 1))
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(accountSignedIn ? "Account signed in" : "Account sign in")
    }

    private func refreshAccountBadge() {
        let store = BriefingSettingsStore()
        let auth = store.currentAuthState()
        if case let .cloudSession(_, subject) = auth {
            accountSignedIn = true
            let cached = store.cachedOidcIdentity()
            accountEmailUnverified = (cached != nil && cached?.email == nil)
            let trimmed = (cached?.displayLabel ?? subject)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            accountInitial = trimmed.first.map { String($0).uppercased() }
        } else {
            accountSignedIn = false
            accountInitial = nil
            accountEmailUnverified = false
        }
    }

    // MARK: - Floating Results Dropdown Card

    private var expandedResultsCard: some View {
        let trimmed = queryText.trimmingCharacters(in: .whitespacesAndNewlines)
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 8) {
                if let tokens = detectedRouteTokens {
                    routeDetectionCard(tokens: tokens)
                }

                if trimmed.isEmpty {
                    recentsSection
                } else {
                    if !navResults.isEmpty {
                        Text("AIRPORTS · NAVAIDS · WAYPOINTS")
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.top, 2)

                        ForEach(navResults.prefix(8)) { pt in
                            navResultRow(pt)
                        }
                    }

                    if !airspaceResults.isEmpty {
                        Text("AIRSPACE")
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.top, 4)

                        ForEach(airspaceResults.prefix(5)) { air in
                            airspaceResultRow(air)
                        }
                    }

                    if navResults.isEmpty && airspaceResults.isEmpty && detectedRouteTokens == nil {
                        Text("No matching airports, navaids, fixes, airspaces, or coordinates.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .padding(.vertical, 10)
                    }
                }
            }
            .padding(12)
        }
        .frame(maxHeight: 420)
        .padClearGlassRounded(cornerRadius: 22, interactive: true)
    }

    @ViewBuilder
    private var recentsSection: some View {
        HStack {
            Text("RECENTS")
                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                .foregroundStyle(.secondary)
            Spacer()
            if !recentItems.isEmpty {
                Button("Clear") {
                    RecentSearchEntry.clearAll()
                    recentItems = []
                }
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(.secondary)
                .buttonStyle(.plain)
            }
        }

        if recentItems.isEmpty {
            Text("Type an airport (KEWR, Lancaster), navaid/radial (SBJ090015), coordinate (38.39, -119.55), airspace (WALKER), or space-separated route.")
                .font(.system(size: 11.5))
                .foregroundStyle(.secondary)
                .padding(.vertical, 6)
        } else {
            ForEach(recentItems) { rec in
                Button {
                    selectRecent(rec)
                } label: {
                    HStack(spacing: 9) {
                        Image(systemName: rec.kind == "airspace" ? "shield.lefthalf.filled" : "clock.arrow.circlepath")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(PadFplPalette.plannedRoute)
                            .frame(width: 22)
                        VStack(alignment: .leading, spacing: 1.5) {
                            Text(rec.title)
                                .font(.system(size: 12.5, weight: .bold, design: .monospaced))
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                            if !rec.subtitle.isEmpty {
                                Text(rec.subtitle)
                                    .font(.system(size: 10.5))
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                        }
                        Spacer(minLength: 0)
                        Image(systemName: "arrow.up.left")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(.secondary)
                    }
                    .padding(.horizontal, 9)
                    .padding(.vertical, 6.5)
                    .background(PadFplPalette.surfaceWell.opacity(0.7), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }

    private func routeDetectionCard(tokens: [String]) -> some View {
        Button {
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onLoadRouteTokens(tokens)
        } label: {
            HStack(spacing: 10) {
                Image(systemName: "point.topleft.down.curvedto.point.bottomright.up")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundStyle(PadFplPalette.plannedRoute)
                    .frame(width: 26, height: 26)
                    .background(PadFplPalette.plannedRoute.opacity(0.18), in: Circle())

                VStack(alignment: .leading, spacing: 2) {
                    Text("LOAD AS FLIGHT PLAN")
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .foregroundStyle(PadFplPalette.plannedRoute)
                    Text(tokens.joined(separator: " → "))
                        .font(.system(size: 12, weight: .bold, design: .monospaced))
                        .foregroundStyle(.primary)
                        .lineLimit(2)
                }
                Spacer(minLength: 4)
                Text("Load")
                    .font(.system(size: 11, weight: .bold))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(PadFplPalette.plannedRoute.opacity(0.22), in: Capsule())
                    .foregroundStyle(PadFplPalette.plannedRoute)
            }
            .padding(9)
            .background(PadFplPalette.plannedRoute.opacity(0.10), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(PadFplPalette.plannedRoute.opacity(0.35), lineWidth: 0.8))
        }
        .buttonStyle(.plain)
    }

    private func navResultRow(_ pt: NavigationPoint) -> some View {
        let refLat = controller.latestFrame?.ownship.latitudeDeg
        let refLon = controller.latestFrame?.ownship.longitudeDeg
        let distText: String? = {
            guard let refLat, let refLon else { return nil }
            let m = RouteLegMetrics.between(
                lat1Deg: refLat, lon1Deg: refLon,
                lat2Deg: pt.latitudeDeg, lon2Deg: pt.longitudeDeg,
                radiusMeters: controller.bodyParameters.renderRadiusMeters
            )
            return String(format: "%.0f NM", m.distanceNauticalMiles)
        }()

        return Button {
            RecentSearchEntry.record(
                title: pt.identifier,
                subtitle: pt.name,
                kind: "nav",
                query: pt.identifier,
                lat: pt.latitudeDeg,
                lon: pt.longitudeDeg
            )
            recentItems = RecentSearchEntry.loadAll()
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onFocusPoint(pt)
        } label: {
            HStack(spacing: 9) {
                Image(systemName: pt.kind.symbolName)
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundStyle(pt.kind == .airport ? PadFplPalette.plannedRoute : PadFplPalette.waypoint)
                    .frame(width: 22)

                VStack(alignment: .leading, spacing: 1.5) {
                    HStack(spacing: 5) {
                        Text(pt.identifier)
                            .font(.system(size: 12.5, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.primary)
                        if !pt.kind.badge.isEmpty {
                            Text(pt.kind.badge)
                                .font(.system(size: 9, weight: .heavy, design: .monospaced))
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1.5)
                                .background(PadFplPalette.surfaceWell, in: Capsule())
                                .foregroundStyle(.secondary)
                        }
                    }
                    Text(pt.name)
                        .font(.system(size: 10.5))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }

                Spacer(minLength: 4)
                if let distText {
                    Text(distText)
                        .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 6.5)
            .background(PadFplPalette.surfaceWell.opacity(0.75), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func airspaceResultRow(_ air: InspectedAirspace) -> some View {
        Button {
            RecentSearchEntry.record(
                title: air.name,
                subtitle: air.altitudeSummary,
                kind: "airspace",
                query: air.ident.isEmpty ? air.name : air.ident,
                lat: air.centerLat,
                lon: air.centerLon
            )
            recentItems = RecentSearchEntry.loadAll()
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onInspectAirspace(air)
        } label: {
            HStack(spacing: 8) {
                Text(air.classCode)
                    .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                    .frame(minWidth: 26)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 3)
                    .background(PadFplPalette.plannedRoute.opacity(0.18), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                    .foregroundStyle(PadFplPalette.plannedRoute)

                VStack(alignment: .leading, spacing: 1.5) {
                    Text(air.name)
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    let sub = air.agency.isEmpty ? air.altitudeSummary : "\(air.altitudeSummary) · \(air.agency)"
                    Text(sub)
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }

                Spacer(minLength: 4)

                if let freqLabel = air.primaryFrequencyLabel {
                    Text(freqLabel)
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2.5)
                        .background(PadFplPalette.activeLeg.opacity(0.16), in: Capsule())
                        .foregroundStyle(PadFplPalette.activeLeg)
                }
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 6.5)
            .background(PadFplPalette.surfaceWell.opacity(0.75), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func runSearch() {
        let trimmed = queryText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            navResults = []
            airspaceResults = []
            return
        }
        let bbox = viewportBbox()
        navResults = controller.searchNavigationPoints(trimmed, viewportBbox: bbox, limit: 12)
        if trimmed.count >= 2 && controller.primaryBody == .earth {
            airspaceResults = controller.searchAirspaces(trimmed, limit: 6)
        } else {
            airspaceResults = []
        }
    }

    private func commitPrimaryResultOrRoute() {
        if let tokens = detectedRouteTokens {
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onLoadRouteTokens(tokens)
        } else if let firstNav = navResults.first {
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onFocusPoint(firstNav)
        } else if let firstAir = airspaceResults.first {
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onInspectAirspace(firstAir)
        }
    }

    private func selectRecent(_ entry: RecentSearchEntry) {
        queryText = entry.query
        runSearch()
        if entry.kind == "airspace", let air = airspaceResults.first {
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onInspectAirspace(air)
        } else if let pt = navResults.first ?? RouteAsciiInput.parseCoordinate(entry.query) {
            withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                isExpanded = false
            }
            onFocusPoint(pt)
        }
    }
}

private struct RecentSearchEntry: Codable, Identifiable, Equatable {
    private static let storageKey = "flightdeck.pad.recentMapSearches.v1"

    let title: String
    let subtitle: String
    let kind: String
    let query: String
    let lat: Double
    let lon: Double

    var id: String { "\(kind)|\(query)" }

    static func loadAll() -> [RecentSearchEntry] {
        guard let data = UserDefaults.standard.data(forKey: storageKey),
              let decoded = try? JSONDecoder().decode([RecentSearchEntry].self, from: data) else {
            return []
        }
        return decoded
    }

    static func record(title: String, subtitle: String, kind: String, query: String, lat: Double, lon: Double) {
        var existing = loadAll().filter { !($0.kind == kind && $0.query == query) }
        existing.insert(RecentSearchEntry(title: title, subtitle: subtitle, kind: kind, query: query, lat: lat, lon: lon), at: 0)
        if existing.count > 8 {
            existing.removeLast(existing.count - 8)
        }
        if let data = try? JSONEncoder().encode(existing) {
            UserDefaults.standard.set(data, forKey: storageKey)
        }
    }

    static func clearAll() {
        UserDefaults.standard.removeObject(forKey: storageKey)
    }
}
