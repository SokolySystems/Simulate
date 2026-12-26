import AuthgateKit
import FlightDeckAuth
import IndicateAppleDisplay
import SwiftUI
import FlightDeckKit

/// Main iPadOS viewport uniting the full-screen 3D globe/chart canvas, dead-center transparent
/// conformal HUD (`FPV` boresight only), icon-only top-left Layers button, top-right `Map | SVS`
/// controls, and bottom EFB `FPL` + `Sokoly` GCS command bar.
struct PadCockpitView: View {
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var svsSubMode: SvsSubMode
    @Binding var svsLookOffset: SvsLookOffset
    @Binding var followMode: MapFollowMode
    @Binding var northLocked: Bool
    @Binding var layers: PadLayerConfiguration
    @Binding var orbit: OrbitCameraState
    @Binding var showHudOverlay: Bool
    @Binding var isLayersPanelExpanded: Bool
    @Binding var layersSubmenu: LayersSubmenuPage?
    @Binding var isFplSheetPresented: Bool
    @Binding var isReceiverSheetPresented: Bool
    @Binding var isDownloadsSheetPresented: Bool
    @Binding var presentedPlateRequest: PresentedPlateRequest?
    @Binding var mapHoldSelection: MapHoldSelection?
    @Binding var inspectedWaypoint: NavigationPoint?
    @Binding var bannerText: String?
    var fplInitialQuery: String = ""
    @Binding var fplInitialTab: PadPlanTab

    @State private var effectiveZoom: Double = 1.55
    @State private var isSvsGlanceHudActive: Bool = false
    @State private var hudGlanceFadeOpacity: Double = 1.0
    @State private var preferredFollowOrientation: MapFollowMode = .northUp
    @State private var legInsertSelection: LegInsertSelection?
    @State private var pinnedLegDropPreview: PadRubberBandPreview?
    @State private var routeLegDragHud: RouteLegDragHudState?
    @State private var isMapSearchExpanded: Bool = false
    @State private var inspectedAirspace: InspectedAirspace?
    @State private var selectedHoldAirspaceId: String?
    @State private var highlightedAirspace: InspectedAirspace?
    @State private var keepAirspaceHighlightOnDismiss: Bool = false
    /// Non-reactive live canvas size box so resize never invalidates `PadCockpitView.body` per pixel.
    @State private var viewportSizeBox = PadViewportSizeBox()
    @State private var planSheetHeight: PresentationDetent = .padPlanShort
    /// Quantized responsive layout context injected into HUD chrome and floating panels.
    @State private var layoutContext = PadLayoutContext()
    @State private var dockHeight = PadMetrics.buttonSize
    @State private var inspectedHotspot: (icao: String, label: String, csText: String)?
    @State private var dismissedGaps: PadChartDataGaps?
    @State private var isBriefingPanelOpen = false
    @State private var briefingFocusGroupId: String?
    @State private var briefingClock = Date()
    @State private var mapFlyRequest: MapFlyRequest?
    @State private var briefingPdfRequest: BriefingPdfRequest?
    @State private var isBriefingAssistantOpen = false
    @State private var isBriefingStopDetailOpen = false
    @State private var isAccountSheetPresented = false
    @State private var pendingVfrClosePrompt: PendingVfrClosePrompt?
    @State private var signInOffer: PadSignInOffer?
    /// The offer comes once. After that, the account button is the way to sign in.
    @AppStorage("sokoly.efb.hasDeclinedSignIn") private var hasDeclinedSignIn = false
    @State private var hasCheckedLaunchSignIn = false
    @State private var launchAuthCoordinator = PadPasskeyAuthCoordinator()
    @State private var liveMapOrientation = PadLiveMapOrientation()
    @State private var pointTools = PadPointTools()

    /// Conformal HUD is strictly a 1st-person cockpit (`SVS -> FPV`) boresight instrument;
    /// exiting `SVS` or switching to `Chase` never leaves HUD symbology over the map.
    private var isConformalHudVisible: Bool {
        primaryMode == .svs && svsSubMode == .fpv && showHudOverlay
    }

    /// Hide the collapsed bottom dock whenever an editor/receiver/downloads/plate modal sheet is presented (`Pilotage` pattern)
    /// so the planner sheet and bottom controls never overlap.
    private var isModalSheetPresented: Bool {
        isFplSheetPresented || isReceiverSheetPresented || isDownloadsSheetPresented
            || isAccountSheetPresented || signInOffer != nil
            || presentedPlateRequest != nil || inspectedWaypoint != nil || inspectedAirspace != nil
            || (isLayersPanelExpanded && layoutContext.isCompact)
            || (isBriefingPanelOpen && layoutContext.isCompact)
    }

    private var compactLayersSheetBinding: Binding<Bool> {
        Binding(
            get: { isLayersPanelExpanded && layoutContext.isCompact },
            set: { presented in
                if !presented {
                    isLayersPanelExpanded = false
                    layersSubmenu = nil
                }
            }
        )
    }

    private var compactBriefingSheetBinding: Binding<Bool> {
        Binding(
            get: {
                isBriefingPanelOpen
                    && layoutContext.isCompact
                    && briefingSummary != nil
                    && briefingSummary?.state != .fetching
            },
            set: { presented in
                if !presented {
                    controller.selectBriefingItem(nil)
                    isBriefingPanelOpen = false
                }
            }
        )
    }

    private var isBriefingTourKeyboardActive: Bool {
        controller.isBriefingTourExpanded
            && primaryMode == .map
            && controller.primaryBody == .earth
            && controller.activeBriefingTour != nil
            && !isMapSearchExpanded
            && !isModalSheetPresented
            && !isBriefingAssistantOpen
            && !isBriefingStopDetailOpen
            && briefingPdfRequest == nil
            && mapHoldSelection == nil
            && legInsertSelection == nil
    }

    /// Charts and data that enabled layers need but that are out of date or not downloaded.
    /// Gone after "not now" until something else is missing.
    private var shownChartDataGaps: PadChartDataGaps? {
        chartDataGaps == dismissedGaps || isSidePanelOpen ? nil : chartDataGaps
    }

    /// The briefing beside the map. In a narrow window it is a sheet instead.
    private var isSidePanelOpen: Bool {
        isBriefingPanelOpen && !layoutContext.isCompact && briefingSummary.map { $0.state != .fetching } == true
    }

    private var chartDataGaps: PadChartDataGaps? {
        guard controller.primaryBody == .earth else { return nil }
        let store = controller.dataPackStore
        var expiredItems: [String] = []
        var missingItems: [String] = []

        switch layers.aeroChart {
        case .none:
            break
        case .usVfr:
            switch store.usVfrChartStatus() {
            case .valid:
                break
            case .expired:
                expiredItems.append("VFR charts")
            case .notYetEffective, .notDownloaded:
                missingItems.append("VFR charts")
            }
        case .ifrLow:
            let lowVal = store.validity(for: .faaIfrLow)
            if lowVal.isExpiredInvalid {
                expiredItems.append("IFR low charts")
            } else if !lowVal.isValidForUse {
                missingItems.append("IFR low charts")
            }
        case .ifrHigh:
            let highVal = store.validity(for: .faaIfrHigh)
            if highVal.isExpiredInvalid {
                expiredItems.append("IFR high charts")
            } else if !highVal.isValidForUse {
                missingItems.append("IFR high charts")
            }
        }

        if layers.airspace3D {
            let airVal = store.validity(for: .faaNasrAirspace)
            if airVal.isExpiredInvalid {
                expiredItems.append("Airspace")
            } else if !airVal.isValidForUse {
                missingItems.append("Airspace")
            }
        }

        if layers.aeroNavOverlay {
            let wptVal = store.validity(for: .faaNasrWaypoints)
            if wptVal.isExpiredInvalid {
                expiredItems.append("Navigation data")
            }
        }

        if layers.airportSurface && layers.airportRunways {
            let surfVal = store.validity(for: .faaAirportSurface)
            if surfVal.isExpiredInvalid {
                expiredItems.append("Airport diagrams")
            }
        }

        return expiredItems.isEmpty && missingItems.isEmpty
            ? nil : PadChartDataGaps(expired: expiredItems, missing: missingItems)
    }

    var body: some View {
        withModalSheets(cockpitWithEvents)
            .environment(\.padLayoutContext, layoutContext)
            .environment(\.padDockHeight, dockHeight)
            .environment(pointTools)
            .onChange(of: pointTools.crossing) { _, crossing in
                if crossing == nil { controller.endCrossingPreview() } else { clearMapForCrossing() }
            }
            .onChange(of: primaryMode) { _, mode in
                if mode != .map { pointTools.endCrossing() }
            }
            .onChange(of: controller.primaryBody) { _, _ in pointTools.endCrossing() }
            .onChange(of: controller.graphicTfrRevision) { _, _ in refreshGraphicTfrSelection() }
    }

