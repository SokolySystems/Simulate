import SwiftUI
import UIKit
import UniformTypeIdentifiers
import FlightDeckKit

/// ForeFlight & `Pilotage`-aligned Flight Plan (`FPL`) route pill editor:
/// - Quiet-Dark-Cockpit state-driven identifier pills (`#E850E8` active `▸ TO`, `#68707C` sequenced past,
///   `#262B33` / `#ECF0F3` upcoming, `#00FFFF` `2 pt` selected outline — zero rainbow hue clutter)
/// - Non-color geometric type differentiation (`✈`, `VORTAC`, `VOR`, `NDB`, `FIX`, `GPS`, `SITE`)
/// - Deterministic `PadRouteInputGeometry` + permanent sibling `PadAsciiBackspaceTextField` (`Pilotage` pattern,
///   so `Clear` or Backspace to empty never destroys a `UITextField` cell or mutates SwiftUI height mid-pass)
/// - Long-press drag-and-drop reordering (`UICollectionViewDragDelegate` / `DropDelegate`)
/// - Strict ASCII-only input (`A-Z`, `0-9`, space, `./+-` for `LAT/LON`)
struct PadRouteFlowEditor: View {
    @Environment(\.openURL) private var openURL
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var orbit: OrbitCameraState
    var initialDraftQuery: String = ""
    var autoFocusOnAppear: Bool = true
    var onInspectPlate: ((PresentedPlateRequest) -> Void)? = nil
    var onPinnedPlateToMap: ((PinnedMapPlate) -> Void)? = nil
    var onInspectWaypointDetails: ((NavigationPoint) -> Void)? = nil
    var onFocusAirportProcedures: ((String) -> Void)? = nil

    @State private var draftToken: String = ""
    @State private var didSeedInitialQuery: Bool = false
    @State private var selectedBubbleIndex: Int?
    @State private var insertionIndex: Int = Int.max
    @State private var highlightedMatchIndex: Int = 0
    @State private var userNavigatedMatches: Bool = false
    @State private var statusMessage: String?
    @State private var statusIsWarning: Bool = false
    @State private var isFplFileImporterPresented: Bool = false
    @State private var editedWaypointItem: EditedRouteWaypointItem?
    @State private var isInlineEditExpanded: Bool = false

