import SwiftUI
import FlightDeckKit

/// Active map long-press ("Hold on Map") Location Inspector & touch-planning state.
struct MapHoldSelection: Identifiable, Equatable {
    let id = UUID()
    var screenPoint: CGPoint
    var latitudeDeg: Double
    var longitudeDeg: Double
    var groundElevationMeters: Double
    var heldPoint: NavigationPoint
    var candidates: [NearbyNavigationCandidate]
    var airspaces: [InspectedAirspace] = []
    var activeHazards: [BriefingAttentionItem] = []
}

/// Non-occluding Location Inspector displayed when the pilot holds anywhere on the map or focuses a search coordinate:
/// 1. Draws a crisp `#00FFFF` aviation target crosshair (`⊕`) at the held map point.
/// 2. Displays a floating Liquid Glass card beside the crosshair with:
///    - Coordinates, elevation, bearing/distance, `+ Route`, `Ð Direct`, `Save Wpt`, `3D`, and `ⓘ Details`
///    - Active TFR / Briefing Hazards when present
///    - **Airspace at Point** (low-to-high with controlling agency & primary VHF freq; blankets collapsed)
///    - Categorized Nearby (`All | Airports | Nav | Waypoints`)
struct PadMapHoldOverlay: View {
    @Bindable var controller: FlightDeckController
    let selection: MapHoldSelection
    let viewportSize: CGSize
    let onDismiss: () -> Void
    let onInspectDetails: (NavigationPoint) -> Void
    var selectedAirspaceId: String? = nil
    var onSelectAirspace: (InspectedAirspace?) -> Void = { _ in }
    var onInspectAirspace: (InspectedAirspace) -> Void = { _ in }
    var onFocus3D: (Double, Double) -> Void = { _, _ in }
    let onBanner: (String) -> Void

    @State private var selectedCategory: NearbyNavigationCategory = .all
    @State private var isSavingUserWaypoint: Bool = false
    @State private var showBlanketAirspaces: Bool = false
    @State private var customIdentDraft: String = ""
    @State private var customNameDraft: String = ""
    @State private var saveErrorText: String?

    private var filteredCandidates: [NearbyNavigationCandidate] {
        switch selectedCategory {
        case .all:
            return selection.candidates
        default:
            return selection.candidates.filter { $0.category == selectedCategory }
        }
    }

    var body: some View {
        let cardWidth: CGFloat = 376
        let cardMaxHeight: CGFloat = min(max(viewportSize.height - 188, 300), 500)
        let placeOnLeft = selection.screenPoint.x > viewportSize.width * 0.52
        let rawCardCenterX = placeOnLeft
            ? (selection.screenPoint.x - cardWidth * 0.5 - 32)
            : (selection.screenPoint.x + cardWidth * 0.5 + 32)
        let cardCenterX = min(
            max(rawCardCenterX, cardWidth * 0.5 + 16),
            max(viewportSize.width - cardWidth * 0.5 - 16, cardWidth * 0.5 + 16)
        )
        let cardCenterY = min(
            max(selection.screenPoint.y, cardMaxHeight * 0.5 + 74),
            max(viewportSize.height - cardMaxHeight * 0.5 - 88, cardMaxHeight * 0.5 + 74)
        )

        ZStack {
            // Crisp aviation crosshair reticle (`⊕`) anchored at the held screen point.
            heldLocationCrosshair
                .position(selection.screenPoint)
                .allowsHitTesting(false)

            // Floating Touch-Planning card placed beside the crosshair.
            VStack(alignment: .leading, spacing: 10) {
                heldCoordinateHeader
                if isSavingUserWaypoint {
                    saveUserWaypointInlineBox
                }
                categoryFilterBar
                Divider().opacity(0.35)
                nearbyCandidatesList
            }
            .padding(14)
            .frame(width: cardWidth)
            .frame(maxHeight: cardMaxHeight, alignment: .top)
            .padLiquidGlassRounded(cornerRadius: 22, interactive: true)
            .position(x: cardCenterX, y: cardCenterY)
        }
    }

    // MARK: - Held Crosshair Reticle (`⊕`)