    @ViewBuilder
    private var coreCockpitBase: some View {
        ZStack {
            // Full-screen (`ignoresSafeArea`) container shared identically by `MaplibreMetalView`
            // and `TransparentHudOverlay` so HUD boresight (`Layout.centre`) is at exact (50%, 50%).
            GeometryReader { fullGeo in
                ZStack {
                    MaplibreMetalView(
                        controller: controller,
                        primaryMode: $primaryMode,
                        svsSubMode: $svsSubMode,
                        svsLookOffset: $svsLookOffset,
                        followMode: $followMode,
                        northLocked: $northLocked,
                        layers: $layers,
                        orbit: $orbit,
                        liveOrientation: liveMapOrientation,
                        showHudOverlay: $showHudOverlay,
                        effectiveZoom: $effectiveZoom,
                        isSvsGlanceHudActive: $isSvsGlanceHudActive,
                        onCanvasInteraction: {
                            if inspectedHotspot != nil {
                                inspectedHotspot = nil
                            }
                            if legInsertSelection != nil {
                                legInsertSelection = nil
                                pinnedLegDropPreview = nil
                            }
                            if isMapSearchExpanded {
                                withAnimation(.spring(response: 0.25, dampingFraction: 0.88)) {
                                    isMapSearchExpanded = false
                                }
                            }
                            if isLayersPanelExpanded {
                                withAnimation(.easeOut(duration: 0.16)) {
                                    isLayersPanelExpanded = false
                                    layersSubmenu = nil
                                }
                            }
                        },
                        onTapBlankMap: {
                            if inspectedHotspot != nil {
                                inspectedHotspot = nil
                            }
                            if mapHoldSelection != nil {
                                mapHoldSelection = nil
                            }
                            if legInsertSelection != nil {
                                legInsertSelection = nil
                                pinnedLegDropPreview = nil
                            }
                            if inspectedAirspace != nil {
                                inspectedAirspace = nil
                            }
                            if inspectedWaypoint != nil {
                                inspectedWaypoint = nil
                            }
                            selectedHoldAirspaceId = nil
                            keepAirspaceHighlightOnDismiss = false
                            if highlightedAirspace != nil {
                                highlightedAirspace = nil
                            }
                            if isMapSearchExpanded {
                                withAnimation(.spring(response: 0.25, dampingFraction: 0.88)) {
                                    isMapSearchExpanded = false
                                }
                            }
                            if isLayersPanelExpanded {
                                withAnimation(.easeOut(duration: 0.16)) {
                                    isLayersPanelExpanded = false
                                    layersSubmenu = nil
                                }
                            }
                        },
                        onMapLongPress: { loc, lat, lon, elev in
                            legInsertSelection = nil
                            pinnedLegDropPreview = nil
                            isMapSearchExpanded = false
                            let held = controller.makeHeldCoordinatePoint(
                                latitudeDeg: lat,
                                longitudeDeg: lon,
                                groundElevationMeters: elev
                            )
                            let nearby = controller.nearbyNavigationCandidates(
                                latitudeDeg: lat,
                                longitudeDeg: lon
                            )
                            let airspaces = controller.airspacesAtPoint(latitudeDeg: lat, longitudeDeg: lon)
                            let hazards = activeBriefingHazardsNear(latitudeDeg: lat, longitudeDeg: lon)
                            withAnimation(.easeOut(duration: 0.14)) {
                                isLayersPanelExpanded = false
                                layersSubmenu = nil
                                mapHoldSelection = MapHoldSelection(
                                    screenPoint: loc,
                                    latitudeDeg: lat,
                                    longitudeDeg: lon,
                                    groundElevationMeters: elev,
                                    heldPoint: held,
                                    candidates: nearby,
                                    airspaces: airspaces,
                                    activeHazards: hazards
                                )
                            }
                        },
                        pinnedLegDropPreview: pinnedLegDropPreview,
                        onRouteLegDragChanged: { hud in
                            routeLegDragHud = hud
                        },
                        onRouteLegDrop: { legIdx, loc, lat, lon, elev in
                            let wps = controller.flightPlanWaypoints
                            guard legIdx >= 0, legIdx + 1 < wps.count else { return }
                            let fromWp = wps[legIdx]
                            let toWp = wps[legIdx + 1]
                            let held = controller.makeHeldCoordinatePoint(
                                latitudeDeg: lat,
                                longitudeDeg: lon,
                                groundElevationMeters: elev
                            )
                            let nearby = controller.nearbyNavigationCandidates(
                                latitudeDeg: lat,
                                longitudeDeg: lon
                            )
                            mapHoldSelection = nil
                            withAnimation(.easeOut(duration: 0.14)) {
                                pinnedLegDropPreview = PadRubberBandPreview(
                                    legIndex: legIdx,
                                    fromWaypointId: fromWp.id,
                                    toWaypointId: toWp.id,
                                    routeRevision: controller.routeRevision,
                                    fromIdent: fromWp.ident,
                                    fromLatDeg: fromWp.latitudeDeg,
                                    fromLonDeg: fromWp.longitudeDeg,
                                    toIdent: toWp.ident,
                                    toLatDeg: toWp.latitudeDeg,
                                    toLonDeg: toWp.longitudeDeg,
                                    dragLatDeg: lat,
                                    dragLonDeg: lon,
                                    dragElevationM: elev,
                                    screenPoint: loc
                                )
                                legInsertSelection = LegInsertSelection(
                                    fromWaypointId: fromWp.id,
                                    toWaypointId: toWp.id,
                                    routeRevision: controller.routeRevision,
                                    fromIdent: fromWp.ident,
                                    toIdent: toWp.ident,
                                    screenPoint: loc,
                                    latitudeDeg: lat,
                                    longitudeDeg: lon,
                                    groundElevationMeters: elev,
                                    heldPoint: held,
                                    candidates: nearby
                                )
                            }
                        },
                        inspectedAirspaceOutlineGeoJson: highlightedAirspace?.outlineGeoJson,
                        onTapNavPoint: { pt in
                            inspectedHotspot = nil
                            inspectedAirspace = nil
                            selectedHoldAirspaceId = nil
                            keepAirspaceHighlightOnDismiss = false
                            highlightedAirspace = nil
                            mapHoldSelection = nil
                            legInsertSelection = nil
                            pinnedLegDropPreview = nil
                            withAnimation(.easeOut(duration: 0.14)) {
                                isLayersPanelExpanded = false
                                layersSubmenu = nil
                                inspectedWaypoint = pt
                            }
                        },
                        onTapHotspot: { icao, label, csText in
                            inspectedAirspace = nil
                            selectedHoldAirspaceId = nil
                            keepAirspaceHighlightOnDismiss = false
                            highlightedAirspace = nil
                            mapHoldSelection = nil
                            legInsertSelection = nil
                            pinnedLegDropPreview = nil
                            withAnimation(.easeOut(duration: 0.14)) {
                                isLayersPanelExpanded = false
                                layersSubmenu = nil
                                inspectedHotspot = (icao, label, csText)
                            }
                        },
                        onTapBriefingAirport: { airport in
                            inspectedAirspace = nil
                            selectedHoldAirspaceId = nil
                            keepAirspaceHighlightOnDismiss = false
                            highlightedAirspace = nil
                            openBriefingPanel(airport: airport)
                            // Select the badge's worst item: highlights it and animates the view
                            // there (SVS: turns the look; map: flies on the ground).
                            if let item = briefingBadgeItem(airport: airport) {
                                selectBriefingItem(item)
                            }
                        },
                        flyRequest: mapFlyRequest
                    )

                    if primaryMode == .map, let dragHud = routeLegDragHud {
                        routeLegDragHudPill(dragHud, viewportSize: fullGeo.size)
                            .allowsHitTesting(false)
                    }

                    if primaryMode == .map, let holdSel = mapHoldSelection {
                        PadMapHoldOverlay(
                            controller: controller,
                            selection: holdSel,
                            viewportSize: fullGeo.size,
                            onDismiss: {
                                withAnimation(.easeOut(duration: 0.14)) {
                                    mapHoldSelection = nil
                                    selectedHoldAirspaceId = nil
                                    if inspectedAirspace == nil && !keepAirspaceHighlightOnDismiss {
                                        highlightedAirspace = nil
                                    }
                                }
                            },
                            onInspectDetails: { pt in
                                inspectedWaypoint = pt
                            },
                            selectedAirspaceId: selectedHoldAirspaceId,
                            onSelectAirspace: { air in
                                selectedHoldAirspaceId = air?.id
                                keepAirspaceHighlightOnDismiss = false
                                highlightedAirspace = air
                            },
                            onInspectAirspace: { air in
                                selectedHoldAirspaceId = air.id
                                keepAirspaceHighlightOnDismiss = false
                                highlightedAirspace = air
                                mapHoldSelection = nil
                                inspectedAirspace = air
                            },
                            onFocus3D: { lat, lon in
                                followMode = .free
                                northLocked = false
                                mapFlyRequest = MapFlyRequest(
                                    id: (mapFlyRequest?.id ?? 0) &+ 1,
                                    latitude: lat,
                                    longitude: lon,
                                    zoom: 12.0,
                                    duration: 0.85,
                                    pitchDeg: 65.0,
                                    bearingDeg: orbit.bearingDeg
                                )
                            },
                            onBanner: { note in
                                showQuickBanner(note)
                            }
                        )
                    } else if primaryMode == .map, let legSel = legInsertSelection {
                        PadLegInsertOverlay(
                            controller: controller,
                            selection: legSel,
                            viewportSize: fullGeo.size,
                            onDismiss: {
                                withAnimation(.easeOut(duration: 0.14)) {
                                    legInsertSelection = nil
                                    pinnedLegDropPreview = nil
                                }
                            },
                            onInspectDetails: { pt in
                                inspectedWaypoint = pt
                            },
                            onBanner: { note in
                                showQuickBanner(note)
                            }
                        )
                    }

                    // Traffic & ownship symbology are drawn synchronously inside `MTKView` (`PadTrafficOverlayUIView`)
                    // on the exact Metal frame transaction so rapid tilt/2D-3D switching has zero temporal skew.

                    if isConformalHudVisible {
                        transparentConformalHudOverlay(fullScreenSize: fullGeo.size)
                            .allowsHitTesting(false)
                    }
                }
                .onAppear { viewportSizeBox.size = fullGeo.size }
                .onChange(of: fullGeo.size) { _, newSize in viewportSizeBox.size = newSize }
            }
            .ignoresSafeArea()

            // Right-side floating map circles (`Location`, `2D/3D`, `Compass`) or SVS perspective stack.
            // In `.compact`, these stack cleanly below Row 2 inside the unified top chrome so banners
            // never overlap the top-right Location button.
            if !layoutContext.isCompact {
                trailingMapOrSvsControls
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                    .padding(.top, layoutContext.topChromePadding + PadMetrics.buttonSize + 10)
                    .padding(.trailing, layoutContext.trailingChromePadding)
            }

            // Bottom-center: Collapsed EFB `FPL` & `Sokoly` GCS bar (+ optional briefing tour strip).
            // Vertical Profile now lives inside the Flight Plan sheet (`Route & NavLog | Profile`).
            VStack(spacing: 8) {
                if isSidePanelOpen {
                    // The panel stands where the strip would be, and its list shows the same items.
                    EmptyView()
                } else if controller.isBriefingTourExpanded,
                   primaryMode == .map,
                   controller.primaryBody == .earth,
                   controller.activeBriefingTour != nil {
                    PadBriefingTourStrip(
                        controller: controller,
                        isAirborne: isOwnshipAirborne,
                        isMapMode: primaryMode == .map,
                        onFocusStop: { stop in
                            flyToBriefingTourStop(stop)
                        },
                        onOpenDetail: {
                            controller.isBriefingTourAutoPlaying = false
                            isBriefingStopDetailOpen = true
                        },
                        onOpenAssistant: {
                            controller.isBriefingTourAutoPlaying = false
                            isBriefingAssistantOpen = true
                        },
                        onOpenRawPanel: {
                            controller.isBriefingTourAutoPlaying = false
                            openBriefingPanel(airport: nil)
                        },
                        onCollapse: {
                            withAnimation(.easeOut(duration: 0.16)) {
                                controller.isBriefingTourExpanded = false
                            }
                        }
                    )
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                } else if let tour = controller.activeBriefingTour,
                          !tour.stops.isEmpty,
                          primaryMode == .map,
                          controller.primaryBody == .earth {
                    Button {
                        withAnimation(.snappy) { controller.isBriefingTourExpanded = true }
                        if let stop = controller.activeBriefingTourStop {
                            flyToBriefingTourStop(stop)
                        }
                    } label: {
                        Label(
                            "Briefing item \(controller.briefingTourStopIndex + 1) of \(tour.stops.count)",
                            systemImage: "point.topleft.down.curvedto.point.bottomright.up"
                        )
                        .font(.padDetail.weight(.medium))
                        .frame(minHeight: PadStyle.target - 12)
                    }
                    .padGlassPillButtonStyle()
                }

                if shouldShowMissedApproachPill {
                    Button("Fly the missed approach", systemImage: "arrow.up.right") {
                        controller.activateMissedApproach()
                    }
                    .buttonStyle(.borderedProminent)
                    .buttonBorderShape(.capsule)
                    .controlSize(.large)
                }

                PadTimeOnTargetBar(controller: controller, tools: pointTools)

                PadDockBar(
                    controller: controller, primaryMode: $primaryMode, orbit: $orbit,
                    isPlanPresented: $isFplSheetPresented, isReceiverPresented: $isReceiverSheetPresented
                )
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { dockHeight = $0 }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
            .padding(.leading, layoutContext.leadingChromePadding)
            .padding(.trailing, layoutContext.bottomTrailingChromePadding)
            .padding(.bottom, layoutContext.bottomChromePadding)
            .opacity(isModalSheetPresented ? 0.0 : 1.0)
            .allowsHitTesting(!isModalSheetPresented)
            .animation(.easeOut(duration: 0.16), value: isModalSheetPresented)

            // Floating Briefing sidebar (non-compact); `.compact` uses a native `.sheet`.
            if isSidePanelOpen, let summary = briefingSummary {
                let statusBadges = controller.activeBriefing.map {
                    controller.briefingStatusBadges(for: $0.id.uuidString.lowercased())
                } ?? [:]
                PadBriefingPanel(
                    summary: summary,
                    filters: controller.briefingItemFilters,
                    filterCounts: briefingFilterCounts,
                    selectedItemId: controller.briefingSelectedItemId,
                    itemStatusBadges: statusBadges,
                    onToggleFilter: { controller.toggleBriefingItemFilter($0) },
                    onSoloFilter: { controller.soloBriefingItemFilter($0) },
                    focusGroupId: $briefingFocusGroupId,
                    onSelect: { item in selectBriefingItem(item) },
                    onOpenPdf: controller.activeBriefing?.pdfData == nil ? nil : { item in
                        briefingPdfRequest = BriefingPdfRequest(item: item)
                    },
                    isPdfLoading: controller.isFetchingBriefingPdf,
                    onClose: {
                        controller.selectBriefingItem(nil)
                        withAnimation(.easeOut(duration: 0.18)) { isBriefingPanelOpen = false }
                    },
                    isPresentedInSheet: false,
                    onRebrief: { rebriefCurrentRoute() },
                    onToggleMapOverlay: {
                        controller.setBriefingOverlayVisible(!controller.briefingOverlayVisible)
                    },
                    isMapOverlayVisible: controller.briefingOverlayVisible,
                    onStartTour: (controller.activeBriefingTour?.stops.isEmpty == false) ? {
                        startBriefingTourFromPanel()
                    } : nil,
                    onClearBriefing: {
                        controller.clearActiveBriefing()
                        withAnimation(.easeOut(duration: 0.18)) { isBriefingPanelOpen = false }
                        showQuickBanner("Briefing removed")
                    }
                )
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                .padding(.top, layoutContext.topChromePadding + PadMetrics.buttonSize + 12)
                .padding(.bottom, layoutContext.bottomChromePadding + 74)
                .padding(.leading, layoutContext.leadingChromePadding)
                .padding(.trailing, layoutContext.trailingChromePadding)
                .transition(.move(edge: .leading).combined(with: .opacity))
            }

            // Floating Layers card (non-compact); `.compact` uses a native `.sheet`.
            if isLayersPanelExpanded && !layoutContext.isCompact {
                PadLayersPanelCard(
                    controller: controller,
                    layers: $layers,
                    activeSubmenu: $layersSubmenu,
                    onSelectPrimaryBody: selectPrimaryBodyFromLayers,
                    onOpenDownloads: {
                        isLayersPanelExpanded = false
                        layersSubmenu = nil
                        isDownloadsSheetPresented = true
                    },
                    onClose: {
                        isLayersPanelExpanded = false
                        layersSubmenu = nil
                    }
                )
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .padding(.top, layoutContext.topChromePadding + PadMetrics.buttonSize + 8)
                .padding(.leading, layoutContext.leadingChromePadding + layoutContext.topRowLeadingExtraPadding)
                .padding(.trailing, layoutContext.trailingChromePadding)
                .transition(.scale(scale: 0.92, anchor: .topLeading).combined(with: .opacity))
            }

            // Unified Top Chrome: Row 1 (`Layers` + `Search` + optional chip + `Map | SVS`)
            // and Row 2 (Briefing bar, pack invalidation, toasts, hotspot callout) cleanly stacked below Row 1.
            // In `.compact`, the trailing map/SVS controls flow directly beneath Row 2 so wide banners
            // never overlap the top-right Location circle.
            ZStack(alignment: .top) {
                VStack(spacing: 8) {
                    if hasTopSecondaryChrome {
                        topSecondaryChrome
                            .padding(.horizontal, layoutContext.isCompact ? 0 : (PadMetrics.buttonSize + 16))
                            .opacity(isTopSecondaryChromeCovered ? 0.0 : 1.0)
                            .allowsHitTesting(!isTopSecondaryChromeCovered)
                            .accessibilityHidden(isTopSecondaryChromeCovered)
                    }

                    if layoutContext.isCompact {
                        HStack {
                            Spacer(minLength: 0)
                            trailingMapOrSvsControls
                        }
                        .opacity(isMapSearchExpanded ? 0.0 : 1.0)
                        .allowsHitTesting(!isMapSearchExpanded)
                    }
                }
                .padding(.top, PadMetrics.buttonSize + 8)
                .padding(.leading, layoutContext.leadingChromePadding)
                .padding(.trailing, layoutContext.trailingChromePadding)

                topPrimaryRow
                    .padding(.leading, layoutContext.leadingChromePadding + layoutContext.topRowLeadingExtraPadding)
                    .padding(.trailing, layoutContext.trailingChromePadding)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .padding(.top, layoutContext.topChromePadding)
            .animation(.spring(response: 0.28, dampingFraction: 0.86), value: isMapSearchExpanded)
            .animation(.spring(response: 0.30, dampingFraction: 0.84), value: isLayersPanelExpanded)

            if primaryMode == .map, let crossing = pointTools.crossing {
                PadCrossPointCard(controller: controller, target: crossing.target) { legNm, card in
                    showCrossing(of: crossing.target, legNm: legNm, beside: card)
                } onDone: { note in
                    pointTools.endCrossing()
                    if let note { showQuickBanner(note) }
                }
                .id(crossing.id)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .padding(.top, layoutContext.topChromePadding + PadMetrics.buttonSize + 8)
                .padding(.leading, layoutContext.leadingChromePadding + layoutContext.topRowLeadingExtraPadding)
                .padding(.trailing, layoutContext.trailingChromePadding)
                .padding(.bottom, layoutContext.bottomChromePadding + dockHeight + 8)
            }
        }
        .background {
            // Non-ignoring GeometryReader strictly for reading real reactive SwiftUI safeAreaInsets & window size.
            GeometryReader { safeProxy in
                Color.clear
                    .onChange(of: PadLayoutContext(safeProxy).quantized(step: 8), initial: true) { _, context in
                        guard context.size.width > 0, context.size.height > 0 else { return }
                        layoutContext = context
                    }
            }
        }
        .background {
            // Hardware keyboard shortcuts for route Undo / Redo (`Ctrl-Z` / `Cmd-Z` & `Ctrl-Shift-Z` / `Cmd-Shift-Z` / `Ctrl-Y`).
            Group {
                Button("") {
                    if controller.undoFlightPlanEdit() {
                        showQuickBanner("Route change undone")
                    }
                }
                .keyboardShortcut("z", modifiers: .control)
                Button("") {
                    if controller.undoFlightPlanEdit() {
                        showQuickBanner("Route change undone")
                    }
                }
                .keyboardShortcut("z", modifiers: .command)
                Button("") {
                    if controller.redoFlightPlanEdit() {
                        showQuickBanner("Route change repeated")
                    }
                }
                .keyboardShortcut("z", modifiers: [.control, .shift])
                Button("") {
                    if controller.redoFlightPlanEdit() {
                        showQuickBanner("Route change repeated")
                    }
                }
                .keyboardShortcut("z", modifiers: [.command, .shift])
                Button("") {
                    if controller.redoFlightPlanEdit() {
                        showQuickBanner("Route change repeated")
                    }
                }
                .keyboardShortcut("y", modifiers: .control)
                Button("") {
                    if primaryMode == .map {
                        withAnimation(.spring(response: 0.28, dampingFraction: 0.86)) {
                            isLayersPanelExpanded = false
                            isMapSearchExpanded.toggle()
                        }
                    }
                }
                .keyboardShortcut("k", modifiers: .command)
            }
            .frame(width: 0, height: 0)
            .opacity(0.0)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .overlay(alignment: .topLeading) {
            PadBriefingKeyboardResponderView(
                isActive: isBriefingTourKeyboardActive,
                onLeft: {
                    controller.isBriefingTourAutoPlaying = false
                    controller.advanceBriefingTour(delta: -1)
                    if let next = controller.activeBriefingTourStop {
                        flyToBriefingTourStop(next)
                    }
                },
                onRight: {
                    controller.isBriefingTourAutoPlaying = false
                    controller.advanceBriefingTour(delta: 1)
                    if let next = controller.activeBriefingTourStop {
                        flyToBriefingTourStop(next)
                    }
                },
                onUp: {
                    controller.isBriefingTourAutoPlaying = false
                    if (controller.activeBriefingTourStop?.itemIds.count ?? 0) > 1 {
                        controller.cycleBriefingSubItem(delta: -1)
                    }
                },
                onDown: {
                    controller.isBriefingTourAutoPlaying = false
                    if (controller.activeBriefingTourStop?.itemIds.count ?? 0) > 1 {
                        controller.cycleBriefingSubItem(delta: 1)
                    }
                },
                onReturn: {
                    controller.isBriefingTourAutoPlaying = false
                    isBriefingStopDetailOpen = true
                }
            )
            .frame(width: 1, height: 1)
            .opacity(0.001)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .preferredColorScheme(.dark)
    }

    // MARK: - Coordinated Top Chrome (Row 1 + Row 2)

    @ViewBuilder
    private var topPrimaryRow: some View {
        let hideLayersForCompactSearch = layoutContext.isCompact && isMapSearchExpanded
        let hideModeSwitcherForSearch = isMapSearchExpanded
            && (layoutContext.isCompact || layoutContext.availableWidth < 720)
        let showChipsInPrimaryRow = layoutContext.tier == .regular && !isMapSearchExpanded

        HStack(alignment: .top, spacing: 8) {
            if !hideLayersForCompactSearch {
                PadLayersButton(
                    controller: controller,
                    layers: layers,
                    isExpanded: $isLayersPanelExpanded
                )
            }

            if primaryMode == .map {
                PadMapSearchBar(
                    controller: controller,
                    isExpanded: $isMapSearchExpanded,
                    viewportBbox: {
                        MaplibreMetalView.Coordinator.viewportBbox(
                            centerLatDeg: orbit.latitude,
                            centerLonDeg: orbit.longitude,
                            zoom: orbit.zoom,
                            pitchDeg: orbit.pitchDeg,
                            viewport: viewportSizeBox.size
                        )
                    },
                    onFocusPoint: { pt in
                        focusSearchNavigationPoint(pt)
                    },
                    onInspectAirspace: { air in
                        inspectSearchedAirspace(air)
                    },
                    onLoadRouteTokens: { tokens in
                        showQuickBanner(controller.planRoute(tokens))
                    },
                    onOpenAccount: {
                        NotificationCenter.default.post(name: .openBriefingCredentialPage, object: nil)
                    }
                )
            }

            if showChipsInPrimaryRow {
                if primaryMode == .map, let pinned = controller.pinnedMapPlate {
                    plateChip(pinned)
                } else if primaryMode == .svs {
                    PadSvsSourceChip(controller: controller) { isReceiverSheetPresented = true }
                }
            }

            if !hideLayersForCompactSearch {
                Spacer(minLength: 4)
            }

            if !hideModeSwitcherForSearch {
                PadPrimaryModeSwitcher(
                    controller: controller,
                    primaryMode: $primaryMode,
                    svsLookOffset: $svsLookOffset,
                    northLocked: $northLocked,
                    orbit: $orbit,
                    liveOrientation: liveMapOrientation
                )
            }
        }
    }

    private var trailingMapOrSvsControls: some View {
        PadViewControlsCluster(
            controller: controller,
            primaryMode: $primaryMode,
            svsSubMode: $svsSubMode,
            svsLookOffset: $svsLookOffset,
            followMode: $followMode,
            preferredFollowOrientation: $preferredFollowOrientation,
            northLocked: $northLocked,
            orbit: $orbit,
            liveOrientation: liveMapOrientation,
            showHudOverlay: $showHudOverlay,
            layers: layers,
            effectiveZoom: effectiveZoom,
            includePrimaryModeSwitcher: false
        )
    }

    private var shouldShowBriefingResultBar: Bool {
        guard let summary = briefingSummary,
              controller.primaryBody == .earth,
              !controller.isBriefingBarDismissed,
              primaryMode != .svs,
              !isBriefingPanelOpen,
              !isMapSearchExpanded,
              !(isOwnshipAirborne && summary.state == .normal) else {
            return false
        }
        return true
    }

    private var shouldShowMissedApproachPill: Bool {
        guard isOwnshipAirborne else { return false }
        let wps = controller.flightPlanWaypoints
        let activeIdx = controller.flightPlanState.activeWaypointIndex
        let inMissed = wps.indices.contains(activeIdx) && wps[activeIdx].isMissedApproach
        guard !inMissed, wps.contains(where: { $0.isMissedApproach }) else { return false }
        if controller.flightPlanState.sequencingSuspended {
            return true
        }
        let primaryIndices = wps.indices.filter { !wps[$0].isMissedApproach }
        guard primaryIndices.count >= 2, let lastPrimaryIdx = primaryIndices.last else {
            return false
        }
        return activeIdx >= lastPrimaryIdx
    }

    private var showsRadarTimeline: Bool {
        primaryMode != .svs && controller.primaryBody == .earth && layers.weather && layers.weatherRadar
    }

    private var hasTopSecondaryChrome: Bool {
        let hasNonRegularChip = layoutContext.tier != .regular
            && ((primaryMode == .map && controller.pinnedMapPlate != nil) || primaryMode == .svs)
        return hasNonRegularChip
            || controller.activeCockpitFplPrompt != nil
            || showsRadarTimeline
            || shouldShowBriefingResultBar
            || shownChartDataGaps != nil
            || bannerText != nil
            || inspectedHotspot != nil
    }

    /// Search, the layers and the cards on the map stand where the notices are. The notices come back
    /// when these are closed.
    private var isTopSecondaryChromeCovered: Bool {
        isMapSearchExpanded || (isLayersPanelExpanded && !layoutContext.isCompact) || isMapCardOpen
    }

    private var isMapCardOpen: Bool {
        primaryMode == .map
            && (mapHoldSelection != nil || legInsertSelection != nil || pointTools.crossing != nil)
    }

    @ViewBuilder
    private var topSecondaryChrome: some View {
        VStack(spacing: 6) {
            if layoutContext.tier != .regular {
                if primaryMode == .map, let pinned = controller.pinnedMapPlate {
                    plateChip(pinned)
                } else if primaryMode == .svs {
                    PadSvsSourceChip(controller: controller) { isReceiverSheetPresented = true }
                }
            }
            if let prompt = controller.activeCockpitFplPrompt {
                PadPlanPrompt(prompt: prompt) {
                    handleCockpitPromptAction(prompt)
                } onDismiss: {
                    withAnimation(.snappy) { controller.dismissCockpitFplPrompt(prompt) }
                }
            }
            if showsRadarTimeline { PadRadarTimeline(radar: controller.radar) }
            if shouldShowBriefingResultBar, let summary = briefingSummary {
                PadBriefingResultBar(
                    summary: summary,
                    isPdfLoading: controller.isFetchingBriefingPdf,
                    pdfError: controller.briefingPdfErrorMessage,
                    onRetryPdf: { controller.retryBriefingPdf() },
                    onOpen: { openBriefingPanel(airport: nil) },
                    onRebrief: { rebriefCurrentRoute() },
                    onToggleMapOverlay: {
                        controller.setBriefingOverlayVisible(!controller.briefingOverlayVisible)
                    },
                    isMapOverlayVisible: controller.briefingOverlayVisible,
                    onDismiss: {
                        withAnimation(.easeOut(duration: 0.16)) {
                            controller.isBriefingBarDismissed = true
                        }
                    }
                )
            }
            if let gaps = shownChartDataGaps {
                PadChartDataNotice(gaps: gaps) {
                    isDownloadsSheetPresented = true
                } onDismiss: {
                    withAnimation(.snappy) { dismissedGaps = gaps }
                }
            }
            if let banner = bannerText {
                statusToast(banner)
            }
            if let hs = inspectedHotspot {
                hotspotCalloutCard(icao: hs.icao, label: hs.label, csText: hs.csText)
            }
        }
        .frame(maxWidth: .infinity, alignment: .center)
    }

    private func selectPrimaryBodyFromLayers(_ selectedBody: PrimaryCelestialBody) {
        controller.setPrimaryBody(selectedBody)
        primaryMode = .map
        followMode = .free
        northLocked = true
        layersSubmenu = nil
        switch selectedBody {
        case .earth:
            orbit = .wholeGlobeDefault
        case .moon:
            orbit = .lunarWholeGlobeDefault
        case .mars:
            orbit = .martianWholeGlobeDefault
        }
    }

    private var cockpitWithBriefingEvents: some View {
        coreCockpitBase
        .onChange(of: BriefingIntentCoordinator.shared.deliveryRevision) { _, _ in
            installPendingSiriBriefing()
        }
        .onReceive(Timer.publish(every: 60, on: .main, in: .common).autoconnect()) { now in
            if controller.activeBriefing != nil {
                briefingClock = now
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .openBriefingPanel)) { _ in
            openBriefingPanel(airport: nil)
        }
        .onReceive(NotificationCenter.default.publisher(for: .openBriefingPdfFirstItem)) { _ in
            let item = briefingSummary?.groups.first(where: { !$0.attention.isEmpty })?.attention.first
            if controller.activeBriefing?.pdfData != nil { briefingPdfRequest = BriefingPdfRequest(item: item) }
        }
        .onReceive(NotificationCenter.default.publisher(for: .selectFirstBriefingItem)) { _ in
            let listed = briefingSummary?.groups.first(where: { !$0.attention.isEmpty })?.attention ?? []
            // Prefer an item with a route passing, so a device check shows the passing segment too.
            if let item = listed.first(where: { $0.passing != nil }) ?? listed.first(where: { $0.hasLocation }) {
                selectBriefingItem(item)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .openBriefingCredentialPage)) { _ in
            isAccountSheetPresented = true
        }
        .onReceive(NotificationCenter.default.publisher(for: .briefingSignInRequired)) { _ in
            if signInOffer == nil {
                isAccountSheetPresented = true
            }
        }
        .onAppear {
            // A briefing intent can launch the app before this view exists.
            installPendingSiriBriefing()
        }
        .task {
            controller.startFlightPlanBackgroundSyncIfNeeded()
            await attemptLaunchPasskeySignInIfNeeded()
        }
    }

    private var cockpitWithEvents: some View {
        cockpitWithBriefingEvents
        .onAppear {
            if let data = layers.toRustConfigJson(controller: controller) {
                controller.syncLayerConfigurationJson(data)
            }
            controller.setTfrOverlayVisible(layers.noticesTfrVisible)
            controller.setBriefingOverlayVisible(layers.briefingOverlayVisible)
        }
        .onChange(of: layers) { _, updated in
            if let data = updated.toRustConfigJson(controller: controller) {
                controller.syncLayerConfigurationJson(data)
            }
            if controller.tfrOverlayVisible != updated.noticesTfrVisible {
                controller.setTfrOverlayVisible(updated.noticesTfrVisible)
            }
            if controller.briefingOverlayVisible != updated.briefingOverlayVisible {
                controller.setBriefingOverlayVisible(updated.briefingOverlayVisible)
            }
        }
        .onChange(of: controller.tfrOverlayVisible) { _, visible in
            refreshGraphicTfrSelection()
            if layers.noticesTfrVisible != visible {
                layers.noticesTfrVisible = visible
            }
        }
        .onChange(of: controller.briefingOverlayVisible) { _, visible in
            if layers.briefingOverlayVisible != visible {
                layers.briefingOverlayVisible = visible
            }
        }
        .onChange(of: controller.briefingErrorMessage) { _, message in
            if let message, !message.isEmpty {
                showQuickBanner("No briefing. \(message)")
            }
        }
        .onChange(of: controller.lastAutoSyncedBannerGeneration) { _, _ in
            if let msg = controller.lastAutoSyncedBanner, !msg.isEmpty {
                showQuickBanner(msg)
            }
        }
        .onChange(of: isLayersPanelExpanded) { _, expanded in
            if expanded {
                if isMapSearchExpanded {
                    withAnimation(.spring(response: 0.25, dampingFraction: 0.88)) {
                        isMapSearchExpanded = false
                    }
                }
                if isBriefingPanelOpen {
                    withAnimation(.easeOut(duration: 0.16)) {
                        isBriefingPanelOpen = false
                    }
                }
            }
        }
        .onChange(of: isMapSearchExpanded) { _, expanded in
            if expanded && isLayersPanelExpanded {
                withAnimation(.easeOut(duration: 0.16)) {
                    isLayersPanelExpanded = false
                    layersSubmenu = nil
                }
            }
        }
        .onChange(of: controller.isBriefingTourExpanded) { _, expanded in
            if !expanded {
                controller.isBriefingTourAutoPlaying = false
            }
        }
        .onChange(of: controller.briefingTourStopIndex) { _, _ in
            guard controller.isBriefingTourExpanded,
                  let stop = controller.activeBriefingTourStop else { return }
            flyToBriefingTourStop(stop)
        }
        .onChange(of: isOwnshipAirborne) { _, airborne in
            if airborne {
                controller.isBriefingTourAutoPlaying = false
                controller.isBriefingTourSpeechEnabled = false
            }
        }
        .onChange(of: primaryMode) { _, mode in
            if mode != .map {
                controller.isBriefingTourAutoPlaying = false
                controller.isBriefingTourSpeechEnabled = false
            }
        }
    }

    @ViewBuilder
    private func withModalSheets<Content: View>(_ base: Content) -> some View {
        base
        .sheet(isPresented: compactLayersSheetBinding) {
            PadLayersPanelCard(
                controller: controller,
                layers: $layers,
                activeSubmenu: $layersSubmenu,
                isPresentedInSheet: true,
                onSelectPrimaryBody: selectPrimaryBodyFromLayers,
                onOpenDownloads: {
                    isLayersPanelExpanded = false
                    layersSubmenu = nil
                    isDownloadsSheetPresented = true
                },
                onClose: {
                    isLayersPanelExpanded = false
                    layersSubmenu = nil
                }
            )
            .presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
            .presentationBackground(PadTheme.background.opacity(0.95))
            .preferredColorScheme(.dark)
        }
        .sheet(isPresented: compactBriefingSheetBinding) {
            if let summary = briefingSummary, summary.state != .fetching {
                let statusBadges = controller.activeBriefing.map {
                    controller.briefingStatusBadges(for: $0.id.uuidString.lowercased())
                } ?? [:]
                PadBriefingPanel(
                    summary: summary,
                    filters: controller.briefingItemFilters,
                    filterCounts: briefingFilterCounts,
                    selectedItemId: controller.briefingSelectedItemId,
                    itemStatusBadges: statusBadges,
                    onToggleFilter: { controller.toggleBriefingItemFilter($0) },
                    onSoloFilter: { controller.soloBriefingItemFilter($0) },
                    focusGroupId: $briefingFocusGroupId,
                    onSelect: { item in selectBriefingItem(item) },
                    onOpenPdf: controller.activeBriefing?.pdfData == nil ? nil : { item in
                        briefingPdfRequest = BriefingPdfRequest(item: item)
                    },
                    isPdfLoading: controller.isFetchingBriefingPdf,
                    onClose: {
                        controller.selectBriefingItem(nil)
                        isBriefingPanelOpen = false
                    },
                    isPresentedInSheet: true,
                    onRebrief: { rebriefCurrentRoute() },
                    onToggleMapOverlay: {
                        controller.setBriefingOverlayVisible(!controller.briefingOverlayVisible)
                    },
                    isMapOverlayVisible: controller.briefingOverlayVisible,
                    onStartTour: (controller.activeBriefingTour?.stops.isEmpty == false) ? {
                        startBriefingTourFromPanel()
                    } : nil,
                    onClearBriefing: {
                        controller.clearActiveBriefing()
                        isBriefingPanelOpen = false
                        showQuickBanner("Briefing removed")
                    }
                )
                .presentationDetents([.medium, .large])
                .presentationDragIndicator(.visible)
                .presentationBackground(PadTheme.background.opacity(0.95))
                .preferredColorScheme(.dark)
            }
        }
        .sheet(isPresented: $isBriefingStopDetailOpen) {
            if let stop = controller.activeBriefingTourStop {
                PadBriefingStopDetailSheet(
                    controller: controller,
                    stop: stop,
                    initialItemId: controller.briefingSubSelectedItemId ?? controller.briefingSelectedItemId,
                    onFocusItemId: { itemId in
                        if let item = controller.activeBriefing?.attentionItems.first(where: { $0.id == itemId }) {
                            selectBriefingItem(item)
                        } else if let targetStop = controller.activeBriefingTour?.stops.first(where: { $0.itemIds.contains(itemId) }) {
                            flyToBriefingTourStop(targetStop)
                        }
                    },
                    onOpenPdf: controller.activeBriefing?.pdfData == nil ? nil : { item in
                        isBriefingStopDetailOpen = false
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) {
                            briefingPdfRequest = BriefingPdfRequest(item: item)
                        }
                    }
                )
                .presentationDetents([.medium, .large])
                .pageSheetSizingIfAvailable()
                .presentationDragIndicator(.visible)
            }
        }
        .sheet(isPresented: $isBriefingAssistantOpen) {
            PadBriefingAssistantSheet(
                controller: controller,
                onFocusItemId: { itemId in
                    if let item = controller.activeBriefing?.attentionItems.first(where: { $0.id == itemId }) {
                        selectBriefingItem(item)
                    } else if let stop = controller.activeBriefingTour?.stops.first(where: { $0.itemIds.contains(itemId) }) {
                        flyToBriefingTourStop(stop)
                    }
                }
            )
            .presentationDetents([.medium, .large])
            .pageSheetSizingIfAvailable()
            .presentationDragIndicator(.visible)
        }
        .sheet(isPresented: $isFplSheetPresented, onDismiss: {
            fplInitialTab = .route
        }, content: fplSheetContent)
        .onChange(of: mapHoldSelection?.id) { oldId, newId in
            guard oldId != newId else { return }
            if newId == nil {
                selectedHoldAirspaceId = nil
                if inspectedAirspace == nil && !keepAirspaceHighlightOnDismiss {
                    highlightedAirspace = nil
                }
            } else {
                selectedHoldAirspaceId = nil
                keepAirspaceHighlightOnDismiss = false
                highlightedAirspace = nil
            }
        }
        .sheet(item: $inspectedAirspace, onDismiss: handleInspectedAirspaceDismiss, content: inspectedAirspaceSheetContent)
        .sheet(item: $inspectedWaypoint) { wpPoint in
            PadWaypointDetailsSheet(
                controller: controller,
                point: wpPoint,
                primaryMode: $primaryMode,
                orbit: $orbit,
                onInspectPlate: { req in
                    presentedPlateRequest = req
                },
                onPinnedPlateToMap: { pinned in
                    applyPinnedPlateSelection(pinned)
                },
                onBanner: { note in
                    showQuickBanner(note)
                }
            )
            .padInteractiveFplSheetPresentation()
            .pageSheetSizingIfAvailable()
        }
        .sheet(isPresented: $isReceiverSheetPresented) {
            PadReceiverAndDatumSheet(controller: controller)
                .presentationDetents([.medium, .large])
                .pageSheetSizingIfAvailable()
                .presentationDragIndicator(.visible)
        }
        .sheet(isPresented: $isDownloadsSheetPresented) {
            PadDataDownloadsSheet(
                controller: controller,
                mapCenterLatitude: orbit.latitude,
                mapCenterLongitude: orbit.longitude
            )
            .presentationDetents([.large])
            .pageSheetSizingIfAvailable()
            .presentationDragIndicator(.visible)
        }
        .sheet(isPresented: $isAccountSheetPresented) {
            PadBriefingCredentialSheet(controller: controller)
                .presentationDetents([.large])
                .presentationDragIndicator(.visible)
        }
        .background(
            Color.clear
                .sheet(item: $signInOffer, onDismiss: rememberSignInAnswer, content: signInSheet)
        )
        .fullScreenCover(item: $briefingPdfRequest) { req in
            if let data = controller.activeBriefing?.pdfData {
                PadBriefingPdfViewer(pdfData: data, item: req.item) { briefingPdfRequest = nil }
            }
        }
        .fullScreenCover(item: $presentedPlateRequest) { req in
            PadProcedurePlateViewerSheet(
                controller: controller,
                request: req,
                onPinnedToMap: { pinned in
                    applyPinnedPlateSelection(pinned)
                }
            )
        }
        .alert(
            pendingVfrClosePrompt?.isSarOverdue == true ? "Close Overdue VFR Flight Plan?" : "Close VFR Flight Plan?",
            isPresented: Binding(
                get: { pendingVfrClosePrompt != nil },
                set: { presented in
                    if !presented { pendingVfrClosePrompt = nil }
                }
            ),
            presenting: pendingVfrClosePrompt
        ) { req in
            Button(req.suggestedAirport.map { "Close at \($0)" } ?? "Close VFR Plan", role: .destructive) {
                let prompt = req.prompt
                pendingVfrClosePrompt = nil
                Task { @MainActor in
                    await closeVfrPlan(planId: req.planId, suggestedAirport: req.suggestedAirport, prompt: prompt)
                }
            }
            Button("Open ICAO Form") {
                pendingVfrClosePrompt = nil
                openIcaoForm(planId: req.planId)
            }
            Button("Cancel", role: .cancel) {
                pendingVfrClosePrompt = nil
            }
        } message: { req in
            if let apt = req.suggestedAirport {
                Text("Report arrival for \(req.routeTitle) at \(apt) with Flight Service?")
            } else {
                Text("Close active VFR flight plan \(req.routeTitle) with Flight Service?")
            }
        }
    }

    // MARK: - Search Focus, Airspace Highlight & Route Leg Drag HUD

    @ViewBuilder
    private func fplSheetContent() -> some View {
        PadPlanSheet(
            controller: controller,
            layers: $layers,
            primaryMode: $primaryMode,
            orbit: $orbit,
            height: $planSheetHeight,
            initialDraftQuery: fplInitialQuery,
            initialTab: fplInitialTab,
            onBriefingLoaded: { bundle in
                showBriefingOnMap(bundle)
            },
            onInspectPlate: { req in
                isFplSheetPresented = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) {
                    presentedPlateRequest = req
                }
            },
            onPinnedPlateToMap: { pinned in
                applyPinnedPlateSelection(pinned)
            },
            onFocusProfileFix: { fix, fixes in
                focusOrbitOnProfileFix(fix, fixes: fixes)
            },
            onShowAirspace: showAirspaceOnMap,
            onShowRoute: showRouteOnMap
        )
        .padPlanSheetPresentation(height: $planSheetHeight)
        .onAppear {
            planSheetHeight = .padPlanShort
            if orbit.zoom < Self.routeOverviewZoom { showRouteOnMap() }
        }
        .pageSheetSizingIfAvailable()
    }

    private func refreshGraphicTfrSelection() {
        if let held = mapHoldSelection {
            mapHoldSelection?.airspaces = controller.airspacesAtPoint(
                latitudeDeg: held.latitudeDeg, longitudeDeg: held.longitudeDeg
            )
        }
        guard let selected = highlightedAirspace, selected.classCode == "TFR" else { return }
        let hits = mapHoldSelection?.airspaces ?? controller.airspacesAtPoint(
            latitudeDeg: selected.centerLat, longitudeDeg: selected.centerLon
        )
        let fresh = hits.first { $0.airspaceKey == selected.airspaceKey }
        highlightedAirspace = fresh
        if selectedHoldAirspaceId != nil { selectedHoldAirspaceId = fresh?.id }
        if inspectedAirspace?.classCode == "TFR" { inspectedAirspace = fresh }
        if fresh == nil { keepAirspaceHighlightOnDismiss = false }
    }

    private func handleInspectedAirspaceDismiss() {
        if !keepAirspaceHighlightOnDismiss {
            highlightedAirspace = nil
        }
        keepAirspaceHighlightOnDismiss = false
    }

    @ViewBuilder
    private func inspectedAirspaceSheetContent(_ air: InspectedAirspace) -> some View {
        PadAirspaceDetailSheet(
            airspace: air,
            onFocusOnMap: { focusedAir in
                keepAirspaceHighlightOnDismiss = true
                showAirspaceOnMap(focusedAir)
            }
        )
        .padInteractiveFplSheetPresentation()
        .pageSheetSizingIfAvailable()
    }

    private func showAirspaceOnMap(_ airspace: InspectedAirspace) {
        highlightedAirspace = airspace
        followMode = .free
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1,
            latitude: airspace.centerLat,
            longitude: airspace.centerLon,
            zoom: 9.8,
            duration: 0.75,
            pitchDeg: 0.0,
            bearingDeg: orbit.bearingDeg
        )
    }

    private func focusSearchNavigationPoint(_ pt: NavigationPoint) {
        followMode = .free
        northLocked = false
        let zoom = pt.kind == .airport ? 12.2 : (pt.kind == .coordinate ? 11.4 : 10.6)
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1,
            latitude: pt.latitudeDeg,
            longitude: pt.longitudeDeg,
            zoom: zoom,
            duration: 0.75,
            pitchDeg: 0.0,
            bearingDeg: orbit.bearingDeg
        )
        if pt.kind == .coordinate {
            let liveSize = viewportSizeBox.size
            let screenCenter = CGPoint(x: max(liveSize.width * 0.5, 240), y: max(liveSize.height * 0.5, 240))
            let nearby = controller.nearbyNavigationCandidates(latitudeDeg: pt.latitudeDeg, longitudeDeg: pt.longitudeDeg)
            let airspaces = controller.airspacesAtPoint(latitudeDeg: pt.latitudeDeg, longitudeDeg: pt.longitudeDeg)
            let hazards = activeBriefingHazardsNear(latitudeDeg: pt.latitudeDeg, longitudeDeg: pt.longitudeDeg)
            withAnimation(.easeOut(duration: 0.14)) {
                mapHoldSelection = MapHoldSelection(
                    screenPoint: screenCenter,
                    latitudeDeg: pt.latitudeDeg,
                    longitudeDeg: pt.longitudeDeg,
                    groundElevationMeters: pt.elevationDatumM,
                    heldPoint: pt,
                    candidates: nearby,
                    airspaces: airspaces,
                    activeHazards: hazards
                )
            }
        } else {
            inspectedWaypoint = pt
        }
    }