    private var effectiveInsertionIndex: Int {
        min(max(insertionIndex, 0), controller.flightPlanWaypoints.count)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            headerRow

            if controller.primaryBody == .earth, !controller.isEarthNavdataUsable {
                expiredNavdataBanner
            }

            PadRouteInputRepresentable(
                waypoints: controller.flightPlanWaypoints,
                activeWaypointIndex: controller.activeWaypointIndex,
                autoFocusOnAppear: autoFocusOnAppear,
                selectedBubbleIndex: $selectedBubbleIndex,
                insertionIndex: $insertionIndex,
                draftToken: $draftToken,
                onReorder: { reordered in
                    controller.replaceFlightPlanWaypoints(reordered)
                    selectedBubbleIndex = nil
                    if insertionIndex != Int.max {
                        insertionIndex = min(max(insertionIndex, 0), reordered.count)
                        if insertionIndex >= reordered.count {
                            insertionIndex = Int.max
                        }
                    }
                    statusMessage = nil
                },
                onDeleteAt: { index in
                    guard index >= 0, index < controller.flightPlanWaypoints.count else { return }
                    let wpId = controller.flightPlanWaypoints[index].id
                    controller.removeFlightPlanWaypoint(id: wpId)
                    selectedBubbleIndex = nil
                    if insertionIndex != Int.max {
                        if index < insertionIndex {
                            insertionIndex = max(0, insertionIndex - 1)
                        }
                        if insertionIndex >= controller.flightPlanWaypoints.count {
                            insertionIndex = Int.max
                        }
                    }
                    statusIsWarning = false
                    statusMessage = nil
                },
                onCommitTokens: { tokens in
                    commitAsciiTokens(tokens)
                },
                onArrowUp: {
                    if stepAutocompleteHighlight(delta: -1) {
                        return true
                    }
                    if draftToken.isEmpty {
                        selectedBubbleIndex = nil
                        insertionIndex = 0
                        return true
                    }
                    return false
                },
                onArrowDown: {
                    if stepAutocompleteHighlight(delta: 1) {
                        return true
                    }
                    if draftToken.isEmpty {
                        selectedBubbleIndex = nil
                        insertionIndex = Int.max
                        return true
                    }
                    return false
                },
                onTabComplete: {
                    handleTabCompletion()
                },
                onReturnKey: {
                    handleReturnCompletion()
                },
                onEscapeKey: {
                    handleEscapeKey()
                },
                onUndoRoute: {
                    selectedBubbleIndex = nil
                    isInlineEditExpanded = false
                    if controller.undoFlightPlanEdit() {
                        statusIsWarning = false
                        statusMessage = nil
                    }
                },
                onRedoRoute: {
                    selectedBubbleIndex = nil
                    isInlineEditExpanded = false
                    if controller.redoFlightPlanEdit() {
                        statusIsWarning = false
                        statusMessage = nil
                    }
                },
                onRejectNonAscii: {
                    statusIsWarning = true
                    statusMessage = "ASCII only: enter ICAO/FAA IDs, LAT/LON, or @altitude (e.g. 47N@2000', 47N@>=2000)."
                }
            )
            .background(
                PadFplPalette.surfaceWell,
                in: RoundedRectangle(cornerRadius: 12, style: .continuous)
            )

            if let msg = statusMessage {
                HStack(spacing: 6) {
                    Image(systemName: statusIsWarning ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                        .font(.caption2)
                        .foregroundStyle(statusIsWarning ? PadFplPalette.caution : PadFplPalette.confirmed)
                    Text(msg)
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(statusIsWarning ? PadFplPalette.caution : .secondary)
                    Spacer(minLength: 0)
                }
            }

            if let selIdx = selectedBubbleIndex,
               selIdx >= 0,
               selIdx < controller.flightPlanWaypoints.count {
                selectedBubbleInspector(index: selIdx, waypoint: controller.flightPlanWaypoints[selIdx])
            }

            let matches = activeSearchMatches
            if !matches.isEmpty {
                autocompleteMatchesList(matches)
            }
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
        .onAppear {
            if !didSeedInitialQuery, !initialDraftQuery.isEmpty {
                didSeedInitialQuery = true
                if let normalized = RouteAsciiInput.normalized(initialDraftQuery) {
                    draftToken = normalized.trimmingCharacters(in: .whitespaces)
                }
            }
        }
        .onChange(of: draftToken) { _, _ in
            highlightedMatchIndex = 0
            userNavigatedMatches = false
        }
        .fileImporter(
            isPresented: $isFplFileImporterPresented,
            allowedContentTypes: [
                UTType(filenameExtension: "fpl") ?? .xml,
                UTType(filenameExtension: "gpx") ?? .xml,
                .xml,
                .plainText,
            ],
            allowsMultipleSelection: false
        ) { result in
            switch result {
            case .success(let urls):
                guard let url = urls.first else { return }
                selectedBubbleIndex = nil
                insertionIndex = Int.max
                let imported = controller.importExternalFlightPlan(from: url)
                statusIsWarning = !imported.succeeded
                statusMessage = imported.message
            case .failure(let err):
                statusIsWarning = true
                statusMessage = "Import cancelled: \(err.localizedDescription)"
            }
        }
        .sheet(item: $editedWaypointItem) { item in
            PadWaypointRouteEditSheet(controller: controller, waypointId: item.waypointId)
                .presentationDetents([.medium, .large])
                .presentationDragIndicator(.visible)
        }
    }

    private var expiredNavdataBanner: some View {
        let validity = controller.earthNavdataValidity
        return HStack(spacing: 8) {
            Image(systemName: "xmark.octagon.fill")
                .foregroundStyle(PadFplPalette.destructive)
            VStack(alignment: .leading, spacing: 1) {
                Text("NAVIGATION DATABASE INVALID (\(validity.badgeText))")
                    .font(.system(size: 10.5, weight: .heavy, design: .monospaced))
                    .foregroundStyle(PadFplPalette.destructive)
                Text(validity.detailNote)
                    .font(.system(size: 9.5))
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(PadFplPalette.destructive.opacity(0.14), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private var headerRow: some View {
        let isEmpty = controller.flightPlanWaypoints.isEmpty
        let canReverse = controller.flightPlanWaypoints.count >= 2

        return HStack(spacing: 8) {
            Label("Flight Plan Route", systemImage: "point.bottomleft.forward.to.arrow.triangle.scurvepath.fill")
                .font(.subheadline.weight(.bold))
                .foregroundStyle(.primary)

            Spacer()

            if controller.totalFlightPlanDistanceNm > 0.1 {
                Text(String(format: "%.1f NM", controller.totalFlightPlanDistanceNm))
                    .font(.caption.monospaced().bold())
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(PadFplPalette.surfaceWell, in: Capsule())
                    .foregroundStyle(.primary)
            }

            if controller.primaryBody == .earth {
                panelSyncMenu(isEmpty: isEmpty)
            }

            Button {
                selectedBubbleIndex = nil
                isInlineEditExpanded = false
                if controller.undoFlightPlanEdit() {
                    if insertionIndex != Int.max && insertionIndex >= controller.flightPlanWaypoints.count {
                        insertionIndex = Int.max
                    }
                    statusIsWarning = false
                    statusMessage = nil
                }
            } label: {
                Image(systemName: "arrow.uturn.backward")
            }
            .disabled(!controller.canUndoFlightPlan)
            .font(.caption.weight(.semibold))
            .buttonStyle(.bordered)
            .tint(.secondary)
            .controlSize(.mini)
            .accessibilityLabel("Undo Route Edit")

            Button {
                selectedBubbleIndex = nil
                isInlineEditExpanded = false
                if controller.redoFlightPlanEdit() {
                    if insertionIndex != Int.max && insertionIndex >= controller.flightPlanWaypoints.count {
                        insertionIndex = Int.max
                    }
                    statusIsWarning = false
                    statusMessage = nil
                }
            } label: {
                Image(systemName: "arrow.uturn.forward")
            }
            .disabled(!controller.canRedoFlightPlan)
            .font(.caption.weight(.semibold))
            .buttonStyle(.bordered)
            .tint(.secondary)
            .controlSize(.mini)
            .accessibilityLabel("Redo Route Edit")

            // Permanently mounted action buttons (`.disabled` instead of conditional removal mid-tap).
            Button("Reverse") {
                selectedBubbleIndex = nil
                _ = controller.reverseFlightPlanRoute()
                if insertionIndex != Int.max && insertionIndex >= controller.flightPlanWaypoints.count {
                    insertionIndex = Int.max
                }
            }
            .disabled(!canReverse)
            .font(.caption.weight(.semibold))
            .buttonStyle(.bordered)
            .tint(.secondary)
            .controlSize(.mini)

            Button("Clear") {
                selectedBubbleIndex = nil
                insertionIndex = Int.max
                draftToken = ""
                statusIsWarning = false
                statusMessage = nil
                controller.clearFlightPlan()
            }
            .disabled(isEmpty)
            .font(.caption.weight(.semibold))
            .buttonStyle(.bordered)
            .tint(isEmpty ? .secondary : PadFplPalette.destructive)
            .controlSize(.mini)
        }
    }

    private func panelSyncMenu(isEmpty: Bool) -> some View {
        let st = controller.panelStatus
        let panelConnected = controller.isGarminAccessoryConnected || controller.isConnextConnected
        let modelLabel = st.panelModel.isEmpty ? "Garmin Panel" : st.panelModel
        let menuTint = panelConnected ? PadFplPalette.confirmed : PadFplPalette.plannedRoute

        return Menu {
            Section("ForeFlight & Garmin File / Link Exchange") {
                Button {
                    isFplFileImporterPresented = true
                } label: {
                    Label("Import ForeFlight / Garmin (.fpl, .gpx)…", systemImage: "doc.badge.plus")
                }

                Button {
                    selectedBubbleIndex = nil
                    let clip = UIPasteboard.general.string ?? ""
                    guard !clip.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                        statusIsWarning = true
                        statusMessage = "Clipboard is empty — copy a ForeFlight link, .fpl XML, or ICAO route first."
                        return
                    }
                    let res = controller.importExternalFlightPlan(textOrUrlString: clip)
                    if res.succeeded {
                        insertionIndex = Int.max
                    }
                    statusIsWarning = !res.succeeded
                    statusMessage = res.message
                } label: {
                    Label("Paste ForeFlight / Garmin Route or Link", systemImage: "doc.on.clipboard")
                }

                if panelConnected {
                    Button {
                        selectedBubbleIndex = nil
                        let clip = UIPasteboard.general.string ?? ""
                        guard !clip.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                            statusIsWarning = true
                            statusMessage = "Clipboard is empty — copy a ForeFlight link, .fpl XML, or ICAO route first."
                            return
                        }
                        let res = controller.importExternalFlightPlan(textOrUrlString: clip)
                        if res.succeeded {
                            insertionIndex = Int.max
                            let pkts = controller.sendPlanToPanel(mode: .enrouteFixesOnly)
                            statusIsWarning = pkts.isEmpty
                            statusMessage = pkts.isEmpty ? controller.panelSyncNote : "\(res.message) · Sent to Panel"
                        } else {
                            statusIsWarning = true
                            statusMessage = res.message
                        }
                    } label: {
                        Label("Paste ForeFlight Route & Send to Panel", systemImage: "paperplane.circle.fill")
                    }
                }

                if !isEmpty, let ffUrl = FlightPlanExchange.foreFlightLaunchURL(
                    waypoints: controller.flightPlanWaypoints,
                    cruiseKtas: controller.plannedCruiseKtas,
                    cruiseAltitudeFt: controller.plannedCruiseAltitudeFt
                ) {
                    Button {
                        openURL(ffUrl)
                    } label: {
                        Label("Open Route in ForeFlight", systemImage: "arrow.up.forward.app")
                    }
                }

                if !isEmpty, let exportUrl = controller.exportGarminFplTemporaryFile() {
                    ShareLink(item: exportUrl) {
                        Label("Export / Share .fpl to ForeFlight / Garmin…", systemImage: "square.and.arrow.up.on.square")
                    }
                }
            }

            Section("\(modelLabel) · \(panelConnected ? (st.panelAuthenticated ? "Authenticated" : "Connected") : "Standby")") {
                Button {
                    selectedBubbleIndex = nil
                    let ok = controller.getPlanFromPanel()
                    if ok {
                        insertionIndex = Int.max
                    }
                    statusIsWarning = !ok
                    statusMessage = controller.panelSyncNote
                } label: {
                    Label("Get Plan from Panel", systemImage: "square.and.arrow.down")
                }

                if panelConnected {
                    Button {
                        selectedBubbleIndex = nil
                        let ok = controller.getPlanFromPanel()
                        if ok {
                            insertionIndex = Int.max
                            if let ffUrl = FlightPlanExchange.foreFlightLaunchURL(
                                waypoints: controller.flightPlanWaypoints,
                                cruiseKtas: controller.plannedCruiseKtas,
                                cruiseAltitudeFt: controller.plannedCruiseAltitudeFt
                            ) {
                                openURL(ffUrl)
                            }
                        }
                        statusIsWarning = !ok
                        statusMessage = controller.panelSyncNote
                    } label: {
                        Label("Pull Panel Plan → ForeFlight", systemImage: "arrow.triangle.swap")
                    }
                }

                Button {
                    let pkts = controller.sendPlanToPanel(mode: .enrouteFixesOnly)
                    statusIsWarning = pkts.isEmpty
                    statusMessage = controller.panelSyncNote
                } label: {
                    Label("Send Plan to Panel (Fixes :F:)", systemImage: "square.and.arrow.up")
                }
                .disabled(isEmpty)

                if controller.activeDepartureProcedure != nil
                    || controller.activeArrivalProcedure != nil
                    || controller.activeApproachProcedure != nil {
                    Button {
                        let pkts = controller.sendPlanToPanel(mode: .garminGfpProcedures)
                        statusIsWarning = pkts.isEmpty
                        statusMessage = controller.panelSyncNote
                    } label: {
                        Label("Send Plan + GFP Procedures (:D:/:AP:)", systemImage: "point.3.connected.trianglepath.dotted")
                    }
                    .disabled(isEmpty)
                }
            }

            Section("Panel Route Cache (FPN/RP)") {
                Text(st.panelRoutePreview)
                if let dep = st.panelDepartureTag {
                    Text("Panel SID: \(dep)")
                }
                if let arr = st.panelArrivalTag {
                    Text("Panel STAR: \(arr)")
                }
                if let app = st.panelApproachTag {
                    Text("Panel Approach: \(app)")
                }
                if let from = st.panelActiveLegFrom, let to = st.panelActiveLegTo {
                    Text("Active Leg: \(from) → \(to)")
                }
                Text("Connext FPN/RI sends lateral coords/GFP only (alt/turn stay local).")
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: "arrow.left.arrow.right")
                    .font(.system(size: 10, weight: .bold))
                Text("Import / Panel")
                    .font(.caption.weight(.semibold))
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 4)
            .background(menuTint.opacity(0.16), in: Capsule())
            .foregroundStyle(menuTint)
        }
        .accessibilityLabel("ForeFlight and Garmin Flight Plan Import Export and Panel Transfer")
    }

    private func selectedBubbleInspector(index: Int, waypoint: FlightPlanWaypoint) -> some View {
        let isActive = (index == controller.activeWaypointIndex)
        let roleTint: Color = isActive
            ? PadFplPalette.activeLeg
            : (waypoint.kind == .airport ? PadFplPalette.plannedRoute : PadFplPalette.waypoint)
        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: waypoint.kind.symbolName)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(roleTint)
                    .frame(width: 22)

                if !waypoint.kind.badge.isEmpty {
                    Text(waypoint.kind.badge)
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(PadFplPalette.surfaceWell, in: Capsule())
                        .foregroundStyle(.secondary)
                }

                if !waypoint.airwayOrProcedureTag.isEmpty {
                    Text(waypoint.airwayOrProcedureTag)
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(PadFplPalette.surfaceWell, in: Capsule())
                        .foregroundStyle(.secondary)
                }

                VStack(alignment: .leading, spacing: 1) {
                    Text(waypoint.name == waypoint.ident ? waypoint.ident : "\(waypoint.ident) · \(waypoint.name)")
                        .font(.caption.monospaced().bold())
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Text(
                        String(
                            format: "%.4f°, %.4f°%@%@%@",
                            waypoint.latitudeDeg,
                            waypoint.longitudeDeg,
                            waypoint.region.isEmpty ? "" : " · \(waypoint.region)",
                            waypoint.effectiveAltitudeDisplayTag.isEmpty ? "" : " · \(waypoint.effectiveAltitudeDisplayTag)",
                            waypoint.turnBadgeText.isEmpty ? "" : " · \(waypoint.turnBadgeText)"
                        )
                    )
                    .font(.system(size: 9.5, design: .monospaced))
                    .foregroundStyle(.secondary)
                }

                Spacer(minLength: 4)

                Button {
                    withAnimation(.easeInOut(duration: 0.16)) {
                        isInlineEditExpanded.toggle()
                    }
                } label: {
                    Label("Alt/Turn", systemImage: "slider.horizontal.3")
                        .font(.system(size: 10, weight: .bold))
                }
                .buttonStyle(.bordered)
                .tint(
                    (isInlineEditExpanded || waypoint.altitudeConstraint.isAssigned || waypoint.turnType != .flyBy || waypoint.turnDirection != .auto)
                        ? PadFplPalette.confirmed
                        : PadFplPalette.plannedRoute
                )
                .controlSize(.mini)

                if waypoint.kind == .airport,
                   controller.primaryBody == .earth {
                    if let onFocusAirportProcedures {
                        let procCount = controller.availableCifpProcedures(forAirport: waypoint.ident).count
                        if procCount > 0 {
                            Button {
                                onFocusAirportProcedures(waypoint.ident)
                            } label: {
                                Label("Proc (\(procCount))", systemImage: "arrow.triangle.turn.up.right.diamond")
                                    .font(.system(size: 10, weight: .bold))
                            }
                            .buttonStyle(.bordered)
                            .tint(PadFplPalette.plannedRoute)
                            .controlSize(.mini)
                        }
                    }

                    let aptPlates = controller.availablePlates(forAirport: waypoint.ident)
                    if !aptPlates.isEmpty {
                        Menu {
                            Section("\(waypoint.ident) Plates on Map") {
                                ForEach(aptPlates.filter(\.supportsMapOverlay)) { plate in
                                    Button {
                                        if let pinned = controller.pinPlateToMap(plate) {
                                            onPinnedPlateToMap?(pinned)
                                        }
                                    } label: {
                                        Label(plate.title, systemImage: "map.fill")
                                    }
                                }
                            }
                            Section("\(waypoint.ident) Fullscreen Plates") {
                                ForEach(aptPlates) { plate in
                                    Button {
                                        onInspectPlate?(
                                            PresentedPlateRequest(
                                                descriptor: plate,
                                                procedure: nil,
                                                runwayTransitionIdent: nil,
                                                enrouteOrFeederTransitionIdent: nil
                                            )
                                        )
                                    } label: {
                                        Label(plate.title, systemImage: "doc.richtext")
                                    }
                                }
                            }
                        } label: {
                            Label("Plates", systemImage: "doc.richtext.fill")
                                .font(.system(size: 10, weight: .bold))
                        }
                        .buttonStyle(.bordered)
                        .tint(PadFplPalette.plannedRoute)
                        .controlSize(.mini)
                    }
                }

                if let onInspectWaypointDetails {
                    Button {
                        let pt = NavigationPoint(
                            key: waypoint.pointKey,
                            identifier: waypoint.ident,
                            kind: waypoint.kind,
                            name: waypoint.name,
                            region: waypoint.region,
                            latitudeDeg: waypoint.latitudeDeg,
                            longitudeDeg: waypoint.longitudeDeg,
                            elevationDatumM: waypoint.altitudeDatumM,
                            runways: waypoint.runways
                        )
                        onInspectWaypointDetails(pt)
                    } label: {
                        Label("Info", systemImage: "info.circle")
                            .font(.system(size: 10, weight: .bold))
                    }
                    .buttonStyle(.bordered)
                    .tint(PadFplPalette.plannedRoute)
                    .controlSize(.mini)
                }

                Button("Direct-To") {
                    controller.activateDirectTo(waypointId: waypoint.id)
                    statusIsWarning = false
                    statusMessage = "Direct-To \(waypoint.ident)"
                }
                .buttonStyle(.borderedProminent)
                .tint(PadFplPalette.activeLeg)
                .controlSize(.mini)
                .font(.system(size: 10, weight: .bold, design: .monospaced))

                Button("Map") {
                    orbit.latitude = waypoint.latitudeDeg
                    orbit.longitude = waypoint.longitudeDeg
                    orbit.zoom = max(orbit.zoom, 9.6)
                    primaryMode = .map
                }
                .buttonStyle(.bordered)
                .tint(PadFplPalette.plannedRoute)
                .controlSize(.mini)
                .font(.system(size: 10, weight: .semibold))

                Button {
                    let isRemovingSelected = (selectedBubbleIndex == index)
                    selectedBubbleIndex = nil
                    isInlineEditExpanded = false
                    controller.removeFlightPlanWaypoint(id: waypoint.id)
                    if isRemovingSelected || insertionIndex != Int.max {
                        if index < insertionIndex {
                            insertionIndex = max(0, insertionIndex - 1)
                        }
                        if insertionIndex >= controller.flightPlanWaypoints.count {
                            insertionIndex = Int.max
                        }
                    }
                } label: {
                    Image(systemName: "trash")
                }
                .buttonStyle(.bordered)
                .tint(PadFplPalette.destructive)
                .controlSize(.mini)
            }

            if isInlineEditExpanded {
                inlineAltTurnQuickStrip(index: index, waypoint: waypoint)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(PadTheme.background.opacity(0.75), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(PadTheme.separator, lineWidth: 1)
        )
    }

    @ViewBuilder
    private func inlineAltTurnQuickStrip(index: Int, waypoint: FlightPlanWaypoint) -> some View {
        let baseAltFt: Int = switch waypoint.altitudeConstraint {
        case .none: max(controller.plannedCruiseAltitudeFt, 1_500)
        case .at(let ft), .atOrAbove(let ft), .atOrBelow(let ft): ft
        case .between(let lo, _): lo
        }
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                Button("None") {
                    controller.updateFlightPlanWaypoint(
                        id: waypoint.id,
                        altitudeConstraint: .none,
                        turnType: waypoint.turnType,
                        turnDirection: waypoint.turnDirection
                    )
                }
                .buttonStyle(.bordered)
                .tint(waypoint.altitudeConstraint == .none ? PadFplPalette.confirmed : .secondary)
                .controlSize(.mini)

                Button("@") {
                    controller.updateFlightPlanWaypoint(
                        id: waypoint.id,
                        altitudeConstraint: .at(feet: baseAltFt),
                        turnType: waypoint.turnType,
                        turnDirection: waypoint.turnDirection
                    )
                }
                .buttonStyle(.bordered)
                .tint({ if case .at = waypoint.altitudeConstraint { return PadFplPalette.confirmed }; return PadFplPalette.plannedRoute }())
                .controlSize(.mini)

                Button("≥") {
                    controller.updateFlightPlanWaypoint(
                        id: waypoint.id,
                        altitudeConstraint: .atOrAbove(feet: baseAltFt),
                        turnType: waypoint.turnType,
                        turnDirection: waypoint.turnDirection
                    )
                }
                .buttonStyle(.bordered)
                .tint({ if case .atOrAbove = waypoint.altitudeConstraint { return PadFplPalette.confirmed }; return PadFplPalette.plannedRoute }())
                .controlSize(.mini)

                Button("≤") {
                    controller.updateFlightPlanWaypoint(
                        id: waypoint.id,
                        altitudeConstraint: .atOrBelow(feet: baseAltFt),
                        turnType: waypoint.turnType,
                        turnDirection: waypoint.turnDirection
                    )
                }
                .buttonStyle(.bordered)
                .tint({ if case .atOrBelow = waypoint.altitudeConstraint { return PadFplPalette.confirmed }; return PadFplPalette.plannedRoute }())
                .controlSize(.mini)

                if waypoint.altitudeConstraint.isAssigned {
                    Button("-500'") {
                        controller.updateFlightPlanWaypoint(
                            id: waypoint.id,
                            altitudeConstraint: shiftConstraint(waypoint.altitudeConstraint, delta: -500),
                            turnType: waypoint.turnType,
                            turnDirection: waypoint.turnDirection
                        )
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)

                    Text(waypoint.effectiveAltitudeDisplayTag)
                        .font(.system(size: 10.5, weight: .heavy, design: .monospaced))
                        .foregroundStyle(PadFplPalette.confirmed)

                    Button("+500'") {
                        controller.updateFlightPlanWaypoint(
                            id: waypoint.id,
                            altitudeConstraint: shiftConstraint(waypoint.altitudeConstraint, delta: 500),
                            turnType: waypoint.turnType,
                            turnDirection: waypoint.turnDirection
                        )
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                }

                Divider().frame(height: 16)

                Button(waypoint.turnType == .flyOver ? "◎ Fly-Over" : "Fly-By") {
                    let next: WaypointTurnType = waypoint.turnType == .flyOver ? .flyBy : .flyOver
                    controller.updateFlightPlanWaypoint(
                        id: waypoint.id,
                        altitudeConstraint: waypoint.altitudeConstraint,
                        turnType: next,
                        turnDirection: waypoint.turnDirection
                    )
                }
                .buttonStyle(.bordered)
                .tint(waypoint.turnType == .flyOver ? PadFplPalette.activeLeg : .secondary)
                .controlSize(.mini)

                Button("Dir: \(waypoint.turnDirection.rawValue)") {
                    let nextDir: WaypointTurnDirection = switch waypoint.turnDirection {
                    case .auto: .left
                    case .left: .right
                    case .right: .auto
                    }
                    controller.updateFlightPlanWaypoint(
                        id: waypoint.id,
                        altitudeConstraint: waypoint.altitudeConstraint,
                        turnType: waypoint.turnType,
                        turnDirection: nextDir
                    )
                }
                .buttonStyle(.bordered)
                .tint(waypoint.turnDirection != .auto ? PadFplPalette.confirmed : .secondary)
                .controlSize(.mini)

                Button("Between / Custom…") {
                    editedWaypointItem = EditedRouteWaypointItem(waypointId: waypoint.id)
                }
                .buttonStyle(.bordered)
                .tint(PadFplPalette.plannedRoute)
                .controlSize(.mini)
            }
            .font(.system(size: 10, weight: .bold, design: .monospaced))
        }
        .onChange(of: selectedBubbleIndex) { _, _ in
            isInlineEditExpanded = false
        }
    }

