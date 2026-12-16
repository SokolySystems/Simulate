import SwiftUI
import FlightDeckKit

/// ForeFlight-style "Insert into Route" selection state captured when clicking and dragging a route leg.
struct LegInsertSelection: Identifiable, Equatable {
    let id = UUID()
    let fromWaypointId: UUID
    let toWaypointId: UUID
    let routeRevision: UInt64
    let fromIdent: String
    let toIdent: String
    var screenPoint: CGPoint
    var latitudeDeg: Double
    var longitudeDeg: Double
    var groundElevationMeters: Double
    var heldPoint: NavigationPoint
    var candidates: [NearbyNavigationCandidate]
}

/// ForeFlight-parity **"Insert into Route"** modal card shown after dragging a route leg (`A -> B`)
/// onto a custom map point or near an airport, VOR/ILS navaid, RNAV fix, or saved user waypoint.
struct PadLegInsertOverlay: View {
    @Bindable var controller: FlightDeckController
    let selection: LegInsertSelection
    let viewportSize: CGSize
    let onDismiss: () -> Void
    let onInspectDetails: (NavigationPoint) -> Void
    let onBanner: (String) -> Void

    @State private var searchQuery: String = ""
    @State private var selectedCategory: NearbyNavigationCategory = .all

    private var filteredNearby: [NearbyNavigationCandidate] {
        let catFiltered: [NearbyNavigationCandidate] = switch selectedCategory {
        case .all:
            selection.candidates
        default:
            selection.candidates.filter { $0.category == selectedCategory }
        }
        let q = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        guard !q.isEmpty else { return catFiltered }
        return catFiltered.filter {
            $0.point.identifier.uppercased().contains(q) || $0.point.name.uppercased().contains(q)
        }
    }