    private func inspectSearchedAirspace(_ air: InspectedAirspace) {
        followMode = .free
        keepAirspaceHighlightOnDismiss = false
        highlightedAirspace = air
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1,
            latitude: air.centerLat,
            longitude: air.centerLon,
            zoom: 9.8,
            duration: 0.75,
            pitchDeg: 0.0,
            bearingDeg: orbit.bearingDeg
        )
        inspectedAirspace = air
    }

    private func activeBriefingHazardsNear(latitudeDeg: Double, longitudeDeg: Double) -> [BriefingAttentionItem] {
        guard let items = controller.activeBriefing?.attentionItems else { return [] }
        let radiusM = max(controller.bodyParameters.renderRadiusMeters, 1_000.0)
        return items.filter { item in
            guard let iLat = item.latitudeDeg, let iLon = item.longitudeDeg else { return false }
            let distNm = RouteLegMetrics.between(
                lat1Deg: latitudeDeg, lon1Deg: longitudeDeg,
                lat2Deg: iLat, lon2Deg: iLon,
                radiusMeters: radiusM
            ).distanceNauticalMiles
            return distNm <= 20.0
        }
    }

    private func routeLegDragHudPill(_ hud: RouteLegDragHudState, viewportSize: CGSize) -> some View {
        let clampedX = min(max(hud.screenPoint.x, 110), max(viewportSize.width - 110, 110))
        let clampedY = max(hud.screenPoint.y - 54, 72)
        let longer = String(format: "%.1f NM %@", abs(hud.deltaNm), hud.deltaNm < 0 ? "shorter" : "longer")
        return PadMapNotice {
            VStack(alignment: .leading, spacing: 0) {
                Text("\(hud.fromIdent) to \(hud.toIdent), \(longer)").font(.padDetail.weight(.semibold))
                if let airspace = hud.piercedAirspaceTitle {
                    PadStatusLabel(
                        status: .caution,
                        text: hud.piercedAirspaceAltSummary.map { "\(airspace), \($0)" } ?? airspace
                    )
                }
            }
            .fixedSize()
        }
        .position(x: clampedX, y: clampedY)
    }

    // MARK: - Vertical Profile Focus Navigation

    private func focusOrbitOnProfileFix(
        _ fix: VerticalProfileFixPoint,
        fixes: [VerticalProfileFixPoint]
    ) {
        followMode = .free
        northLocked = false
        var bearing = orbit.bearingDeg
        if let idx = fixes.firstIndex(where: { $0.id == fix.id }) {
            let nextIdx = idx + 1 < fixes.count ? idx + 1 : max(idx - 1, 0)
            if nextIdx != idx {
                let from = idx + 1 < fixes.count ? fix : fixes[nextIdx]
                let to = idx + 1 < fixes.count ? fixes[nextIdx] : fix
                bearing = RouteLegMetrics.between(
                    lat1Deg: from.latitudeDeg,
                    lon1Deg: from.longitudeDeg,
                    lat2Deg: to.latitudeDeg,
                    lon2Deg: to.longitudeDeg,
                    radiusMeters: controller.bodyParameters.renderRadiusMeters
                ).initialBearingTrueDeg
            }
        }
        withAnimation(.easeInOut(duration: 0.25)) {
            orbit = OrbitCameraState(
                latitude: fix.latitudeDeg,
                longitude: fix.longitudeDeg,
                zoom: 12.2,
                pitchDeg: 68.0,
                bearingDeg: bearing
            )
        }
    }

    // MARK: - Pure Transparent Dead-Center Conformal HUD Overlay (`IndicateAppleDisplay`)

    private func transparentConformalHudOverlay(fullScreenSize: CGSize) -> some View {
        let insetX = max(fullScreenSize.width * 0.05, 16.0)
        let insetY = max(fullScreenSize.height * 0.10, 24.0)
        let hudHeight = max(fullScreenSize.height - insetY * 2.0, 1.0)
        let sceneVFovRad = 62.0 * .pi / 180.0
        let hudVFovRad = 2.0 * atan(
            tan(sceneVFovRad * 0.5) * Double(hudHeight / max(fullScreenSize.height, 1.0))
        )

        return TransparentHudOverlay(display: controller.hudDisplay)
            .opacity(hudGlanceFadeOpacity)
            .onChange(of: isSvsGlanceHudActive) { _, _ in
                hudGlanceFadeOpacity = 0.22
                withAnimation(.easeOut(duration: 0.18)) {
                    hudGlanceFadeOpacity = 1.0
                }
            }
            .frame(
                width: max(fullScreenSize.width - insetX * 2.0, 1.0),
                height: hudHeight
            )
            .position(x: fullScreenSize.width * 0.5, y: fullScreenSize.height * 0.5)
            .onAppear {
                controller.setHudFieldOfView(radians: Float(hudVFovRad))
            }
            .onChange(of: hudVFovRad) { _, updated in
                controller.setHudFieldOfView(radians: Float(updated))
            }
    }

    private func plateChip(_ pinned: PinnedMapPlate) -> some View {
        PadMapPlateChip(controller: controller, plate: pinned) { plate in
            presentedPlateRequest = PresentedPlateRequest(
                descriptor: plate.descriptor, procedure: plate.procedure, runwayTransitionIdent: plate.runwayTransitionIdent,
                enrouteOrFeederTransitionIdent: plate.enrouteOrFeederTransitionIdent
            )
        } onReplace: { applyPinnedPlateSelection($0) } onProblem: { showQuickBanner($0) }
    }

    private func applyPinnedPlateSelection(_ pinned: PinnedMapPlate) {
        inspectedWaypoint = nil
        presentedPlateRequest = nil
        isFplSheetPresented = false
        followMode = .free
        primaryMode = .map
        orbit = OrbitCameraState(
            latitude: pinned.centerLatitudeDeg,
            longitude: pinned.centerLongitudeDeg,
            zoom: pinned.descriptor.kind == .airportDiagram ? 13.8 : 10.6,
            pitchDeg: 0.0,
            bearingDeg: 0.0
        )
    }

    /// Puts a briefing delivered by Siri / Shortcuts on the map and flies to its first located item
    /// (design-briefing-map §4.5).
    private func installPendingSiriBriefing() {
        guard let bundle = BriefingIntentCoordinator.shared.consumePendingBundle() else { return }
        controller.applyExternalBriefing(bundle)
        showBriefingOnMap(bundle)
    }

    /// Announces a briefing that is already installed on the controller and, on ground + Map mode,
    /// smoothly 3D-flies to the first guided tour stop and opens the bottom tour strip.
    private func showBriefingOnMap(_ bundle: LeidosBriefingBundle) {
        let located = bundle.attentionItems.filter { $0.hasLocation }
        showQuickBanner("The map shows the briefing, \(bundle.attentionItems.count) items")
        // design-briefing-map §6.3 / §5.3: never pull the pilot out of the view they are using.
        // In SVS the briefing only updates the overlay; in flight the map keeps following ownship.
        guard controller.primaryBody == .earth,
              primaryMode == .map,
              !isOwnshipAirborne else {
            return
        }
        if let firstStop = controller.activeBriefingTour?.stops.first {
            controller.isBriefingTourExpanded = true
            flyToBriefingTourStop(firstStop)
            return
        }
        guard let first = located.first,
              let lat = first.latitudeDeg,
              let lon = first.longitudeDeg else { return }
        followMode = .free
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1,
            latitude: lat,
            longitude: lon,
            zoom: 8.8,
            duration: 1.0,
            pitchDeg: 32.0,
            bearingDeg: 0.0
        )
    }

    /// Farther out than this a route is a dot on the globe.
    private static let routeOverviewZoom = 4.0

    /// Shows the whole route that is being edited above the plan sheet. In flight the map stays with
    /// the aircraft.
    private func showRouteOnMap() {
        guard controller.primaryBody == .earth, !isOwnshipAirborne else { return }
        let places = controller.waypoints(for: controller.activeFplEditingSlot).map {
            (latitudeDeg: $0.latitudeDeg, longitudeDeg: $0.longitudeDeg)
        }
        guard places.count > 1, let framing = MapFraming(
            places: places, width: viewportSizeBox.size.width, height: viewportSizeBox.size.height,
            coveredBottom: PresentationDetent.padPlanShortHeight + layoutContext.safeAreaInsets.bottom
        ) else { return }
        planSheetHeight = .padPlanShort
        primaryMode = .map
        followMode = .free
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1, latitude: framing.latitudeDeg, longitude: framing.longitudeDeg,
            zoom: framing.zoom, duration: 1.0, pitchDeg: 0, bearingDeg: 0
        )
    }

    /// Smoothly frames `stop` on Map (bounds + North-Up for weather/TFR/UAS overviews, or 3D runway close-up).
    private func flyToBriefingTourStop(_ stop: BriefingTourStop) {
        if primaryMode == .svs {
            if let firstId = stop.itemIds.first,
               let item = controller.activeBriefing?.attentionItems.first(where: { $0.id == firstId }) {
                turnSvsView(toward: item)
            }
            return
        }
        guard controller.primaryBody == .earth,
              primaryMode == .map,
              !isOwnshipAirborne else {
            return
        }

        let lat: Double
        let lon: Double
        let boundsZoom: Double?
        if let b = stop.focusBounds, b.count == 4 {
            let minLat = b[0]
            let minLon = b[1]
            let maxLat = b[2]
            let maxLon = b[3]
            lat = 0.5 * (minLat + maxLat)
            lon = 0.5 * (minLon + maxLon)
            let latSpan = max(maxLat - minLat, 0.04)
            let lonSpan = max(maxLon - minLon, 0.04) * max(cos(lat * .pi / 180.0), 0.25)
            let spanDeg = max(latSpan, lonSpan)
            boundsZoom = max(min(log2(150.0 / spanDeg), 12.2), 5.6)
        } else if let sLat = stop.focusLatitudeDeg, let sLon = stop.focusLongitudeDeg {
            lat = sLat
            lon = sLon
            boundsZoom = nil
        } else {
            return
        }

        followMode = .free
        let bearing = stop.forceNorthUp ? 0.0 : (stop.preferredBearingDeg ?? 0.0)
        let (zoom, pitch): (Double, Double) = switch stop.cameraPreset {
        case .runwayDetail:
            (14.5, stop.forceNorthUp ? 0.0 : 52.0)
        case .corridor3D:
            (boundsZoom ?? 10.5, stop.forceNorthUp ? 0.0 : 42.0)
        case .airspaceOverview:
            (boundsZoom ?? max(min(10.8 - log2(max(stop.focusRadiusNm ?? 5.0, 1.5)), 11.2), 7.2), 0.0)
        case .weatherWide:
            (boundsZoom ?? 7.4, 0.0)
        }
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1,
            latitude: lat,
            longitude: lon,
            zoom: zoom,
            duration: 0.95,
            pitchDeg: pitch,
            bearingDeg: bearing
        )
    }

    /// Result-bar / panel model for the active briefing; nil when there is nothing to show.
    private var briefingSummary: BriefingSummary? {
        if controller.isFetchingBriefing { return .fetching() }
        if let bundle = controller.activeBriefing {
            let ends: (String, String)? = if let first = controller.flightPlanWaypoints.first,
                                             let last = controller.flightPlanWaypoints.last,
                                             controller.flightPlanWaypoints.count >= 2 {
                (first.ident, last.ident)
            } else {
                nil
            }
            // `briefingClock` ticks once a minute so the stale state appears without other changes.
            return BriefingSummary(
                bundle: bundle, now: max(briefingClock, Date()), currentRoute: ends,
                itemFilters: controller.briefingItemFilters
            )
        }
        if let error = controller.briefingErrorMessage { return .failed(error) }
        return nil
    }

    /// Items per filter chip, over the whole briefing (info items included, like the panel).
    private var briefingFilterCounts: [BriefingItemFilter: Int] {
        var counts: [BriefingItemFilter: Int] = [:]
        for item in controller.activeBriefing?.attentionItems ?? [] {
            counts[BriefingItemFilter.of(item), default: 0] += 1
        }
        return counts
    }

    private func openBriefingPanel(airport: String?) {
        if let airport, let bundle = controller.activeBriefing {
            briefingFocusGroupId = BriefingSummary(bundle: bundle, now: Date(), currentRoute: nil).groupId(forAirport: airport)
        }
        withAnimation(.easeOut(duration: 0.18)) {
            isLayersPanelExpanded = false
            layersSubmenu = nil
            isBriefingPanelOpen = true
        }
    }

    private func rebriefCurrentRoute() {
        Task { @MainActor in
            if let bundle = await controller.requestCurrentRouteBriefing() {
                showBriefingOnMap(bundle)
            }
        }
    }

    private func startBriefingTourFromPanel() {
        guard let firstStop = controller.activeBriefingTour?.stops.first else { return }
        withAnimation(.easeOut(duration: 0.18)) {
            isBriefingPanelOpen = false
            controller.isBriefingTourExpanded = true
        }
        controller.selectBriefingTourStop(index: 0)
        flyToBriefingTourStop(firstStop)
    }

    private func handleCockpitPromptAction(_ prompt: CockpitFplPhasePrompt) {
        switch prompt {
        case let .sarOverdue(planId, routeTitle, suggestedAirport):
            pendingVfrClosePrompt = PendingVfrClosePrompt(
                planId: planId,
                routeTitle: routeTitle,
                suggestedAirport: suggestedAirport,
                isSarOverdue: true,
                prompt: prompt
            )
        case let .activateVfrOnTakeoff(planId, _):
            Task { @MainActor in
                await activateVfrPlan(planId: planId, prompt: prompt)
            }
        case let .closeVfrOnLanding(planId, routeTitle, suggestedAirport):
            pendingVfrClosePrompt = PendingVfrClosePrompt(
                planId: planId,
                routeTitle: routeTitle,
                suggestedAirport: suggestedAirport,
                isSarOverdue: false,
                prompt: prompt
            )
        case let .atcAmendmentReceived(planId, _, _):
            openStandbyReview(planId: planId)
        case let .unfiledLocalChanges(planId, _, _):
            openIcaoForm(planId: planId)
        case let .sendRouteToPanel(routeSummary):
            _ = controller.sendPlanToPanel()
            showQuickBanner("Sent \(routeSummary) to the panel")
            controller.dismissCockpitFplPrompt(prompt)
        }
    }

    private func findFlightPlanRecord(id planId: String) -> FlightPlanRecord? {
        controller.flightPlanRecords.first(where: { $0.id == planId })
            ?? (controller.activeFlightPlanRecord?.id == planId ? controller.activeFlightPlanRecord : nil)
    }

    private func openIcaoForm(planId: String) {
        if let rec = findFlightPlanRecord(id: planId) {
            controller.activateFlightPlanRecord(rec)
        }
        fplInitialTab = .file
        isFplSheetPresented = true
    }

    private func openStandbyReview(planId: String) {
        if let rec = findFlightPlanRecord(id: planId) {
            controller.activateFlightPlanRecord(rec)
        }
        controller.activeFplEditingSlot = .standby
        controller.showStandbyOnMap = true
        fplInitialTab = .route
        isFplSheetPresented = true
    }

    private func activateVfrPlan(planId: String, prompt: CockpitFplPhasePrompt) async {
        guard let rec = findFlightPlanRecord(id: planId) else {
            openIcaoForm(planId: planId)
            return
        }
        do {
            let nowUnix = Int64(Date().timeIntervalSince1970)
            _ = try await controller.applyFlightPlanLifecycle(
                record: rec,
                action: .activate(departureUtcUnix: nowUnix),
                nowUnix: nowUnix
            )
            controller.dismissCockpitFplPrompt(prompt)
            showQuickBanner("VFR flight plan activated")
        } catch {
            openIcaoForm(planId: planId)
        }
    }

    private func closeVfrPlan(
        planId: String,
        suggestedAirport: String?,
        prompt: CockpitFplPhasePrompt
    ) async {
        guard let rec = findFlightPlanRecord(id: planId) else {
            openIcaoForm(planId: planId)
            return
        }
        do {
            let nowUnix = Int64(Date().timeIntervalSince1970)
            _ = try await controller.applyFlightPlanLifecycle(
                record: rec,
                action: .close(arrivalLocation: suggestedAirport),
                nowUnix: nowUnix
            )
            controller.dismissCockpitFplPrompt(prompt)
            let suffix = suggestedAirport.map { " at \($0)" } ?? ""
            showQuickBanner("VFR flight plan closed\(suffix)")
        } catch {
            openIcaoForm(planId: planId)
        }
    }

    /// §5.3: highlight the item on the map; on the ground also fly there (a smooth camera flight),
    /// in flight never move the map away from ownship.
    private func selectBriefingItem(_ item: BriefingAttentionItem) {
        controller.selectBriefingItem(item.id)
        if primaryMode == .svs {
            turnSvsView(toward: item)
            return
        }
        // Many airport notices have no position of their own; the map then goes to their stop.
        let stop = controller.activeBriefingTour?.stops.first { $0.itemIds.contains(item.id) }
        guard primaryMode == .map, !isOwnshipAirborne,
              let lat = item.latitudeDeg ?? stop?.focusLatitudeDeg,
              let lon = item.longitudeDeg ?? stop?.focusLongitudeDeg else { return }
        followMode = .free
        let zoom = item.geometry?.closedPolygonRingLonLat() != nil ? max(min(orbit.zoom, 10.5), 9.0) : max(orbit.zoom, 10.5)
        // The middle of the map that the panel leaves free.
        let covered = isSidePanelOpen ? layoutContext.leadingChromePadding + PadBriefingPanel.width(in: layoutContext) : 0
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1, latitude: lat,
            longitude: OrbitCameraState.longitude(lon, movedLeftBy: covered / 2, zoom: zoom), zoom: zoom
        )
    }

    /// The item an airport badge stands for (its worst NOTAM).
    private func briefingBadgeItem(airport: String) -> BriefingAttentionItem? {
        guard let bundle = controller.activeBriefing else { return nil }
        let key = BriefingGeoJsonBuilder.airportKey(airport)
        let badge = BriefingGeoJsonBuilder.airportBadges(
            items: bundle.attentionItems,
            visibleGroups: controller.briefingVisibleCategories,
            itemFilters: controller.briefingItemFilters
        ).first { BriefingGeoJsonBuilder.airportKey($0.airport) == key }
        return badge.flatMap { b in bundle.attentionItems.first { $0.id == b.itemId } }
    }

    /// SVS never switches to the 2D map (§6.3): turn the view toward the item instead. The camera
    /// spring animates the turn. In flight this only turns the pilot's look, the aircraft view stays.
    private func turnSvsView(toward item: BriefingAttentionItem) {
        guard let vp = controller.svsViewpoint,
              let lat = item.latitudeDeg, let lon = item.longitudeDeg else { return }
        let leg = RouteLegMetrics.between(
            lat1Deg: vp.latitudeDeg, lon1Deg: vp.longitudeDeg, lat2Deg: lat, lon2Deg: lon
        )
        var yaw = leg.initialBearingTrueDeg - vp.headingDeg
        yaw = (yaw + 540).truncatingRemainder(dividingBy: 360) - 180
        let distM = max(leg.distanceMeters, 50)
        // Look down toward the item from a few hundred metres up; never more than 30° down.
        let pitch = -min(atan2(300, distM) * 180 / .pi, 30)
        svsLookOffset.look(yawDeg: yaw, pitchDeg: pitch)
    }

    /// Ownship is flying (valid GNSS ground vector above taxi speed). In flight a briefing must not
    /// take the map away from ownship (design-briefing-map §5.3).
    private var isOwnshipAirborne: Bool {
        controller.isOwnshipAirborne
    }

    /// The leg is set up on the map, so nothing else may cover it.
    private func clearMapForCrossing() {
        isFplSheetPresented = false
        inspectedWaypoint = nil
        mapHoldSelection = nil
        legInsertSelection = nil
        pinnedLegDropPreview = nil
        isLayersPanelExpanded = false
        layersSubmenu = nil
        primaryMode = .map
    }

    /// The point goes to the middle of what the card leaves free, and the leg fits there from whatever
    /// direction it comes.
    private func showCrossing(of target: FlightPlanWaypoint, legNm: Double, beside card: CGRect) {
        let size = viewportSizeBox.size
        let dockTop = size.height - layoutContext.safeAreaInsets.bottom - layoutContext.bottomChromePadding
            - dockHeight - 8
        let below = CGRect(x: 0, y: card.maxY, width: size.width, height: max(dockTop - card.maxY, 0))
        let right = CGRect(x: card.maxX, y: 0, width: max(size.width - card.maxX, 0), height: dockTop)
        let free = min(below.width, below.height) > min(right.width, right.height) ? below : right
        guard let view = controller.mapView(
            of: target, legNm: legNm, legPoints: max(min(free.width, free.height) * 0.4, 60),
            rightPoints: free.midX - size.width / 2, downPoints: free.midY - size.height / 2,
            mapBearingDeg: orbit.bearingDeg
        ) else { return }
        followMode = .free
        mapFlyRequest = MapFlyRequest(
            id: (mapFlyRequest?.id ?? 0) &+ 1,
            latitude: view.latitudeDeg,
            longitude: view.longitudeDeg,
            zoom: view.zoom,
            duration: 0.75,
            pitchDeg: 0,
            bearingDeg: orbit.bearingDeg
        )
    }

    private func showQuickBanner(_ message: String) {
        bannerText = message
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 4_500_000_000)
            if bannerText == message {
                bannerText = nil
            }
        }
    }

    @ViewBuilder
    private func hotspotCalloutCard(icao: String, label: String, csText: String) -> some View {
        PadMapNotice {
            VStack(alignment: .leading, spacing: PadStyle.Space.tight) {
                PadStatusLabel(status: .caution, text: icao.isEmpty ? "Hot spot \(label)" : "\(icao) hot spot \(label)")
                if !csText.isEmpty { Text(csText).font(.padNote).foregroundStyle(.secondary) }
            }
        } actions: {
            Button { inspectedHotspot = nil } label: { Image(systemName: "xmark").frame(width: 32) }
                .accessibilityLabel("Dismiss")
        }
        .frame(maxWidth: 480)
    }

    private func statusToast(_ message: String) -> some View {
        PadMapNotice {
            Text(message).font(.padDetail)
        } actions: {
            Button { bannerText = nil } label: { Image(systemName: "xmark").frame(width: 32) }
                .accessibilityLabel("Dismiss")
        }
    }

    private func signInSheet(_ offer: PadSignInOffer) -> some View {
        PadSignInSheet(
            settings: offer.settings, relyingPartyId: offer.relyingPartyId, oidc: offer.oidc,
            failure: offer.failure, onSignedIn: { controller.reloadUserFilingStore() }
        )
        .presentationDetents([.large])
        .presentationDragIndicator(.visible)
    }

    private func rememberSignInAnswer() {
        hasDeclinedSignIn = BriefingSettingsStore().oidcSession?.isSignedIn != true
    }

    private func attemptLaunchPasskeySignInIfNeeded() async {
        guard !hasCheckedLaunchSignIn else { return }
        hasCheckedLaunchSignIn = true
        let store = BriefingSettingsStore()
        guard let settings = store.oidcSettings() else { return }
        await OidcSignOutService().retryPendingRevocation(for: settings)
        try? await Task.sleep(for: .milliseconds(350))
        guard !isModalSheetPresented, let oidc = store.oidcSession else { return }
        let relyingPartyId = store.oidcRelyingPartyId()
        let outcome = await launchAuthCoordinator.attemptLaunchSignIn(
            settings: settings,
            relyingPartyId: relyingPartyId,
            into: oidc
        )
        guard !isModalSheetPresented else { return }
        switch outcome {
        case .signedIn:
            hasDeclinedSignIn = false
            controller.reloadUserFilingStore()
        case let .showSignInScreen(failure, _):
            // A passkey that did not work is news, also for a pilot who said "Not now" before.
            guard !hasDeclinedSignIn || failure != nil else { return }
            signInOffer = PadSignInOffer(
                settings: settings, relyingPartyId: relyingPartyId, oidc: oidc, failure: failure
            )
        }
    }
}

/// Non-reactive box for live full-screen canvas dimensions read on demand by search bbox / focus
/// without invalidating `PadCockpitView.body` on every pixel during interactive window resize.
private final class PadViewportSizeBox {
    var size: CGSize = CGSize(width: 1194, height: 834)
}

private struct PendingVfrClosePrompt: Identifiable {
    let id = UUID()
    let planId: String
    let routeTitle: String
    let suggestedAirport: String?
    let isSarOverdue: Bool
    let prompt: CockpitFplPhasePrompt
}

private struct PadSignInOffer: Identifiable {
    let id = UUID()
    let settings: OidcSettings
    let relyingPartyId: String?
    let oidc: OidcSession
    let failure: String?
}

private extension View {
    @ViewBuilder
    func pageSheetSizingIfAvailable() -> some View {
        if #available(iOS 18.0, *) {
            self.presentationSizing(.page)
        } else {
            self
        }
    }
}

/// Which item the briefing PDF viewer should open at (nil = start).
struct BriefingPdfRequest: Identifiable {
    let id = UUID()
    let item: BriefingAttentionItem?
}