    private func shiftConstraint(_ current: WaypointAltitudeConstraint, delta: Int) -> WaypointAltitudeConstraint {
        func clampFt(_ v: Int) -> Int { min(max(v, 500), 45_000) }
        switch current {
        case .none:
            return .at(feet: clampFt(max(controller.plannedCruiseAltitudeFt, 1_500) + delta))
        case .at(let ft):
            return .at(feet: clampFt(ft + delta))
        case .atOrAbove(let ft):
            return .atOrAbove(feet: clampFt(ft + delta))
        case .atOrBelow(let ft):
            return .atOrBelow(feet: clampFt(ft + delta))
        case .between(let lo, let hi):
            return .between(lowerFeet: clampFt(lo + delta), upperFeet: clampFt(hi + delta))
        }
    }

    private var activeSearchMatches: [NavigationPoint] {
        let trimmed = draftToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return [] }
        let lastWord = RouteAsciiInput.words(from: trimmed).last ?? trimmed
        let queryIdent = RouteAsciiInput.splitWaypointAndAltitude(lastWord).baseIdent
        guard !queryIdent.isEmpty else { return [] }
        return controller.searchNavigationPoints(queryIdent, limit: 7)
    }

    private func autocompleteMatchesList(_ matches: [NavigationPoint]) -> some View {
        let wps = controller.flightPlanWaypoints
        let insIdx = effectiveInsertionIndex
        let refWp = insIdx > 0 ? wps[insIdx - 1] : wps.first
        let refLat = refWp?.latitudeDeg ?? controller.latestFrame?.ownship.latitudeDeg
        let refLon = refWp?.longitudeDeg ?? controller.latestFrame?.ownship.longitudeDeg
        let bodyR = controller.bodyParameters.renderRadiusMeters
        let safeHighlightIdx = min(max(highlightedMatchIndex, 0), max(matches.count - 1, 0))
        let draftUpper = draftToken.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()

        return VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(matches.enumerated()), id: \.element.id) { idx, pt in
                let isHighlighted = (idx == safeHighlightIdx)
                Button {
                    appendCandidatePoint(pt)
                } label: {
                    HStack(spacing: 8) {
                        waypointLeadingIndicator(for: pt.kind)

                        Text(pt.identifier)
                            .font(.system(size: 13, weight: .bold, design: .monospaced))
                            .foregroundStyle(.primary)
                            .frame(minWidth: 54, alignment: .leading)

                        Text(pt.name)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)

                        Spacer(minLength: 4)

                        if !pt.region.isEmpty {
                            Text(pt.region)
                                .font(.system(size: 9.5, weight: .semibold, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }

                        if let lat0 = refLat, let lon0 = refLon {
                            let distNm = RouteLegMetrics.between(
                                lat1Deg: lat0,
                                lon1Deg: lon0,
                                lat2Deg: pt.latitudeDeg,
                                lon2Deg: pt.longitudeDeg,
                                radiusMeters: bodyR
                            ).distanceNauticalMiles
                            Text(String(format: "%.0f NM", distNm))
                                .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                                .foregroundStyle(PadFplPalette.plannedRoute)
                                .frame(width: 56, alignment: .trailing)
                        }

                        if isHighlighted {
                            Text(draftUpper == pt.identifier.uppercased() ? "↵" : "⇥ / ↵")
                                .font(.system(size: 9, weight: .bold, design: .monospaced))
                                .padding(.horizontal, 5)
                                .padding(.vertical, 2)
                                .background(PadFplPalette.plannedRoute.opacity(0.20), in: Capsule())
                                .foregroundStyle(PadFplPalette.plannedRoute)
                        }
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .background(
                        isHighlighted ? PadFplPalette.plannedRoute.opacity(0.22) : PadFplPalette.surfaceWell,
                        in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(
                                isHighlighted ? PadFplPalette.plannedRoute.opacity(0.55) : .clear,
                                lineWidth: 1
                            )
                    )
                }
                .buttonStyle(.plain)
            }
        }
    }

    @ViewBuilder
    private func waypointLeadingIndicator(for kind: WaypointKind) -> some View {
        if kind == .airport {
            // ForeFlight-style airport icon without redundant "APT" text.
            HStack(spacing: 4) {
                Image(systemName: "airplane.circle.fill")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(PadFplPalette.plannedRoute)
            }
            .frame(width: 52, alignment: .center)
        } else {
            Text(kind.badge)
                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                .frame(width: 52)
                .padding(.vertical, 3)
                .background(PadFplPalette.waypoint.opacity(0.14), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                .foregroundStyle(PadFplPalette.waypoint)
        }
    }

    private func stepAutocompleteHighlight(delta: Int) -> Bool {
        let matches = activeSearchMatches
        guard !matches.isEmpty else { return false }
        highlightedMatchIndex = (highlightedMatchIndex + delta + matches.count) % matches.count
        userNavigatedMatches = true
        return true
    }

    private func handleTabCompletion() {
        let matches = activeSearchMatches
        if !matches.isEmpty {
            let safeIdx = min(max(highlightedMatchIndex, 0), matches.count - 1)
            let match = matches[safeIdx]
            let trimmedUpper = draftToken.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
            if trimmedUpper != match.identifier.uppercased() {
                draftToken = match.identifier
                highlightedMatchIndex = 0
                userNavigatedMatches = false
            } else {
                appendCandidatePoint(match)
            }
            return
        }
        let words = RouteAsciiInput.words(from: draftToken)
        if !words.isEmpty {
            commitAsciiTokens(words)
        }
    }

    private func handleReturnCompletion() -> Bool {
        let words = RouteAsciiInput.words(from: draftToken)
        let matches = activeSearchMatches
        if !matches.isEmpty {
            let singleWord = (words.count == 1) ? words[0] : ""
            let isDirectAirwayOrCoord = !singleWord.isEmpty && (
                RouteAsciiInput.parseCoordinate(singleWord) != nil
                || (controller.primaryBody == .earth && CifpProcedureDatabase.shared.lookupAirway(singleWord) != nil)
            )
            if isDirectAirwayOrCoord && !userNavigatedMatches {
                commitAsciiTokens(words)
            } else {
                let safeIdx = min(max(highlightedMatchIndex, 0), matches.count - 1)
                appendCandidatePoint(matches[safeIdx])
            }
            return true
        }
        if !words.isEmpty {
            commitAsciiTokens(words)
            return true
        }
        if selectedBubbleIndex != nil {
            selectedBubbleIndex = nil
            return true
        }
        return false
    }

    private func handleEscapeKey() -> Bool {
        if selectedBubbleIndex != nil {
            selectedBubbleIndex = nil
            return true
        }
        if !draftToken.isEmpty {
            draftToken = ""
            return true
        }
        return false
    }

    private func appendCandidatePoint(_ pt: NavigationPoint) {
        let lastWord = RouteAsciiInput.words(from: draftToken).last ?? ""
        let typedAlt = RouteAsciiInput.splitWaypointAndAltitude(lastWord).constraint
        var newWp = FlightPlanWaypoint(point: pt)
        if let typedAlt {
            newWp.altitudeConstraint = typedAlt
            newWp.altitudeConstraintTag = typedAlt.conciseLabel
        }
        if let replaceIdx = selectedBubbleIndex,
           replaceIdx >= 0,
           replaceIdx < controller.flightPlanWaypoints.count {
            var updated = controller.flightPlanWaypoints
            updated[replaceIdx] = FlightPlanWaypoint(
                id: updated[replaceIdx].id,
                point: pt,
                altitudeConstraintTag: newWp.altitudeConstraintTag,
                altitudeConstraint: newWp.altitudeConstraint
            )
            controller.replaceFlightPlanWaypoints(updated)
            selectedBubbleIndex = nil
            draftToken = ""
            statusIsWarning = false
            statusMessage = nil
        } else {
            let idx = effectiveInsertionIndex
            var updated = controller.flightPlanWaypoints
            updated.insert(newWp, at: idx)
            controller.replaceFlightPlanWaypoints(updated)
            if insertionIndex != Int.max {
                insertionIndex = (idx + 1 >= updated.count) ? Int.max : (idx + 1)
            }
            draftToken = ""
            statusIsWarning = false
            statusMessage = nil
        }
    }

    private func commitAsciiTokens(_ tokens: [String]) {
        if controller.primaryBody == .earth, !controller.isEarthNavdataUsable {
            let coordOnly = tokens.compactMap { RouteAsciiInput.parseCoordinate($0) }
            if coordOnly.count != tokens.count {
                statusIsWarning = true
                statusMessage = "NASR database expired & invalid — download current cycle before resolving identifiers."
                return
            }
        }

        let current = controller.flightPlanWaypoints
        let idx = effectiveInsertionIndex
        let prefix = Array(current[..<idx])
        let suffix = Array(current[idx...])
        let result = controller.appendRouteTokensWithCifp(tokens, onto: prefix)
        let combined = result.updated + suffix
        controller.replaceFlightPlanWaypoints(combined)
        if insertionIndex != Int.max {
            let delta = result.updated.count - prefix.count
            let nextIdx = min(max(idx + delta, 0), combined.count)
            insertionIndex = (nextIdx >= combined.count) ? Int.max : nextIdx
        }
        if result.unresolved.isEmpty {
            draftToken = ""
            statusIsWarning = false
            if let expanded = result.expandedNote {
                statusMessage = expanded
            } else {
                statusMessage = nil
            }
        } else {
            draftToken = result.unresolved.joined(separator: " ")
            statusIsWarning = true
            if controller.primaryBody == .earth, !controller.isCifpUsable,
               result.unresolved.contains(where: { CifpProcedureDatabase.shared.lookupAirway($0) != nil }) {
                statusMessage = "Procedures & airways database expired & invalid — sync current 28d cycle."
            } else {
                statusMessage = "Unknown waypoint/airway: \(result.unresolved.joined(separator: ", "))"
            }
        }
    }
}