    private var heldLocationCrosshair: some View {
        ZStack {
            Circle()
                .stroke(PadTheme.background.opacity(0.92), lineWidth: 4.4)
                .frame(width: 34, height: 34)
            Circle()
                .stroke(PadFplPalette.plannedRoute, lineWidth: 2.0)
                .frame(width: 34, height: 34)
            Path { p in
                let c = CGPoint(x: 24, y: 24)
                for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    p.move(to: CGPoint(x: c.x + dx * 7, y: c.y + dy * 7))
                    p.addLine(to: CGPoint(x: c.x + dx * 21, y: c.y + dy * 21))
                }
            }
            .stroke(PadTheme.background.opacity(0.92), style: StrokeStyle(lineWidth: 3.8, lineCap: .round))
            .frame(width: 48, height: 48)
            Path { p in
                let c = CGPoint(x: 24, y: 24)
                for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    p.move(to: CGPoint(x: c.x + dx * 7, y: c.y + dy * 7))
                    p.addLine(to: CGPoint(x: c.x + dx * 21, y: c.y + dy * 21))
                }
            }
            .stroke(PadFplPalette.plannedRoute, style: StrokeStyle(lineWidth: 1.8, lineCap: .round))
            .frame(width: 48, height: 48)
            Circle()
                .fill(PadFplPalette.plannedRoute)
                .frame(width: 4.5, height: 4.5)
        }
    }

    // MARK: - Top Held Coordinate Header & Actions

    private var heldCoordinateHeader: some View {
        let dms = AviationAlmanac.formatDmsMinutes(
            latitudeDeg: selection.latitudeDeg,
            longitudeDeg: selection.longitudeDeg
        )
        let elevText: String = {
            let m = selection.groundElevationMeters
            guard m.isFinite else { return "ELEV ---" }
            if controller.primaryBody == .earth {
                return String(format: "ELEV %.0f FT %@", m * 3.28084, controller.celestialBody.altitudeDatumTag)
            } else {
                return String(format: "ELEV %.0f M", m)
            }
        }()
        let fromOwnText: String? = {
            guard let own = controller.latestFrame?.ownship,
                  let oLat = own.latitudeDeg,
                  let oLon = own.longitudeDeg else {
                return nil
            }
            let leg = RouteLegMetrics.between(
                lat1Deg: oLat,
                lon1Deg: oLon,
                lat2Deg: selection.latitudeDeg,
                lon2Deg: selection.longitudeDeg,
                radiusMeters: controller.bodyParameters.renderRadiusMeters
            )
            return String(format: "%03.0f° · %.1f NM", leg.initialBearingTrueDeg, leg.distanceNauticalMiles)
        }()

        return VStack(alignment: .leading, spacing: 7) {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "scope")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundStyle(PadFplPalette.plannedRoute)
                    .padding(.top, 2)

                VStack(alignment: .leading, spacing: 2) {
                    Text(dms)
                        .font(.system(size: 12, weight: .bold, design: .monospaced))
                        .foregroundStyle(.primary)
                    HStack(spacing: 6) {
                        Text(String(format: "%.4f°, %.4f°", selection.latitudeDeg, selection.longitudeDeg))
                        Text("·")
                        Text(elevText)
                        if let fromOwnText {
                            Text("·")
                            Text(fromOwnText)
                                .foregroundStyle(PadFplPalette.plannedRoute)
                        }
                    }
                    .font(.system(size: 10, weight: .semibold, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                }

                Spacer(minLength: 4)

                Button {
                    onDismiss()
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 18))
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Close Touch Planning Popover")
            }

            HStack(spacing: 6) {
                Button {
                    _ = controller.appendFlightPlanPoint(selection.heldPoint)
                    onBanner("Appended \(selection.heldPoint.identifier) to route")
                    onDismiss()
                } label: {
                    Label("+ Route", systemImage: "plus")
                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 6)
                        .background(PadFplPalette.plannedRoute.opacity(0.18), in: Capsule())
                        .foregroundStyle(PadFplPalette.plannedRoute)
                }
                .buttonStyle(.plain)

                Button {
                    let note = controller.directToNavigationPoint(selection.heldPoint)
                    onBanner(note)
                    onDismiss()
                } label: {
                    Text("Ð Direct")
                        .font(.system(size: 11, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 6)
                        .background(PadFplPalette.activeLeg.opacity(0.18), in: Capsule())
                        .foregroundStyle(PadFplPalette.activeLeg)
                }
                .buttonStyle(.plain)

                Button {
                    withAnimation(.easeOut(duration: 0.14)) {
                        if !isSavingUserWaypoint && customIdentDraft.isEmpty {
                            let existingCount = UserWaypointStore.shared.waypoints(for: controller.primaryBody).count + 1
                            customIdentDraft = String(format: "VP%03d", existingCount)
                        }
                        isSavingUserWaypoint.toggle()
                        saveErrorText = nil
                    }
                } label: {
                    let tint = isSavingUserWaypoint ? PadFplPalette.confirmed : PadFplPalette.waypoint
                    Label("Save", systemImage: "mappin.and.ellipse")
                        .font(.system(size: 10.5, weight: .bold))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 6)
                        .background(tint.opacity(0.16), in: Capsule())
                        .foregroundStyle(tint)
                }
                .buttonStyle(.plain)

                Button {
                    let lat = selection.latitudeDeg
                    let lon = selection.longitudeDeg
                    onDismiss()
                    onFocus3D(lat, lon)
                } label: {
                    Text("3D")
                        .font(.system(size: 10.5, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 6)
                        .background(PadFplPalette.surfaceWell, in: Capsule())
                        .foregroundStyle(.primary)
                }
                .buttonStyle(.plain)

                Spacer(minLength: 0)

                Button {
                    let pt = selection.heldPoint
                    onDismiss()
                    onInspectDetails(pt)
                } label: {
                    Image(systemName: "info.circle")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(PadFplPalette.plannedRoute)
                        .frame(width: 28, height: 28)
                        .background(PadFplPalette.surfaceWell, in: Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Inspect Coordinate Details")
            }
        }
    }

    // MARK: - Inline Save User Waypoint Editor (`ForeFlight` User Waypoint Popover)

    private var saveUserWaypointInlineBox: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("SAVE CUSTOM USER WAYPOINT")
                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                .foregroundStyle(.secondary)

            HStack(spacing: 6) {
                TextField("IDENT (e.g. VP001)", text: $customIdentDraft)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .font(.system(size: 12, weight: .bold, design: .monospaced))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 6)
                    .frame(width: 112)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 8))

                TextField("Name / Remarks", text: $customNameDraft)
                    .autocorrectionDisabled()
                    .font(.system(size: 11.5))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 6)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 8))
            }

            if let err = saveErrorText {
                Text(err)
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(PadFplPalette.caution)
            }

            HStack(spacing: 8) {
                Button {
                    commitSaveUserWaypoint(alsoAddToRoute: false)
                } label: {
                    Text("Save Only")
                        .font(.system(size: 11, weight: .bold))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(PadFplPalette.surfaceWell, in: Capsule())
                        .foregroundStyle(.primary)
                }
                .buttonStyle(.plain)

                Button {
                    commitSaveUserWaypoint(alsoAddToRoute: true)
                } label: {
                    Text("Save & + Route")
                        .font(.system(size: 11, weight: .bold))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(PadFplPalette.confirmed.opacity(0.20), in: Capsule())
                        .foregroundStyle(PadFplPalette.confirmed)
                }
                .buttonStyle(.plain)

                Spacer()
            }
        }
        .padding(9)
        .padSheetSectionSurface(cornerRadius: 12)
    }

    private func commitSaveUserWaypoint(alsoAddToRoute: Bool) {
        guard let saved = controller.saveUserWaypoint(
            identifier: customIdentDraft,
            name: customNameDraft.isEmpty ? "User Waypoint" : customNameDraft,
            latitudeDeg: selection.latitudeDeg,
            longitudeDeg: selection.longitudeDeg,
            elevationDatumM: selection.groundElevationMeters.isFinite ? selection.groundElevationMeters : 0.0
        ) else {
            saveErrorText = "Identifier requires 2–12 ASCII letters/digits (e.g. VP001)."
            return
        }
        if alsoAddToRoute {
            _ = controller.appendFlightPlanPoint(saved.asNavigationPoint)
            onBanner("Saved \(saved.identifier) · appended to route")
        } else {
            onBanner("Saved User Waypoint \(saved.identifier)")
        }
        onDismiss()
    }

    // MARK: - Category Filter & Nearby List

    private var categoryFilterBar: some View {
        HStack(spacing: 5) {
            ForEach(NearbyNavigationCategory.allCases) { cat in
                let count = cat == .all
                    ? selection.candidates.count
                    : selection.candidates.filter { $0.category == cat }.count
                let isSelected = (selectedCategory == cat)
                Button {
                    selectedCategory = cat
                } label: {
                    HStack(spacing: 4) {
                        Text(cat.rawValue)
                            .font(.system(size: 10.5, weight: .bold))
                        Text("\(count)")
                            .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(isSelected ? PadFplPalette.plannedRoute : .secondary)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4.5)
                    .background(
                        isSelected ? PadFplPalette.plannedRoute.opacity(0.18) : PadFplPalette.surfaceWell,
                        in: Capsule()
                    )
                    .foregroundStyle(isSelected ? PadFplPalette.plannedRoute : .primary)
                }
                .buttonStyle(.plain)
            }
            Spacer(minLength: 0)
        }
    }

    @ViewBuilder
    private var nearbyCandidatesList: some View {
        let list = filteredCandidates
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 6) {
                if !selection.activeHazards.isEmpty {
                    hazardsSection
                }
                if !selection.airspaces.isEmpty {
                    airspacesSection
                }
                if list.isEmpty {
                    Text("No charted \(selectedCategory == .all ? "items" : selectedCategory.rawValue.lowercased()) within range — use + Route above to add exact coordinate.")
                        .font(.system(size: 11))
                        .foregroundStyle(.secondary)
                        .padding(.vertical, 8)
                } else if selectedCategory == .all {
                    ForEach([NearbyNavigationCategory.airports, .navaids, .waypoints]) { sectionCat in
                        let group = selection.candidates.filter { $0.category == sectionCat }
                        if !group.isEmpty {
                            Text(sectionCat.rawValue.uppercased())
                                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                                .foregroundStyle(.secondary)
                                .padding(.top, 2)
                            ForEach(group.prefix(sectionCat == .waypoints ? 6 : 5)) { cand in
                                nearbyRow(cand)
                            }
                        }
                    }
                } else {
                    ForEach(list) { cand in
                        nearbyRow(cand)
                    }
                }
            }
        }
    }

    @ViewBuilder
    private var hazardsSection: some View {
        Text("ACTIVE HAZARDS / TFR")
            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
            .foregroundStyle(Color.orange)
            .padding(.top, 2)

        ForEach(selection.activeHazards.prefix(3)) { item in
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 5) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(item.severity == .warning ? Color.red : Color.orange)
                    Text(item.title)
                        .font(.system(size: 11.5, weight: .bold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    if let alt = item.altitudeLabel, !alt.isEmpty {
                        Text(alt)
                            .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(Color.orange)
                    }
                }
                Text(item.summary)
                    .font(.system(size: 10))
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(Color.orange.opacity(0.14), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
    }

    @ViewBuilder
    private var airspacesSection: some View {
        let primary = selection.airspaces.filter { !$0.isEnrouteBlanket }
        let blankets = selection.airspaces.filter { $0.isEnrouteBlanket }

        if !primary.isEmpty {
            Text("AIRSPACE AT POINT")
                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                .foregroundStyle(.secondary)
                .padding(.top, 4)

            ForEach(primary) { air in
                airspaceRow(air)
            }
        }

        if !blankets.isEmpty {
            DisclosureGroup(
                isExpanded: $showBlanketAirspaces,
                content: {
                    VStack(spacing: 5) {
                        ForEach(blankets) { air in
                            airspaceRow(air)
                        }
                    }
                    .padding(.top, 4)
                },
                label: {
                    Text("Enroute / Blanket Airspace (\(blankets.count))")
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(.secondary)
                }
            )
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(PadFplPalette.surfaceWell.opacity(0.6), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
    }

    private func airspaceClassTint(for classCode: String) -> Color {
        switch classCode.uppercased() {
        case "B": Color.blue
        case "C": Color.purple
        case "D": Color.cyan
        case "E": Color.green
        case "P", "R", "TFR", "ADIZ", "SFRA", "FRZ": Color.red
        case "FIR", "ARTCC": Color.teal
        case "UIR": Color.indigo
        case "MOA", "W", "A": Color.orange
        default: PadFplPalette.plannedRoute
        }
    }

    private func airspaceRow(_ air: InspectedAirspace) -> some View {
        let isSelected = (selectedAirspaceId == air.id)
        let tint = airspaceClassTint(for: air.classCode)
        return HStack(spacing: 8) {
            Button {
                onSelectAirspace(isSelected ? nil : air)
            } label: {
                HStack(spacing: 8) {
                    Text(air.classCode)
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .frame(minWidth: 26)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 3)
                        .background(tint.opacity(isSelected ? 0.34 : 0.18), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                        .foregroundStyle(isSelected ? Color.white : tint)

                    VStack(alignment: .leading, spacing: 1.5) {
                        Text(air.name)
                            .font(.system(size: 11.5, weight: .bold))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                        let agencyPart = air.agency.isEmpty ? air.altitudeSummary : "\(air.altitudeSummary) · \(air.agency)"
                        Text(agencyPart)
                            .font(.system(size: 9.5, design: .monospaced))
                            .foregroundStyle(isSelected ? Color.primary.opacity(0.88) : .secondary)
                            .lineLimit(1)
                        if let firstNote = air.remarks
                            .split(separator: "\n")
                            .map({ $0.trimmingCharacters(in: .whitespacesAndNewlines) })
                            .first(where: { !$0.isEmpty })
                        {
                            Text(firstNote)
                                .font(.system(size: 8.8))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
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
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Button {
                onInspectAirspace(air)
            } label: {
                Text("Details")
                    .font(.system(size: 10, weight: .bold))
                    .foregroundStyle(isSelected ? Color.white : tint)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(tint.opacity(isSelected ? 0.38 : 0.15), in: Capsule())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(air.name) Details")
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
        .background(
            (isSelected ? tint.opacity(0.28) : PadFplPalette.surfaceWell),
            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(isSelected ? tint.opacity(0.92) : Color.clear, lineWidth: 1.2)
        )
    }

    private func nearbyRow(_ cand: NearbyNavigationCandidate) -> some View {
        let pt = cand.point
        let badge: String = if cand.isUserWaypoint {
            "USER"
        } else if pt.kind == .airport {
            pt.runways.isEmpty ? "" : "\(pt.runways.count) RWY"
        } else {
            pt.kind.badge
        }
        let distStr = cand.distanceNm < 0.1
            ? "AT SPOT"
            : String(format: "%.1f NM · %03.0f°", cand.distanceNm, cand.bearingFromTouchDeg)
        let roleTint: Color = cand.isUserWaypoint
            ? PadFplPalette.waypoint
            : (pt.kind == .airport ? PadFplPalette.plannedRoute : PadFplPalette.waypoint)

        return HStack(spacing: 7) {
            // Tapping the facility info opens the ForeFlight-style Details Inspector (`Airport / Waypoint Details`).
            Button {
                onDismiss()
                onInspectDetails(pt)
            } label: {
                HStack(spacing: 7) {
                    Image(systemName: cand.isUserWaypoint ? "mappin.and.ellipse" : pt.kind.symbolName)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(roleTint)
                        .frame(width: 20)

                    VStack(alignment: .leading, spacing: 1.5) {
                        HStack(spacing: 5) {
                            Text(pt.identifier)
                                .font(.system(size: 12.5, weight: .heavy, design: .monospaced))
                                .foregroundStyle(.primary)
                            if !badge.isEmpty {
                                Text(badge)
                                    .font(.system(size: 9, weight: .heavy, design: .monospaced))
                                    .padding(.horizontal, 5)
                                    .padding(.vertical, 1.5)
                                    .background(PadFplPalette.surfaceWell, in: Capsule())
                                    .foregroundStyle(cand.isUserWaypoint ? PadFplPalette.waypoint : .secondary)
                            }
                        }
                        Text("\(pt.name) · \(distStr)")
                            .font(.system(size: 10, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 2)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            // Quick `+` (append user/held coordinate to end; smart insert otherwise)
            Button {
                if cand.isUserWaypoint || pt.kind == .coordinate {
                    _ = controller.appendFlightPlanPoint(pt)
                    onBanner("Appended \(pt.identifier) to route")
                } else {
                    let res = controller.insertFlightPlanPointOptimally(pt)
                    onBanner(res.note)
                }
                onDismiss()
            } label: {
                Image(systemName: "plus")
                    .font(.system(size: 11.5, weight: .black))
                    .foregroundStyle(PadFplPalette.plannedRoute)
                    .frame(width: 27, height: 27)
                    .background(PadFplPalette.plannedRoute.opacity(0.16), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Add \(pt.identifier) to Route")

            // Quick `Ð` (`Direct To`)
            Button {
                let note = controller.directToNavigationPoint(pt)
                onBanner(note)
                onDismiss()
            } label: {
                Text("Ð")
                    .font(.system(size: 11.5, weight: .black, design: .monospaced))
                    .foregroundStyle(PadFplPalette.activeLeg)
                    .frame(width: 27, height: 27)
                    .background(PadFplPalette.activeLeg.opacity(0.16), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Direct To \(pt.identifier)")

            // Disclosure chevron (`Details ›`)
            Button {
                onDismiss()
                onInspectDetails(pt)
            } label: {
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(.secondary)
                    .frame(width: 22, height: 27)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(pt.identifier) Details")
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5.5)
        .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
    }
}