    var body: some View {
        let cardWidth: CGFloat = 382
        let cardMaxHeight: CGFloat = min(max(viewportSize.height - 170, 320), 530)
        let placeOnLeft = selection.screenPoint.x > viewportSize.width * 0.52
        let rawCardCenterX = placeOnLeft
            ? (selection.screenPoint.x - cardWidth * 0.5 - 30)
            : (selection.screenPoint.x + cardWidth * 0.5 + 30)
        let cardCenterX = min(
            max(rawCardCenterX, cardWidth * 0.5 + 16),
            max(viewportSize.width - cardWidth * 0.5 - 16, cardWidth * 0.5 + 16)
        )
        let cardCenterY = min(
            max(selection.screenPoint.y, cardMaxHeight * 0.5 + 70),
            max(viewportSize.height - cardMaxHeight * 0.5 - 88, cardMaxHeight * 0.5 + 70)
        )

        ZStack {
            Color.black.opacity(0.001)
                .ignoresSafeArea()
                .onTapGesture {
                    onDismiss()
                }

            VStack(alignment: .leading, spacing: 10) {
                // Header: `Close` | `Insert into Route` | `FROM → TO`
                HStack(spacing: 10) {
                    Button("Close") {
                        onDismiss()
                    }
                    .buttonStyle(.bordered)
                    .tint(.secondary)
                    .controlSize(.small)
                    .font(.system(size: 12, weight: .semibold))

                    VStack(alignment: .leading, spacing: 1) {
                        Text("Insert into Route")
                            .font(.system(size: 16, weight: .bold))
                            .foregroundStyle(.primary)
                        Text("Between \(selection.fromIdent) and \(selection.toIdent)")
                            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(PadFplPalette.plannedRoute)
                    }
                    Spacer(minLength: 0)
                }

                // Inline filter search field
                HStack(spacing: 6) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.secondary)
                    TextField("Search nearby ident or name", text: $searchQuery)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                        .font(.system(size: 12.5))
                    if !searchQuery.isEmpty {
                        Button {
                            searchQuery = ""
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .font(.system(size: 13))
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10, style: .continuous))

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

                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 6) {
                        Text("LOCATION")
                            .font(.system(size: 10, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.top, 2)

                        locationInsertRow

                        if !filteredNearby.isEmpty {
                            Text("NEARBY")
                                .font(.system(size: 10, weight: .heavy, design: .monospaced))
                                .foregroundStyle(.secondary)
                                .padding(.top, 6)

                            ForEach(filteredNearby.prefix(14)) { cand in
                                nearbyInsertRow(cand)
                            }
                        }
                    }
                }
            }
            .padding(14)
            .frame(width: cardWidth)
            .frame(maxHeight: cardMaxHeight, alignment: .top)
            .padLiquidGlassRounded(cornerRadius: 22, interactive: true)
            .position(x: cardCenterX, y: cardCenterY)
        }
    }

    private var locationInsertRow: some View {
        let dms = AviationAlmanac.formatDmsMinutes(
            latitudeDeg: selection.latitudeDeg,
            longitudeDeg: selection.longitudeDeg
        )
        let elevText: String = {
            let m = selection.groundElevationMeters
            guard m.isFinite else { return "" }
            return controller.primaryBody == .earth
                ? String(format: ", %.0f'", m * 3.28084)
                : String(format: ", %.0f m", m)
        }()
        let fromOwn: String = {
            guard let own = controller.latestFrame?.ownship,
                  let oLat = own.latitudeDeg,
                  let oLon = own.longitudeDeg else {
                return String(format: "%.4f°, %.4f°", selection.latitudeDeg, selection.longitudeDeg)
            }
            let leg = RouteLegMetrics.between(
                lat1Deg: oLat,
                lon1Deg: oLon,
                lat2Deg: selection.latitudeDeg,
                lon2Deg: selection.longitudeDeg,
                radiusMeters: controller.bodyParameters.renderRadiusMeters
            )
            return String(format: "%.1f NM, %03.0f°T away", leg.distanceNauticalMiles, leg.initialBearingTrueDeg)
        }()

        return HStack(spacing: 8) {
            Button {
                if controller.insertFlightPlanPoint(selection.heldPoint, beforeWaypointId: selection.toWaypointId) {
                    onBanner("Inserted \(selection.heldPoint.identifier) between \(selection.fromIdent) → \(selection.toIdent)")
                } else {
                    onBanner("Route changed — leg \(selection.fromIdent) → \(selection.toIdent) is no longer available")
                }
                onDismiss()
            } label: {
                HStack(spacing: 9) {
                    ZStack {
                        Circle()
                            .fill(PadFplPalette.confirmed.opacity(0.20))
                            .frame(width: 24, height: 24)
                        Image(systemName: "scope")
                            .font(.system(size: 13, weight: .bold))
                            .foregroundStyle(PadFplPalette.confirmed)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text("\(dms)\(elevText)")
                            .font(.system(size: 13.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                        Text(fromOwn)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 2)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Divider()
                .frame(height: 28)

            Button("More") {
                let pt = selection.heldPoint
                onDismiss()
                onInspectDetails(pt)
            }
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(PadFplPalette.plannedRoute)
            .buttonStyle(.plain)
            .padding(.horizontal, 4)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
    }

    private func nearbyInsertRow(_ cand: NearbyNavigationCandidate) -> some View {
        let pt = cand.point
        let roleTint: Color = cand.isUserWaypoint
            ? PadFplPalette.waypoint
            : (pt.kind == .airport ? PadFplPalette.plannedRoute : PadFplPalette.waypoint)
        let cardinal = Self.cardinalCompass(from: cand.bearingFromTouchDeg)
        let distAway = cand.distanceNm < 0.1
            ? "(at point)"
            : String(format: "(%.1f NM %@)", cand.distanceNm, cardinal)
        let titleLine = pt.kind == .airport
            ? "\(pt.identifier): \(pt.name)"
            : pt.identifier
        let subLine = pt.kind == .airport
            ? "\(pt.region)  \(distAway)"
            : "\(pt.name)  \(distAway)"

        return HStack(spacing: 8) {
            Button {
                if controller.insertFlightPlanPoint(pt, beforeWaypointId: selection.toWaypointId) {
                    onBanner("Inserted \(pt.identifier) between \(selection.fromIdent) → \(selection.toIdent)")
                } else {
                    onBanner("Route changed — leg \(selection.fromIdent) → \(selection.toIdent) is no longer available")
                }
                onDismiss()
            } label: {
                HStack(spacing: 9) {
                    Image(systemName: cand.isUserWaypoint ? "mappin.and.ellipse" : pt.kind.symbolName)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(roleTint)
                        .frame(width: 24)

                    VStack(alignment: .leading, spacing: 2) {
                        Text(titleLine)
                            .font(.system(size: 13.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                        Text(subLine)
                            .font(.system(size: 11))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 2)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Divider()
                .frame(height: 28)

            Button("More") {
                onDismiss()
                onInspectDetails(pt)
            }
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(PadFplPalette.plannedRoute)
            .buttonStyle(.plain)
            .padding(.horizontal, 4)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
    }

    private static func cardinalCompass(from bearingDeg: Double) -> String {
        let dirs = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
        let norm = ((bearingDeg.truncatingRemainder(dividingBy: 360.0)) + 360.0).truncatingRemainder(dividingBy: 360.0)
        let idx = Int(((norm + 22.5) / 45.0).rounded(.down)) % 8
        return dirs[idx]
    }
}