// MARK: - Deterministic `Pilotage` `RouteInputGeometry` + Sibling `UITextField` Architecture

private struct PadRouteInputGeometry {
    static let insetX: CGFloat = 8
    static let insetY: CGFloat = 7
    static let spacing: CGFloat = 6
    static let rowHeight: CGFloat = 30

    let chipFrames: [CGRect]
    let fieldFrame: CGRect
    let totalHeight: CGFloat

    init(
        containerWidth: CGFloat,
        chipWidths: [CGFloat],
        insertionIndex: Int,
        textWidth: CGFloat
    ) {
        let innerWidth = max((containerWidth.isFinite ? containerWidth : 420) - Self.insetX * 2, 140)
        let insIdx = min(max(insertionIndex, 0), chipWidths.count)
        var cursorX: CGFloat = 0
        var cursorY: CGFloat = 0
        var frames: [CGRect] = []
        frames.reserveCapacity(chipWidths.count)
        var computedFieldFrame: CGRect = .zero

        func placeFieldAtEnd() {
            let minFieldW = min(innerWidth, max(chipWidths.isEmpty ? innerWidth : 150, textWidth + 28))
            if cursorX > 0 && cursorX + minFieldW > innerWidth {
                cursorX = 0
                cursorY += Self.rowHeight + Self.spacing
            }
            let fieldW = max(innerWidth - cursorX, 40)
            computedFieldFrame = CGRect(
                x: Self.insetX + cursorX,
                y: Self.insetY + cursorY,
                width: fieldW,
                height: Self.rowHeight
            )
        }

        func placeFieldInline() {
            let inlineFieldW = textWidth > 0.5 ? min(innerWidth, max(textWidth + 24, 48)) : 10
            if cursorX > 0 && cursorX + inlineFieldW > innerWidth {
                cursorX = 0
                cursorY += Self.rowHeight + Self.spacing
            }
            computedFieldFrame = CGRect(
                x: Self.insetX + cursorX,
                y: Self.insetY + cursorY,
                width: inlineFieldW,
                height: Self.rowHeight
            )
            cursorX += inlineFieldW + Self.spacing
        }

        for idx in chipWidths.indices {
            if idx == insIdx {
                placeFieldInline()
            }
            let w = min(chipWidths[idx], innerWidth)
            if cursorX > 0 && cursorX + w > innerWidth {
                cursorX = 0
                cursorY += Self.rowHeight + Self.spacing
            }
            frames.append(
                CGRect(
                    x: Self.insetX + cursorX,
                    y: Self.insetY + cursorY,
                    width: w,
                    height: Self.rowHeight
                )
            )
            cursorX += w + Self.spacing
        }

        if insIdx == chipWidths.count {
            placeFieldAtEnd()
        }

        self.chipFrames = frames
        self.fieldFrame = computedFieldFrame
        self.totalHeight = Self.insetY * 2 + cursorY + Self.rowHeight
    }
}

private final class PadRouteChipLayout: UICollectionViewLayout {
    var frames: [CGRect] = []
    var contentSize: CGSize = .zero

    override var collectionViewContentSize: CGSize { contentSize }

    override func layoutAttributesForElements(in rect: CGRect) -> [UICollectionViewLayoutAttributes]? {
        frames.indices.compactMap { idx in
            guard frames[idx].intersects(rect) else { return nil }
            return layoutAttributesForItem(at: IndexPath(item: idx, section: 0))
        }
    }

    override func layoutAttributesForItem(at indexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        guard frames.indices.contains(indexPath.item) else { return nil }
        let attr = UICollectionViewLayoutAttributes(forCellWith: indexPath)
        attr.frame = frames[indexPath.item]
        return attr
    }
}

private final class PadRouteInputContainerView: UIView {
    let chipLayout = PadRouteChipLayout()
    lazy var collectionView: UICollectionView = {
        let cv = UICollectionView(frame: .zero, collectionViewLayout: chipLayout)
        cv.backgroundColor = .clear
        cv.isScrollEnabled = false
        cv.showsHorizontalScrollIndicator = false
        cv.showsVerticalScrollIndicator = false
        cv.keyboardDismissMode = .none
        cv.dragInteractionEnabled = false
        cv.allowsFocus = false
        cv.remembersLastFocusedIndexPath = false
        return cv
    }()

    let textField = PadAsciiBackspaceTextField()
    var autoFocusOnAppear: Bool = true
    var didDismissInitialFocus: Bool = false
    private var didPerformInitialFocus: Bool = false
    var measureGeometry: ((CGFloat) -> PadRouteInputGeometry)?

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard window != nil, autoFocusOnAppear, !didPerformInitialFocus else { return }
        didPerformInitialFocus = true
        DispatchQueue.main.async { [weak self] in
            self?.focusTextFieldAtEnd()
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) { [weak self] in
            self?.focusTextFieldAtEnd()
        }
    }

    func focusTextFieldAtEnd() {
        guard window != nil, autoFocusOnAppear, !didDismissInitialFocus else { return }
        if !textField.isFirstResponder {
            textField.becomeFirstResponder()
        }
        let end = textField.endOfDocument
        textField.selectedTextRange = textField.textRange(from: end, to: end)
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        clipsToBounds = true

        textField.font = UIFont.monospacedSystemFont(ofSize: 13.5, weight: .semibold)
        textField.textColor = PadTheme.uiValue
        textField.tintColor = PadTheme.uiCommanded
        textField.keyboardType = .asciiCapable
        textField.autocapitalizationType = .allCharacters
        textField.autocorrectionType = .no
        textField.spellCheckingType = .no
        textField.smartQuotesType = .no
        textField.smartDashesType = .no
        textField.smartInsertDeleteType = .no
        textField.returnKeyType = .done

        addSubview(collectionView)
        addSubview(textField)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        return nil
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard let geom = measureGeometry?(bounds.width) else { return }
        collectionView.frame = bounds
        if chipLayout.frames != geom.chipFrames || chipLayout.contentSize != bounds.size {
            chipLayout.frames = geom.chipFrames
            chipLayout.contentSize = bounds.size
            chipLayout.invalidateLayout()
        }
        textField.frame = geom.fieldFrame
    }
}

private struct PadRouteInputRepresentable: UIViewRepresentable {
    let waypoints: [FlightPlanWaypoint]
    let activeWaypointIndex: Int
    let autoFocusOnAppear: Bool
    @Binding var selectedBubbleIndex: Int?
    @Binding var insertionIndex: Int
    @Binding var draftToken: String
    let onReorder: ([FlightPlanWaypoint]) -> Void
    let onDeleteAt: (Int) -> Void
    let onCommitTokens: ([String]) -> Void
    let onArrowUp: () -> Bool
    let onArrowDown: () -> Bool
    let onTabComplete: () -> Void
    let onReturnKey: () -> Bool
    let onEscapeKey: () -> Bool
    let onUndoRoute: () -> Void
    let onRedoRoute: () -> Void
    let onRejectNonAscii: () -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    func makeUIView(context: Context) -> PadRouteInputContainerView {
        let container = PadRouteInputContainerView()
        let coordinator = context.coordinator

        container.collectionView.dataSource = coordinator
        container.collectionView.delegate = coordinator
        container.collectionView.register(
            PadRouteChipCell.self,
            forCellWithReuseIdentifier: PadRouteChipCell.reuseId
        )

        let reorderPress = UILongPressGestureRecognizer(
            target: coordinator,
            action: #selector(Coordinator.handleChipReorderGesture(_:))
        )
        reorderPress.minimumPressDuration = 0.16
        reorderPress.allowableMovement = 12
        reorderPress.delegate = coordinator
        container.collectionView.addGestureRecognizer(reorderPress)

        container.textField.delegate = coordinator
        container.textField.onDeleteWhenEmpty = { [weak coordinator] in
            coordinator?.handleEmptyBackspace()
        }
        container.textField.onRejectNonAscii = { [weak coordinator] in
            coordinator?.parent.onRejectNonAscii()
        }
        container.textField.onTextEdited = { [weak coordinator] updated in
            coordinator?.parent.draftToken = updated
        }
        container.textField.onMoveArrowLeft = { [weak coordinator] in
            coordinator?.handleArrowLeft() ?? false
        }
        container.textField.onMoveArrowRight = { [weak coordinator] in
            coordinator?.handleArrowRight() ?? false
        }
        container.textField.onMoveArrowUp = { [weak coordinator] in
            coordinator?.parent.onArrowUp() ?? false
        }
        container.textField.onMoveArrowDown = { [weak coordinator] in
            coordinator?.parent.onArrowDown() ?? false
        }
        container.textField.onTabKey = { [weak coordinator] in
            coordinator?.parent.onTabComplete()
        }
        container.textField.onEscapeKey = { [weak coordinator, weak tf = container.textField] in
            if coordinator?.parent.onEscapeKey() == false {
                tf?.resignFirstResponder()
            }
        }
        container.textField.onUndoRoute = { [weak coordinator] in
            coordinator?.parent.onUndoRoute()
        }
        container.textField.onRedoRoute = { [weak coordinator] in
            coordinator?.parent.onRedoRoute()
        }

        container.measureGeometry = { [weak coordinator] width in
            coordinator?.computeGeometry(forWidth: width)
                ?? PadRouteInputGeometry(containerWidth: width, chipWidths: [], insertionIndex: 0, textWidth: 0)
        }

        let tapBg = UITapGestureRecognizer(
            target: coordinator,
            action: #selector(Coordinator.handleContainerTap(_:))
        )
        tapBg.cancelsTouchesInView = false
        container.addGestureRecognizer(tapBg)

        coordinator.containerView = container
        container.autoFocusOnAppear = autoFocusOnAppear
        let effIns = min(max(insertionIndex, 0), waypoints.count)
        coordinator.applyPlaceholder(isEmpty: waypoints.isEmpty, isAtEnd: effIns >= waypoints.count)
        return container
    }

    func updateUIView(_ container: PadRouteInputContainerView, context: Context) {
        let coordinator = context.coordinator
        container.autoFocusOnAppear = autoFocusOnAppear
        let chipsChanged = coordinator.cachedWaypoints != waypoints
            || coordinator.cachedActiveIndex != activeWaypointIndex
            || coordinator.cachedSelectedIndex != selectedBubbleIndex
        let insertionChanged = coordinator.cachedInsertionIndex != insertionIndex
        coordinator.parent = self
        coordinator.cachedInsertionIndex = insertionIndex
        let effIns = min(max(insertionIndex, 0), waypoints.count)
        coordinator.applyPlaceholder(isEmpty: waypoints.isEmpty, isAtEnd: effIns >= waypoints.count)

        if container.textField.text != draftToken {
            container.textField.text = draftToken
            let endPos = container.textField.endOfDocument
            container.textField.selectedTextRange = container.textField.textRange(from: endPos, to: endPos)
        }

        if chipsChanged && !coordinator.isDragging {
            coordinator.cachedWaypoints = waypoints
            coordinator.cachedActiveIndex = activeWaypointIndex
            coordinator.cachedSelectedIndex = selectedBubbleIndex
            container.setNeedsLayout()
            container.layoutIfNeeded()
            container.collectionView.reloadData()
        } else if insertionChanged && !coordinator.isDragging {
            container.setNeedsLayout()
            container.layoutIfNeeded()
        } else {
            container.setNeedsLayout()
        }
    }

    func sizeThatFits(
        _ proposal: ProposedViewSize,
        uiView: PadRouteInputContainerView,
        context: Context
    ) -> CGSize? {
        let proposedW = proposal.width ?? max(uiView.bounds.width, 460)
        let width = proposedW.isFinite && proposedW > 80 ? proposedW : 460
        let geom = context.coordinator.computeGeometry(
            forWidth: width,
            waypointsOverride: waypoints,
            activeIndexOverride: activeWaypointIndex,
            insertionIndexOverride: insertionIndex,
            draftOverride: draftToken
        )
        let clampedH = min(max(geom.totalHeight, 44), 148)
        return CGSize(width: width, height: clampedH)
    }

    @MainActor
    final class Coordinator: NSObject,
        UICollectionViewDataSource,
        UICollectionViewDelegate,
        UIGestureRecognizerDelegate,
        UITextFieldDelegate
    {
        var parent: PadRouteInputRepresentable
        weak var containerView: PadRouteInputContainerView?
        var cachedWaypoints: [FlightPlanWaypoint]
        var cachedActiveIndex: Int
        var cachedSelectedIndex: Int?
        var cachedInsertionIndex: Int

        var isDragging: Bool { activeDragIndex != nil }
        private var activeDragIndex: Int?
        private var dragStartIndex: Int?
        private var dragTouchOffset: CGPoint = .zero
        private var floatingDragPill: PadRouteChipPillView?
        private weak var disabledScrollView: UIScrollView?
        private var lastReorderAt: CFTimeInterval = 0

        var clampedInsertionIndex: Int {
            min(max(parent.insertionIndex, 0), cachedWaypoints.count)
        }

        init(parent: PadRouteInputRepresentable) {
            self.parent = parent
            self.cachedWaypoints = parent.waypoints
            self.cachedActiveIndex = parent.activeWaypointIndex
            self.cachedSelectedIndex = parent.selectedBubbleIndex
            self.cachedInsertionIndex = parent.insertionIndex
        }

        func computeGeometry(
            forWidth width: CGFloat,
            waypointsOverride: [FlightPlanWaypoint]? = nil,
            activeIndexOverride: Int? = nil,
            insertionIndexOverride: Int? = nil,
            draftOverride: String? = nil
        ) -> PadRouteInputGeometry {
            let items = waypointsOverride ?? cachedWaypoints
            let activeIdx = activeIndexOverride ?? cachedActiveIndex
            let rawIns = insertionIndexOverride ?? parent.insertionIndex
            let insIdx = min(max(rawIns, 0), items.count)
            let draft = draftOverride ?? parent.draftToken
            let chipWidths = items.enumerated().map { idx, wp in
                PadRouteChipCell.preferredWidth(for: wp, isActiveLeg: idx == activeIdx)
            }
            let textFont = UIFont.monospacedSystemFont(ofSize: 13.5, weight: .semibold)
            let textW = (draft as NSString).size(withAttributes: [.font: textFont]).width
            return PadRouteInputGeometry(
                containerWidth: width,
                chipWidths: chipWidths,
                insertionIndex: insIdx,
                textWidth: textW
            )
        }

        func applyPlaceholder(isEmpty: Bool, isAtEnd: Bool) {
            guard let tf = containerView?.textField else { return }
            guard isAtEnd else {
                tf.attributedPlaceholder = nil
                return
            }
            let placeholder = isEmpty
                ? "Enter route (e.g. KEWR SBJ@≥4000' 47N@2000')..."
                : "Add waypoint (or IDENT@ALT)..."
            tf.attributedPlaceholder = NSAttributedString(
                string: placeholder,
                attributes: [
                    .foregroundColor: PadTheme.uiDisabled,
                    .font: UIFont.systemFont(ofSize: 12.5, weight: .regular),
                ]
            )
        }

        @objc func handleContainerTap(_ gr: UITapGestureRecognizer) {
            guard let container = containerView else { return }
            let ptInCv = gr.location(in: container.collectionView)
            if container.collectionView.indexPathForItem(at: ptInCv) == nil {
                let frames = container.chipLayout.frames
                let targetSlot: Int
                if frames.isEmpty {
                    targetSlot = Int.max
                } else {
                    let sameRow = frames.enumerated().filter { _, f in
                        ptInCv.y >= f.minY - 6 && ptInCv.y <= f.maxY + 6
                    }
                    if let firstAfterOnRow = sameRow.first(where: { _, f in ptInCv.x < f.midX }) {
                        targetSlot = firstAfterOnRow.offset
                    } else if let lastOnRow = sameRow.last {
                        targetSlot = (lastOnRow.offset + 1 >= frames.count) ? Int.max : (lastOnRow.offset + 1)
                    } else if ptInCv.y < (frames.first?.minY ?? 0) {
                        targetSlot = 0
                    } else {
                        targetSlot = Int.max
                    }
                }
                parent.selectedBubbleIndex = nil
                parent.insertionIndex = targetSlot
                container.textField.becomeFirstResponder()
            }
        }

        // MARK: - `UICollectionViewDataSource` & `Delegate` (`0..<cachedWaypoints.count` chips ONLY)

        func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int {
            cachedWaypoints.count
        }

        func collectionView(
            _ collectionView: UICollectionView,
            cellForItemAt indexPath: IndexPath
        ) -> UICollectionViewCell {
            guard let cell = collectionView.dequeueReusableCell(
                withReuseIdentifier: PadRouteChipCell.reuseId,
                for: indexPath
            ) as? PadRouteChipCell,
                  indexPath.item < cachedWaypoints.count else {
                return UICollectionViewCell()
            }
            let wp = cachedWaypoints[indexPath.item]
            let idx = indexPath.item
            let clampedActive = cachedWaypoints.count >= 2
                ? min(max(cachedActiveIndex, 1), cachedWaypoints.count - 1)
                : max(cachedActiveIndex, 0)
            let isPast = cachedWaypoints.count >= 2 && idx + 1 < clampedActive && idx != cachedActiveIndex
            cell.configure(
                waypoint: wp,
                isActiveLeg: idx == cachedActiveIndex,
                isPastLeg: isPast,
                isSelected: idx == cachedSelectedIndex,
                isPlaceholder: idx == activeDragIndex,
                onRemove: { [weak self] in
                    guard let self, !self.isDragging else { return }
                    self.parent.onDeleteAt(idx)
                }
            )
            return cell
        }

        func collectionView(_ collectionView: UICollectionView, didSelectItemAt indexPath: IndexPath) {
            guard indexPath.item < cachedWaypoints.count else { return }
            if parent.selectedBubbleIndex == indexPath.item {
                parent.selectedBubbleIndex = nil
            } else {
                parent.selectedBubbleIndex = indexPath.item
            }
        }

        // MARK: - Strict ASCII `UITextFieldDelegate`

        func textField(
            _ textField: UITextField,
            shouldChangeCharactersIn range: NSRange,
            replacementString string: String
        ) -> Bool {
            let current = textField.text ?? ""
            guard let swiftRange = Range(range, in: current) else { return false }
            let proposed = current.replacingCharacters(in: swiftRange, with: string)

            guard let normalized = RouteAsciiInput.normalized(proposed) else {
                parent.onRejectNonAscii()
                return false
            }

            if normalized.contains(" ") {
                let endsWithSpace = normalized.hasSuffix(" ")
                let words = RouteAsciiInput.words(from: normalized)
                if endsWithSpace {
                    textField.text = ""
                    parent.draftToken = ""
                    if !words.isEmpty {
                        parent.onCommitTokens(words)
                    }
                } else if words.count >= 2 {
                    let committed = Array(words.dropLast())
                    let remainder = words.last ?? ""
                    textField.text = remainder
                    parent.draftToken = remainder
                    parent.onCommitTokens(committed)
                } else {
                    let trimmed = words.first ?? ""
                    textField.text = trimmed
                    parent.draftToken = trimmed
                }
                containerView?.setNeedsLayout()
                return false
            }

            let normInsert = RouteAsciiInput.normalized(string) ?? ""
            textField.text = normalized
            parent.draftToken = normalized
            let targetOffset = min(range.location + normInsert.utf16.count, normalized.utf16.count)
            if let pos = textField.position(from: textField.beginningOfDocument, offset: targetOffset) {
                textField.selectedTextRange = textField.textRange(from: pos, to: pos)
            }
            containerView?.setNeedsLayout()
            return false
        }

        func textFieldShouldReturn(_ textField: UITextField) -> Bool {
            if !parent.onReturnKey() {
                containerView?.didDismissInitialFocus = true
                textField.resignFirstResponder()
            }
            return false
        }

        func textFieldDidEndEditing(_ textField: UITextField) {
            if containerView?.window != nil {
                containerView?.didDismissInitialFocus = true
            }
        }

        func handleArrowLeft() -> Bool {
            if parent.selectedBubbleIndex != nil {
                parent.selectedBubbleIndex = nil
            }
            let textEmpty = (containerView?.textField.text ?? "").isEmpty
            guard textEmpty else {
                return false
            }
            let cur = clampedInsertionIndex
            if cur > 0 {
                parent.insertionIndex = cur - 1
            }
            return true
        }

        func handleArrowRight() -> Bool {
            if parent.selectedBubbleIndex != nil {
                parent.selectedBubbleIndex = nil
            }
            let textEmpty = (containerView?.textField.text ?? "").isEmpty
            guard textEmpty else {
                return false
            }
            let cur = clampedInsertionIndex
            if cur < cachedWaypoints.count {
                let next = cur + 1
                parent.insertionIndex = (next >= cachedWaypoints.count) ? Int.max : next
            }
            return true
        }

        func handleEmptyBackspace() {
            if let sel = parent.selectedBubbleIndex, sel >= 0, sel < cachedWaypoints.count {
                parent.onDeleteAt(sel)
                return
            }
            let cur = clampedInsertionIndex
            if cur > 0, cur - 1 < cachedWaypoints.count {
                parent.onDeleteAt(cur - 1)
            }
        }

        // MARK: - Shadowless Apple-HIG Direct-Manipulation Reordering

        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            guard let container = containerView else { return false }
            let pt = touch.location(in: container.collectionView)
            guard let indexPath = container.collectionView.indexPathForItem(at: pt),
                  let cell = container.collectionView.cellForItem(at: indexPath) as? PadRouteChipCell else {
                return false
            }
            let ptInCell = touch.location(in: cell)
            return !cell.isPointInRemoveButton(ptInCell)
        }

        func gestureRecognizer(
            _ gestureRecognizer: UIGestureRecognizer,
            shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
        ) -> Bool {
            !isDragging
        }

        @objc func handleChipReorderGesture(_ gr: UILongPressGestureRecognizer) {
            guard let container = containerView else { return }
            let loc = gr.location(in: container.collectionView)

            switch gr.state {
            case .began:
                guard let indexPath = container.collectionView.indexPathForItem(at: loc),
                      indexPath.item < cachedWaypoints.count,
                      let cellFrame = container.chipLayout.frames[safe: indexPath.item] else {
                    return
                }
                beginChipDrag(at: indexPath.item, cellFrame: cellFrame, touchPoint: loc, container: container)

            case .changed:
                updateChipDrag(touchPoint: loc, container: container)

            case .ended, .cancelled, .failed:
                endChipDrag(container: container)

            default:
                break
            }
        }

        private func beginChipDrag(
            at index: Int,
            cellFrame: CGRect,
            touchPoint: CGPoint,
            container: PadRouteInputContainerView
        ) {
            activeDragIndex = index
            dragStartIndex = index
            dragTouchOffset = CGPoint(x: touchPoint.x - cellFrame.midX, y: touchPoint.y - cellFrame.midY)
            lastReorderAt = CACurrentMediaTime()

            if let scroll = enclosingScrollView(from: container) {
                scroll.isScrollEnabled = false
                disabledScrollView = scroll
            }
            container.clipsToBounds = false

            let wp = cachedWaypoints[index]
            let clampedActive = cachedWaypoints.count >= 2
                ? min(max(cachedActiveIndex, 1), cachedWaypoints.count - 1)
                : max(cachedActiveIndex, 0)
            let isPast = cachedWaypoints.count >= 2 && index + 1 < clampedActive && index != cachedActiveIndex

            let pill = PadRouteChipPillView(frame: cellFrame)
            pill.apply(
                waypoint: wp,
                isActiveLeg: index == cachedActiveIndex,
                isPastLeg: isPast,
                isSelected: true,
                isDraggingLifted: true
            )
            // Zero drop shadow per Apple/avionics clarity requirement.
            pill.layer.shadowOpacity = 0
            pill.layer.shadowRadius = 0
            pill.layer.shadowColor = nil
            pill.layer.shadowOffset = .zero
            container.addSubview(pill)
            floatingDragPill = pill

            if let cell = container.collectionView.cellForItem(at: IndexPath(item: index, section: 0)) as? PadRouteChipCell {
                cell.setPlaceholderVisible(true)
            }

            UIImpactFeedbackGenerator(style: .light).impactOccurred()
            UIView.animate(
                withDuration: 0.20,
                delay: 0,
                usingSpringWithDamping: 0.84,
                initialSpringVelocity: 0.2,
                options: [.beginFromCurrentState, .allowUserInteraction]
            ) {
                pill.transform = CGAffineTransform(scaleX: 1.045, y: 1.045)
            }
        }

        private func updateChipDrag(touchPoint: CGPoint, container: PadRouteInputContainerView) {
            guard let currentIdx = activeDragIndex, let pill = floatingDragPill else { return }
            let targetCenter = CGPoint(
                x: touchPoint.x - dragTouchOffset.x,
                y: touchPoint.y - dragTouchOffset.y
            )
            pill.center = targetCenter

            let now = CACurrentMediaTime()
            guard now - lastReorderAt > 0.06 else { return }

            guard let targetIdx = targetSlotIndex(for: targetCenter, currentIndex: currentIdx, frames: container.chipLayout.frames),
                  targetIdx != currentIdx else {
                return
            }

            lastReorderAt = now
            var updated = cachedWaypoints
            let moved = updated.remove(at: currentIdx)
            updated.insert(moved, at: targetIdx)
            cachedWaypoints = updated
            activeDragIndex = targetIdx
            if let sel = cachedSelectedIndex {
                if sel == currentIdx {
                    cachedSelectedIndex = targetIdx
                } else if currentIdx < sel && sel <= targetIdx {
                    cachedSelectedIndex = sel - 1
                } else if targetIdx <= sel && sel < currentIdx {
                    cachedSelectedIndex = sel + 1
                }
            }

            let geom = computeGeometry(forWidth: container.bounds.width, waypointsOverride: updated)
            container.chipLayout.frames = geom.chipFrames
            container.chipLayout.contentSize = container.bounds.size

            UISelectionFeedbackGenerator().selectionChanged()
            UIView.animate(
                withDuration: 0.28,
                delay: 0,
                usingSpringWithDamping: 0.84,
                initialSpringVelocity: 0.25,
                options: [.beginFromCurrentState, .allowUserInteraction]
            ) {
                container.collectionView.performBatchUpdates {
                    container.collectionView.moveItem(
                        at: IndexPath(item: currentIdx, section: 0),
                        to: IndexPath(item: targetIdx, section: 0)
                    )
                }
                container.textField.frame = geom.fieldFrame
            }
        }

        private func endChipDrag(container: PadRouteInputContainerView) {
            disabledScrollView?.isScrollEnabled = true
            disabledScrollView = nil

            guard let finalIdx = activeDragIndex else {
                floatingDragPill?.removeFromSuperview()
                floatingDragPill = nil
                container.clipsToBounds = true
                return
            }
            let startIdx = dragStartIndex ?? finalIdx
            let finalFrame = container.chipLayout.frames[safe: finalIdx]
            let finalWaypoints = cachedWaypoints
            let pill = floatingDragPill

            let finishSettle = { [weak self, weak container, weak pill] in
                pill?.removeFromSuperview()
                guard let self, let container else { return }
                self.floatingDragPill = nil
                self.activeDragIndex = nil
                self.dragStartIndex = nil
                container.clipsToBounds = true
                if let cell = container.collectionView.cellForItem(at: IndexPath(item: finalIdx, section: 0)) as? PadRouteChipCell {
                    cell.setPlaceholderVisible(false)
                }
                if finalIdx != startIdx {
                    UIImpactFeedbackGenerator(style: .soft).impactOccurred()
                    self.parent.onReorder(finalWaypoints)
                } else {
                    container.collectionView.reloadData()
                }
            }

            if let pill, let targetFrame = finalFrame {
                UIView.animate(
                    withDuration: 0.22,
                    delay: 0,
                    usingSpringWithDamping: 0.88,
                    initialSpringVelocity: 0.15,
                    options: [.beginFromCurrentState, .allowUserInteraction]
                ) {
                    pill.transform = .identity
                    pill.frame = targetFrame
                } completion: { _ in
                    finishSettle()
                }
            } else {
                finishSettle()
            }
        }

        private func targetSlotIndex(
            for point: CGPoint,
            currentIndex: Int,
            frames: [CGRect]
        ) -> Int? {
            guard !frames.isEmpty else { return nil }
            let sameRow = frames.enumerated().filter { _, f in
                point.y >= f.minY - 8 && point.y <= f.maxY + 8
            }
            if !sameRow.isEmpty {
                var bestIdx = currentIndex
                var bestDist = CGFloat.greatestFiniteMagnitude
                for (idx, f) in sameRow {
                    let threshold: CGFloat = (idx == currentIndex) ? 0 : 8
                    let d = abs(point.x - f.midX) + threshold
                    if d < bestDist {
                        bestDist = d
                        bestIdx = idx
                    }
                }
                return bestIdx
            }
            // Cross-row fallback: pick closest frame center vertically then horizontally.
            var closestIdx = currentIndex
            var closestDist = CGFloat.greatestFiniteMagnitude
            for (idx, f) in frames.enumerated() {
                let dy = abs(point.y - f.midY)
                let dx = abs(point.x - f.midX)
                let dist = dy * 2.2 + dx
                if dist < closestDist {
                    closestDist = dist
                    closestIdx = idx
                }
            }
            return closestIdx
        }

        private func enclosingScrollView(from view: UIView) -> UIScrollView? {
            var cursor = view.superview
            while let current = cursor {
                if let scroll = current as? UIScrollView, !(scroll is UICollectionView) {
                    return scroll
                }
                cursor = current.superview
            }
            return nil
        }
    }
}

private final class PadRouteChipPillView: UIView {
    private let activeIcon = UIImageView()
    private let identLabel = UILabel()
    private let removeButton = UIButton(type: .system)
    var onRemoveTap: (() -> Void)?

    override init(frame: CGRect) {
        super.init(frame: frame)
        clipsToBounds = true
        layer.cornerRadius = 15
        layer.cornerCurve = .continuous
        layer.borderWidth = 1
        layer.shadowOpacity = 0
        layer.shadowRadius = 0
        layer.shadowColor = nil

        activeIcon.image = UIImage(systemName: "arrowtriangle.right.fill")
        activeIcon.contentMode = .scaleAspectFit
        activeIcon.translatesAutoresizingMaskIntoConstraints = false

        identLabel.font = UIFont.monospacedSystemFont(ofSize: 13, weight: .bold)
        identLabel.translatesAutoresizingMaskIntoConstraints = false

        let xCfg = UIImage.SymbolConfiguration(pointSize: 9.5, weight: .bold)
        removeButton.setImage(UIImage(systemName: "xmark", withConfiguration: xCfg), for: .normal)
        removeButton.translatesAutoresizingMaskIntoConstraints = false
        removeButton.addTarget(self, action: #selector(handleRemove), for: .touchUpInside)

        let stack = UIStackView(arrangedSubviews: [activeIcon, identLabel, removeButton])
        stack.axis = .horizontal
        stack.alignment = .center
        stack.spacing = 4
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)

        NSLayoutConstraint.activate([
            activeIcon.widthAnchor.constraint(equalToConstant: 8.5),
            activeIcon.heightAnchor.constraint(equalToConstant: 8.5),
            removeButton.widthAnchor.constraint(equalToConstant: 16),
            removeButton.heightAnchor.constraint(equalToConstant: 20),
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
            stack.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        return nil
    }

    func isPointInRemoveButton(_ ptInView: CGPoint) -> Bool {
        let expanded = removeButton.frame.insetBy(dx: -6, dy: -6)
        return expanded.contains(ptInView)
    }

    func apply(
        waypoint: FlightPlanWaypoint,
        isActiveLeg: Bool,
        isPastLeg: Bool,
        isSelected: Bool,
        isDraggingLifted: Bool = false
    ) {
        activeIcon.isHidden = !isActiveLeg

        let bgColor: UIColor
        let borderColor: UIColor
        let borderWidth: CGFloat
        let primaryTextColor: UIColor
        let altColor: UIColor
        let removeColor: UIColor

        if isActiveLeg {
            bgColor = UIColor(red: 0.36, green: 0.09, blue: 0.38, alpha: 1.0)
            borderColor = isSelected ? PadFplPalette.uiPlannedRoute : PadFplPalette.uiActiveLeg
            borderWidth = isSelected ? 2.0 : 1.5
            primaryTextColor = .white
            altColor = UIColor(red: 1.0, green: 0.72, blue: 1.0, alpha: 1.0)
            removeColor = UIColor.white.withAlphaComponent(0.85)
            activeIcon.tintColor = UIColor(red: 1.0, green: 0.48, blue: 1.0, alpha: 1.0)
        } else if isPastLeg {
            bgColor = UIColor(red: 0.09, green: 0.10, blue: 0.13, alpha: 1.0)
            borderColor = isSelected ? PadFplPalette.uiPlannedRoute : UIColor(red: 0.21, green: 0.24, blue: 0.29, alpha: 1.0)
            borderWidth = isSelected ? 1.75 : 1.0
            primaryTextColor = UIColor(red: 0.56, green: 0.61, blue: 0.67, alpha: 1.0)
            altColor = UIColor(red: 0.50, green: 0.55, blue: 0.61, alpha: 1.0)
            removeColor = UIColor(red: 0.50, green: 0.55, blue: 0.61, alpha: 1.0)
        } else {
            let isNavaid = waypoint.kind == .vor || waypoint.kind == .ndb
            if isSelected || isDraggingLifted {
                bgColor = UIColor(red: 0.07, green: 0.17, blue: 0.21, alpha: 1.0)
                borderColor = PadFplPalette.uiPlannedRoute
                borderWidth = isDraggingLifted ? 2.0 : 1.75
                primaryTextColor = .white
                altColor = PadFplPalette.uiConfirmed
                removeColor = UIColor.white.withAlphaComponent(0.85)
            } else if isNavaid {
                bgColor = UIColor(red: 0.12, green: 0.18, blue: 0.23, alpha: 1.0)
                borderColor = UIColor(red: 0.24, green: 0.44, blue: 0.54, alpha: 1.0)
                borderWidth = 1.0
                primaryTextColor = UIColor(red: 0.85, green: 0.95, blue: 1.0, alpha: 1.0)
                altColor = PadFplPalette.uiConfirmed
                removeColor = UIColor(red: 0.68, green: 0.78, blue: 0.84, alpha: 1.0)
            } else {
                bgColor = PadTheme.uiControl
                borderColor = UIColor(red: 0.26, green: 0.30, blue: 0.36, alpha: 1.0)
                borderWidth = 1.0
                primaryTextColor = PadTheme.uiValue
                altColor = PadFplPalette.uiConfirmed
                removeColor = PadTheme.uiLabel
            }
        }

        backgroundColor = bgColor
        layer.borderColor = borderColor.cgColor
        layer.borderWidth = borderWidth
        removeButton.tintColor = removeColor

        let identPrefix = (waypoint.turnType == .flyOver) ? "◎\(waypoint.ident)" : waypoint.ident
        let altSuffix = waypoint.altitudeConstraint.capsuleSuffix
        if altSuffix.isEmpty {
            identLabel.attributedText = nil
            identLabel.text = identPrefix
            identLabel.textColor = primaryTextColor
        } else {
            let attr = NSMutableAttributedString(
                string: identPrefix,
                attributes: [
                    .font: UIFont.monospacedSystemFont(ofSize: 13, weight: .bold),
                    .foregroundColor: primaryTextColor,
                ]
            )
            attr.append(
                NSAttributedString(
                    string: altSuffix,
                    attributes: [
                        .font: UIFont.monospacedSystemFont(ofSize: 11.5, weight: .bold),
                        .foregroundColor: altColor,
                    ]
                )
            )
            identLabel.attributedText = attr
        }
    }

    @objc private func handleRemove() {
        onRemoveTap?()
    }
}

/// FAA Quiet-Dark-Cockpit route capsule (`[▸] IDENT [×]`) with zero UIKit selection/drag shadows.
private final class PadRouteChipCell: UICollectionViewCell {
    static let reuseId = "PadRouteChipCell"

    private let pillView = PadRouteChipPillView()
    private let placeholderSlot = UIView()

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        backgroundView = nil
        selectedBackgroundView = UIView()
        selectedBackgroundView?.backgroundColor = .clear
        backgroundConfiguration = .clear()
        layer.shadowOpacity = 0
        contentView.backgroundColor = .clear
        contentView.clipsToBounds = true

        placeholderSlot.isHidden = true
        placeholderSlot.backgroundColor = UIColor(red: 0.11, green: 0.13, blue: 0.16, alpha: 0.85)
        placeholderSlot.layer.cornerRadius = 15
        placeholderSlot.layer.cornerCurve = .continuous
        placeholderSlot.layer.borderWidth = 1.2
        placeholderSlot.layer.borderColor = PadFplPalette.uiPlannedRoute.withAlphaComponent(0.45).cgColor
        placeholderSlot.translatesAutoresizingMaskIntoConstraints = false

        pillView.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(placeholderSlot)
        contentView.addSubview(pillView)

        NSLayoutConstraint.activate([
            placeholderSlot.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            placeholderSlot.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
            placeholderSlot.topAnchor.constraint(equalTo: contentView.topAnchor),
            placeholderSlot.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
            pillView.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            pillView.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
            pillView.topAnchor.constraint(equalTo: contentView.topAnchor),
            pillView.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        return nil
    }

    func isPointInRemoveButton(_ ptInCell: CGPoint) -> Bool {
        pillView.isPointInRemoveButton(ptInCell)
    }

    func setPlaceholderVisible(_ show: Bool) {
        pillView.isHidden = show
        placeholderSlot.isHidden = !show
    }

    func configure(
        waypoint: FlightPlanWaypoint,
        isActiveLeg: Bool,
        isPastLeg: Bool,
        isSelected: Bool,
        isPlaceholder: Bool,
        onRemove: @escaping () -> Void
    ) {
        pillView.onRemoveTap = onRemove
        pillView.apply(
            waypoint: waypoint,
            isActiveLeg: isActiveLeg,
            isPastLeg: isPastLeg,
            isSelected: isSelected
        )
        setPlaceholderVisible(isPlaceholder)
    }

    static func preferredWidth(for waypoint: FlightPlanWaypoint, isActiveLeg: Bool) -> CGSize.WidthValue {
        let identPrefix = (waypoint.turnType == .flyOver) ? "◎\(waypoint.ident)" : waypoint.ident
        let identFont = UIFont.monospacedSystemFont(ofSize: 13, weight: .bold)
        let identW = (identPrefix as NSString).size(withAttributes: [.font: identFont]).width
        let altSuffix = waypoint.altitudeConstraint.capsuleSuffix
        let altW: CGFloat = altSuffix.isEmpty
            ? 0
            : (altSuffix as NSString).size(withAttributes: [
                .font: UIFont.monospacedSystemFont(ofSize: 11.5, weight: .bold),
            ]).width
        let activeW: CGFloat = isActiveLeg ? 12.5 : 0
        return max(ceil(10 + activeW + identW + altW + 4 + 16 + 6), 58)
    }
}

private extension Array {
    subscript(safe index: Int) -> Element? {
        indices.contains(index) ? self[index] : nil
    }
}

private extension CGSize {
    typealias WidthValue = CGFloat
}

/// `UITextField` subclass intercepting Backspace on empty input and enforcing ASCII (`Pilotage` `RouteInputField`).
final class PadAsciiBackspaceTextField: UITextField {
    var onDeleteWhenEmpty: (() -> Void)?
    var onRejectNonAscii: (() -> Void)?
    var onTextEdited: ((String) -> Void)?
    var onMoveArrowLeft: (() -> Bool)?
    var onMoveArrowRight: (() -> Bool)?
    var onMoveArrowUp: (() -> Bool)?
    var onMoveArrowDown: (() -> Bool)?
    var onTabKey: (() -> Void)?
    var onEscapeKey: (() -> Void)?
    var onUndoRoute: (() -> Void)?
    var onRedoRoute: (() -> Void)?

    override var keyCommands: [UIKeyCommand]? {
        var cmds: [UIKeyCommand] = [
            (UIKeyCommand.inputLeftArrow, UIKeyModifierFlags(), #selector(handleLeftArrowKey)),
            (UIKeyCommand.inputRightArrow, UIKeyModifierFlags(), #selector(handleRightArrowKey)),
            (UIKeyCommand.inputUpArrow, UIKeyModifierFlags(), #selector(handleUpArrowKey)),
            (UIKeyCommand.inputDownArrow, UIKeyModifierFlags(), #selector(handleDownArrowKey)),
            ("\t", UIKeyModifierFlags(), #selector(handleTabKey)),
            (UIKeyCommand.inputEscape, UIKeyModifierFlags(), #selector(handleEscapeKey)),
            ("z", .control, #selector(handleUndoKey)),
            ("z", .command, #selector(handleUndoKey)),
            ("z", [.control, .shift], #selector(handleRedoKey)),
            ("z", [.command, .shift], #selector(handleRedoKey)),
            ("y", .control, #selector(handleRedoKey)),
        ].map { input, mods, action in
            let cmd = UIKeyCommand(input: input, modifierFlags: mods, action: action)
            cmd.wantsPriorityOverSystemBehavior = true
            return cmd
        }
        return cmds
    }

    @objc private func handleUndoKey() {
        if (text ?? "").isEmpty {
            onUndoRoute?()
        } else {
            undoManager?.undo()
        }
    }

    @objc private func handleRedoKey() {
        if (text ?? "").isEmpty {
            onRedoRoute?()
        } else {
            undoManager?.redo()
        }
    }

    @objc private func handleLeftArrowKey() {
        if !(onMoveArrowLeft?() ?? false) {
            moveCaret(by: -1)
        }
    }

    @objc private func handleRightArrowKey() {
        if !(onMoveArrowRight?() ?? false) {
            moveCaret(by: 1)
        }
    }

    @objc private func handleUpArrowKey() {
        if !(onMoveArrowUp?() ?? false) {
            let start = beginningOfDocument
            selectedTextRange = textRange(from: start, to: start)
        }
    }

    @objc private func handleDownArrowKey() {
        if !(onMoveArrowDown?() ?? false) {
            let end = endOfDocument
            selectedTextRange = textRange(from: end, to: end)
        }
    }

    @objc private func handleTabKey() {
        onTabKey?()
    }

    @objc private func handleEscapeKey() {
        onEscapeKey?()
    }

    private func moveCaret(by delta: Int) {
        guard let range = selectedTextRange else {
            let anchor = (delta < 0) ? beginningOfDocument : endOfDocument
            selectedTextRange = textRange(from: anchor, to: anchor)
            return
        }
        if !range.isEmpty {
            let collapsed = (delta < 0) ? range.start : range.end
            selectedTextRange = textRange(from: collapsed, to: collapsed)
            return
        }
        if let next = position(from: range.start, offset: delta) {
            selectedTextRange = textRange(from: next, to: next)
        } else if delta < 0 {
            let start = beginningOfDocument
            selectedTextRange = textRange(from: start, to: start)
        } else {
            let end = endOfDocument
            selectedTextRange = textRange(from: end, to: end)
        }
    }

    override func deleteBackward() {
        let wasEmpty = (text ?? "").isEmpty
        super.deleteBackward()
        if wasEmpty {
            onDeleteWhenEmpty?()
        } else {
            onTextEdited?(text ?? "")
        }
    }

    override func insertText(_ inserted: String) {
        if inserted == "\n" {
            _ = delegate?.textFieldShouldReturn?(self)
            return
        }
        if inserted == "\t" {
            onTabKey?()
            return
        }
        guard RouteAsciiInput.normalized(inserted) != nil else {
            onRejectNonAscii?()
            return
        }
        super.insertText(inserted)
    }
}
