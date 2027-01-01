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
    /// What the card on the map is about.
    @Binding var mapVisit: PadMapVisit?
    @Binding var bannerText: String?
    var fplInitialQuery: String = ""
    @Binding var fplInitialTab: PadPlanTab

    @State private var effectiveZoom: Double = 1.55
    @State private var preferredFollowOrientation: MapFollowMode = .northUp
    @State private var routeLegDragHud: RouteLegDragHudState?
    @State private var isMapSearchExpanded: Bool = false
    /// What is looked at in the plan sheet.
    @State private var planInspection: PadPlanInspection?
    /// Whether the plan opens to be edited, with the cursor in its route.
    @State private var isPlanOpenedToEdit = true
    /// Non-reactive live canvas size box so resize never invalidates `PadCockpitView.body` per pixel.
    @State private var viewportSizeBox = PadViewportSizeBox()
    @State private var planPlace = PadSheetOnMap()
    @State private var isPlanTall = false
    @State private var cardPlace = PadSheetOnMap()
    @State private var isCardTall = false
    /// Whether the middle of the map is the middle of what the card leaves free. It stays where it is as long as
    /// the card does not cover what it is about.
    @State private var isCardRoomMade = false
    /// Length of the leg that is set up over a point.
    @State private var crossingLegNm: Double?
    /// What the map was last moved to show, or shows already.
    @State private var shownPlaces: [MapPlace] = []
    /// The map when it last lay still.
    @State private var restingMap = PadSheetOverMap()
    /// Quantized responsive layout context injected into HUD chrome and floating panels.
    @State private var layoutContext = PadLayoutContext()
    @State private var dockHeight = PadMetrics.buttonSize
    @State private var inspectedHotspot: (icao: String, label: String, csText: String)?
    @State private var dismissedGaps: PadChartDataGaps?
    @State private var isBriefingPanelOpen = false
    @State private var briefingFocusGroupId: String?
    @State private var briefingClock = Date()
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
    @State private var mapCamera = PadMapCamera()
    @State private var routeEditNotice: PadRouteEditNotice?
    @State private var pointTools = PadPointTools()

    /// Conformal HUD is strictly a 1st-person cockpit (`SVS -> FPV`) boresight instrument;
    /// exiting `SVS` or switching to `Chase` never leaves HUD symbology over the map.
    private var isConformalHudVisible: Bool {
        primaryMode == .svs && svsSubMode == .fpv && showHudOverlay
    }

    /// The dock goes away while a sheet stands where it is.
    private var isModalSheetPresented: Bool {
        isFplSheetPresented || isCardOpen || isPageOpen || presentedPlateRequest != nil
            || (isLayersPanelExpanded && layoutContext.isCompact)
    }

    /// A page of its own, which hides the map.
    private var isPageOpen: Bool {
        isReceiverSheetPresented || isDownloadsSheetPresented || isAccountSheetPresented || signInOffer != nil
    }

    // MARK: - What the pilot looks at

    /// One card shows whatever is looked at on the map, and the briefing while there is nothing else.
    private var isCardOpen: Bool {
        !isFplSheetPresented && ((mapVisit != nil && primaryMode == .map) || (isBriefingOpen && isBriefingInCard))
    }

    /// On the map, or in the plan while that is open.
    private var visit: PadMapVisit? { isFplSheetPresented ? planInspection?.visit : mapVisit }

    private var lookedAt: PadMapSubject? { visit?.subject }

    private var isBriefingOpen: Bool {
        isBriefingPanelOpen && briefingSummary.map { $0.state != .fetching } == true
    }

    /// Where the window is too small for a panel of its own.
    private var isBriefingInCard: Bool { layoutContext.isCompact || layoutContext.isPlanBesideMap }

    private func closeBriefing() {
        controller.selectBriefingItem(nil)
        withAnimation(.easeOut(duration: 0.18)) { isBriefingPanelOpen = false }
    }

    private var cardActions: PadMapSubjectActions {
        PadMapSubjectActions(
            visit: $mapVisit,
            moveMap: { move in
                // The card uncovers the map.
                isCardTall = false
                isCardRoomMade = true
                mapCamera.move(to: move)
            },
            showPlate: { presentedPlateRequest = $0 }, pinPlate: applyPinnedPlateSelection, say: showQuickBanner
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
    }

    /// Charts and data that enabled layers need but that are out of date or not downloaded.
    /// Gone after "not now" until something else is missing.
    private var shownChartDataGaps: PadChartDataGaps? {
        chartDataGaps == dismissedGaps || isSidePanelOpen ? nil : chartDataGaps
    }

    private var isSidePanelOpen: Bool { isBriefingOpen && !isBriefingInCard }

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
            .environment(pointTools)
            .onChange(of: pointTools.crossing) { _, crossing in showCrossingCard(crossing) }
            .onChange(of: mapVisit) { _, visit in
                if case .crossing = visit?.subject { return }
                pointTools.endCrossing()
            }
            .onChange(of: primaryMode) { _, mode in
                if mode != .map { mapVisit = nil }
            }
            .onChange(of: controller.primaryBody) { _, _ in mapVisit = nil }
            .onChange(of: controller.graphicTfrRevision) { _, _ in refreshGraphicTfrSelection() }
    }

    @ViewBuilder
    private var coreCockpitBase: some View {
        ZStack {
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
                        camera: mapCamera,
                        showHudOverlay: $showHudOverlay,
                        effectiveZoom: $effectiveZoom,
                        hudWidth: hudWidth(onScreenOfWidth: fullGeo.size.width),
                        onCanvasInteraction: {
                            if inspectedHotspot != nil {
                                inspectedHotspot = nil
                            }
                            closeMapPanels()
                        },
                        onTapBlankMap: {
                            if inspectedHotspot != nil {
                                inspectedHotspot = nil
                            }
                            mapVisit = nil
                            planInspection = nil
                            closeMapPanels()
                        },
                        onMapLongPress: { latitude, longitude, elevation in
                            closeMapPanels()
                            inspect(.spot(controller.heldSpot(
                                latitudeDeg: latitude, longitudeDeg: longitude, elevationM: elevation
                            )))
                        },
                        pinnedLegDropPreview: lookedAt?.bentLeg,
                        selectedPlace: visit?.selectedPlace,
                        onRouteLegDragChanged: { hud in
                            routeLegDragHud = hud
                        },
                        onRouteLegDrop: { leg in
                            closeMapPanels()
                            inspect(.insertion(controller.insertion(into: leg)))
                        },
                        inspectedAirspaceOutlineGeoJson: lookedAt?.outlinedAirspace?.outlineGeoJson,
                        onTapNavPoint: { pt in
                            inspectedHotspot = nil
                            closeMapPanels()
                            inspect(.point(pt))
                        },
                        onTapHotspot: { icao, label, csText in
                            mapVisit = nil
                            closeMapPanels()
                            withAnimation(.easeOut(duration: 0.14)) { inspectedHotspot = (icao, label, csText) }
                        },
                        onTapBriefingAirport: { airport in
                            mapVisit = nil
                            openBriefingPanel(airport: airport)
                            // Select the badge's worst item: highlights it and animates the view
                            // there (SVS: turns the look; map: flies on the ground).
                            if let item = briefingBadgeItem(airport: airport) {
                                selectBriefingItem(item)
                            }
                        }
                    )

                    if primaryMode == .map, let dragHud = routeLegDragHud {
                        routeLegDragHudPill(dragHud, viewportSize: fullGeo.size)
                            .allowsHitTesting(false)
                    }

                    // Traffic & ownship symbology are drawn synchronously inside `MTKView` (`PadTrafficOverlayUIView`)
                    // on the exact Metal frame transaction so rapid tilt/2D-3D switching has zero temporal skew.

                }
                .onAppear {
                    viewportSizeBox.size = fullGeo.size
                    startOnRoute()
                }
                .onChange(of: fullGeo.size) { _, newSize in viewportSizeBox.size = newSize }
                .onBarPlacesChange { places in
                    withAnimation(layoutContext.barPlaces == nil ? nil : .snappy) { layoutContext.barPlaces = places }
                }
            }
            .ignoresSafeArea()

            // The map buttons or the SVS perspective stack at the trailing edge.
            // In `.compact`, these stack cleanly below Row 2 inside the unified top chrome so banners
            // never overlap them.
            if let column = layoutContext.sideColumn {
                trailingMapOrSvsControls
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                    .padding(.top, column.top)
                    .padding(.trailing, column.trailing)
                    .ignoresSafeArea()
            } else if !layoutContext.isCompact {
                trailingMapOrSvsControls
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                    .padding(.top, layoutContext.topChromePadding + PadMetrics.buttonSize + PadMetrics.controlSpacing)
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
                        .padDockButton()
                    }
                    .buttonStyle(.plain)
                    .padMapTone(mapCamera)
                }

                if shouldShowMissedApproachPill {
                    Button("Fly the missed approach", systemImage: "arrow.up.right") {
                        controller.activateMissedApproach()
                    }
                    .buttonStyle(.borderedProminent)
                    .buttonBorderShape(.capsule)
                    .controlSize(.large)
                }

                if isConformalHudVisible {
                    PadBaroDial(controller: controller)
                        .padMapTone(mapCamera)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                }

                PadTimeOnTargetBar(controller: controller, tools: pointTools)

                PadDockBar(
                    controller: controller, primaryMode: $primaryMode, camera: mapCamera,
                    isPlanPresented: $isFplSheetPresented, isReceiverPresented: $isReceiverSheetPresented
                )
                .padMapTone(mapCamera)
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { dockHeight = $0 }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
            .padding(.leading, layoutContext.leadingChromePadding)
            .padding(.trailing, layoutContext.bottomTrailingChromePadding)
            .padding(.bottom, layoutContext.bottomChromePadding)
            .opacity(isModalSheetPresented ? 0.0 : 1.0)
            .allowsHitTesting(!isModalSheetPresented)
            .animation(.easeOut(duration: 0.16), value: isModalSheetPresented)

            // The briefing in a large window. In a small one it is in the card on the map.
            if isSidePanelOpen {
                briefingPanel(isInSheet: false)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                .padding(.top, layoutContext.topChromePadding + PadMetrics.buttonSize + PadMetrics.controlSpacing)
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
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                .padding(.top, layoutContext.topChromePadding + PadMetrics.buttonSize + PadMetrics.controlSpacing)
                .padding(.leading, layoutContext.leadingChromePadding)
                .padding(
                    .trailing,
                    layoutContext.trailingChromePadding
                        + (layoutContext.sideColumn == nil ? PadMetrics.mapButtonSize + PadMetrics.controlSpacing : 0)
                )
                .transition(.scale(scale: 0.92, anchor: .topTrailing).combined(with: .opacity))
            }

            // Unified Top Chrome: Row 1 (`Search` + optional chip + `Map | SVS`)
            // and Row 2 (Briefing bar, pack invalidation, toasts, hotspot callout) cleanly stacked below Row 1.
            // In `.compact`, the trailing map/SVS controls flow directly beneath Row 2 so wide banners
            // never overlap them.
            ZStack(alignment: .top) {
                VStack(spacing: 8) {
                    if hasTopSecondaryChrome {
                        topSecondaryChrome
                            .padding(.horizontal, layoutContext.isCompact ? 0 : (PadMetrics.buttonSize + 16))
                            .opacity(isTopSecondaryChromeCovered ? 0.0 : 1.0)
                            .allowsHitTesting(!isTopSecondaryChromeCovered)
                            .accessibilityHidden(isTopSecondaryChromeCovered)
                    }

                    if layoutContext.isCompact, layoutContext.sideColumn == nil {
                        HStack {
                            Spacer(minLength: 0)
                            trailingMapOrSvsControls
                        }
                        .opacity(isMapSearchExpanded ? 0.0 : 1.0)
                        .allowsHitTesting(!isMapSearchExpanded)
                    }
                }
                .padding(.top, PadMetrics.buttonSize + 8)
                .padding(.leading, max(layoutContext.leadingChromePadding, leadingEdgeBesideSheet))
                .padding(.trailing, layoutContext.trailingChromePadding)

                topPrimaryRow
                    .padMapTone(mapCamera)
                    .padding(.leading, max(
                        layoutContext.leadingChromePadding + layoutContext.topRowLeadingExtraPadding,
                        leadingEdgeBesideSheet
                    ))
                    .padding(.trailing, layoutContext.trailingChromePadding)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .padding(.top, layoutContext.topChromePadding)
            .animation(.spring(response: 0.28, dampingFraction: 0.86), value: isMapSearchExpanded)
            .animation(.spring(response: 0.30, dampingFraction: 0.84), value: isLayersPanelExpanded)
        }
        .background {
            // Non-ignoring GeometryReader strictly for reading real reactive SwiftUI safeAreaInsets & window size.
            GeometryReader { safeProxy in
                Color.clear
                    .onChange(of: PadLayoutContext(safeProxy).quantized(step: 8), initial: true) { _, context in
                        guard context.size.width > 0, context.size.height > 0 else { return }
                        let barPlaces = layoutContext.barPlaces
                        layoutContext = context
                        layoutContext.barPlaces = barPlaces
                        // In a narrow window the panels are sheets too, and two that are asked for at once
                        // push each other away without end.
                        if context.isCompact, isPageOpen {
                            isLayersPanelExpanded = false
                            isBriefingPanelOpen = false
                        }
                    }
            }
        }
        .background {
            // The keyboard is left out: the map is seen again only when it is gone.
            GeometryReader { proxy in
                Color.clear
                    .onChange(of: proxy.safeAreaInsets, initial: true) { _, insets in
                        viewportSizeBox.safeAreaInsets = insets
                    }
            }
            .ignoresSafeArea(.keyboard)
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
        .onChange(of: layers.ground(on: controller.primaryBody, isOutlook: primaryMode == .svs), initial: true) {
            mapCamera.note(ground: $1)
        }
    }

    // MARK: - Coordinated Top Chrome (Row 1 + Row 2)

    @ViewBuilder
    private var topPrimaryRow: some View {
        let fillsRowWithSearch = layoutContext.isCompact && isMapSearchExpanded
        let hideModeSwitcherForSearch = isMapSearchExpanded
            && (layoutContext.isCompact || layoutContext.availableWidth < 720)
        let showChipsInPrimaryRow = layoutContext.tier == .regular && !isMapSearchExpanded

        HStack(alignment: .top, spacing: 8) {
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

            if !fillsRowWithSearch {
                Spacer(minLength: 4)
            }

            if !hideModeSwitcherForSearch {
                PadPrimaryModeSwitcher(
                    controller: controller,
                    primaryMode: $primaryMode,
                    svsLookOffset: $svsLookOffset,
                    northLocked: $northLocked,
                    orbit: $orbit,
                    camera: mapCamera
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
            camera: mapCamera,
            showHudOverlay: $showHudOverlay,
            layers: layers,
            isLayersPanelExpanded: $isLayersPanelExpanded
        )
        .padMapTone(mapCamera)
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

    private var visiblePlanPrompt: CockpitFplPhasePrompt? {
        guard let prompt = controller.activeCockpitFplPrompt else { return nil }
        if case .sendRouteToPanel = prompt, controller.panelSendWarning != nil { return nil }
        return prompt
    }

    private var hasTopSecondaryChrome: Bool {
        let hasNonRegularChip = layoutContext.tier != .regular
            && ((primaryMode == .map && controller.pinnedMapPlate != nil) || primaryMode == .svs)
        return hasNonRegularChip
            || visiblePlanPrompt != nil
            || controller.panelStatus.receiver.linkNotice != nil
            || controller.panelRouteProblem != nil
            || controller.panelSendWarning != nil
            || controller.waitingForPanel
            || controller.canUndoPanelClear
            || showsRadarTimeline
            || shouldShowBriefingResultBar
            || shownChartDataGaps != nil
            || controller.panelStatus.panelGuidance.text != nil
            || bannerText != nil
            || inspectedHotspot != nil
            || routeEditNotice != nil
    }

    /// Search and the layers stand where the notices are, and in a narrow window a card leaves the map no room for
    /// them. The notices come back when these are closed.
    private var isTopSecondaryChromeCovered: Bool {
        isMapSearchExpanded || (isLayersPanelExpanded && !layoutContext.isCompact)
            || (isCardOpen && layoutContext.isCompact)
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
            if let prompt = visiblePlanPrompt {
                PadPlanPrompt(prompt: prompt) {
                    handleCockpitPromptAction(prompt)
                } onDismiss: {
                    withAnimation(.snappy) { controller.dismissCockpitFplPrompt(prompt) }
                }
            }
            if let notice = routeEditNotice, primaryMode == .map {
                PadRouteEditPrompt(notice: notice) { places in
                    routeEditNotice = followMode == .free
                        ? nil : .away(followMode, zoom: mapCamera.zoom, pitchDeg: mapCamera.pitchDeg)
                    shownPlaces = places
                    if let move = move(toShow: places) { mapCamera.move(to: move) }
                } onReturn: { mode, zoom, pitchDeg in
                    routeEditNotice = nil
                    followMode = mode
                    mapCamera.move(to: PadMapCameraMove(zoom: zoom, pitchDeg: pitchDeg))
                } onDismiss: {
                    routeEditNotice = nil
                }
                .transition(.blurReplace.combined(with: .opacity))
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
            if let notice = controller.panelStatus.receiver.linkNotice {
                PadMapNotice { PadStatusLabel(status: .caution, text: notice) }
            }
            PadPanelRouteNotice(controller: controller)
            if let guidance = controller.panelStatus.panelGuidance.text {
                PadMapNotice {
                    Text(guidance).font(.padDetail).minimumScaleFactor(0.8)
                        .foregroundStyle(controller.panelStatus.panelGuidance.stale ? PadTheme.disabled : PadTheme.plan)
                } actions: {
                    EmptyView()
                }
            }
            if let banner = bannerText, banner != controller.panelStatus.panelGuidance.text {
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
        .onChange(of: controller.lastAutoSyncedBanner) { previous, current in
            if current == nil, bannerText == previous { bannerText = nil }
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
            guard expanded else { return }
            if isLayersPanelExpanded {
                withAnimation(.easeOut(duration: 0.16)) {
                    isLayersPanelExpanded = false
                    layersSubmenu = nil
                }
            }
            // On the keyboard a card would stand over what the search finds.
            if isCardOpen, !isSheetBesideMap { mapVisit = nil }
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
        .task(id: PadShownChange(what: controller.routeEditRevision, isMapSeen: isMapSeen)) {
            // What comes in one go is one edit, and the new point is on the sheet before the map moves.
            do { try await Task.sleep(for: Self.moveDelay) } catch { return }
            let size = viewportSizeBox.size
            showOnMap(controller.takeRouteEditPlaces(under: mapCover, width: size.width, height: size.height))
        }
        .task(id: PadShownChange(what: controller.procedurePreview, isMapSeen: isMapSeen)) {
            guard isMapSeen else { return }
            do { try await Task.sleep(for: Self.moveDelay) } catch { return }
            showOnMap(controller.procedurePreviewPlaces)
        }
        .task(id: routeEditNotice) {
            guard case .elsewhere = routeEditNotice else { return }
            do { try await Task.sleep(for: .seconds(15)) } catch { return }
            routeEditNotice = nil
        }
        .animation(.easeOut(duration: 0.25), value: routeEditNotice)
        .onChange(of: followMode) { _, mode in
            if mode != .free { routeEditNotice = nil }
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

    private func withModalSheets(_ base: some View) -> some View {
        withSheets(base, on: .map)
        .sheet(isPresented: $isFplSheetPresented, onDismiss: {
            fplInitialTab = .route
            isPlanOpenedToEdit = true
        }, content: fplSheetContent)
        .sheet(isPresented: cardBinding, content: cardSheet)
        .onChange(of: sheetOverMap.cover) { _, cover in mapCamera.setCover(cover) }
        .task(id: sheetOverMap) { await keepInSight() }
        .task(id: PadSubjectOnMap(subject: lookedAt, legNm: crossingLegNm, map: lookedAtMap)) { await showLookedAt() }
        .onChange(of: isFplSheetPresented) { _, isPresented in
            if isPresented {
                mapVisit = nil
                if isBriefingInCard { isBriefingPanelOpen = false }
            } else {
                planInspection = nil
            }
        }
        .onChange(of: isCardOpen) { _, isOpen in
            if !isOpen { (isCardTall, isCardRoomMade) = (false, false) }
        }
        .background(
            Color.clear
                .sheet(item: $signInOffer, onDismiss: rememberSignInAnswer, content: signInSheet)
        )
    }

    /// iPadOS holds back what is asked for behind an open sheet until that is closed, and then it would come up
    /// unasked. So everything opens over whatever is in front.
    private enum SheetHost { case map, card, plan }

    private var sheetHost: SheetHost { isFplSheetPresented ? .plan : isCardOpen ? .card : .map }

    private func binding(_ isAsked: Binding<Bool>, on host: SheetHost) -> Binding<Bool> {
        Binding {
            isAsked.wrappedValue && sheetHost == host
        } set: { isPresented in
            if sheetHost == host { isAsked.wrappedValue = isPresented }
        }
    }

    private func binding<Item>(_ item: Binding<Item?>, on host: SheetHost) -> Binding<Item?> {
        Binding {
            sheetHost == host ? item.wrappedValue : nil
        } set: { asked in
            if sheetHost == host { item.wrappedValue = asked }
        }
    }

    private func withSheets(_ content: some View, on host: SheetHost) -> some View {
        content
        .sheet(isPresented: binding(layersSheetBinding, on: host), content: layersSheet)
        .sheet(isPresented: binding($isBriefingStopDetailOpen, on: host), content: briefingStopSheet)
        .sheet(isPresented: binding($isBriefingAssistantOpen, on: host), content: briefingAssistantSheet)
        .sheet(isPresented: binding($isReceiverSheetPresented, on: host)) {
            PadReceiverAndDatumSheet(controller: controller).padPageSheet()
        }
        .sheet(isPresented: binding($isDownloadsSheetPresented, on: host)) {
            PadDataDownloadsSheet(controller: controller).padPageSheet()
        }
        .sheet(isPresented: binding($isAccountSheetPresented, on: host)) {
            PadBriefingCredentialSheet(controller: controller).padPageSheet()
        }
        .fullScreenCover(item: binding($briefingPdfRequest, on: host)) { req in
            if let data = controller.activeBriefing?.pdfData {
                PadBriefingPdfViewer(pdfData: data, item: req.item) { briefingPdfRequest = nil }
            }
        }
        .fullScreenCover(item: binding($presentedPlateRequest, on: host)) { req in
            PadProcedurePlateViewerSheet(
                controller: controller,
                request: req,
                onPinnedToMap: { pinned in
                    applyPinnedPlateSelection(pinned)
                }
            )
        }
        .modifier(PadVfrCloseAlert(prompt: binding($pendingVfrClosePrompt, on: host)) { request in
            Task { @MainActor in
                await closeVfrPlan(
                    planId: request.planId, suggestedAirport: request.suggestedAirport, prompt: request.prompt
                )
            }
        } onOpenForm: { openIcaoForm(planId: $0.planId) })
    }

    /// The layers where the window is too narrow for a panel at their button.
    private var layersSheetBinding: Binding<Bool> {
        Binding {
            isLayersPanelExpanded && layoutContext.isCompact
        } set: { isPresented in
            guard !isPresented else { return }
            isLayersPanelExpanded = false
            layersSubmenu = nil
        }
    }

    private var cardBinding: Binding<Bool> {
        Binding {
            isCardOpen
        } set: { isPresented in
            guard !isPresented else { return }
            mapVisit = nil
            if isBriefingInCard, isBriefingPanelOpen { closeBriefing() }
        }
    }

    private func cardSheet() -> some View {
        withSheets(
            PadMapCardSheet(
                controller: controller, visit: mapVisit, isBriefingShown: isBriefingOpen, actions: cardActions,
                onShowLeg: { crossingLegNm = $0 }
            ) { briefingPanel(isInSheet: true) },
            on: .card
        )
        .padMapSheetPlace(
            isBesideMap: isSheetBesideMap, shortHeight: cardShortHeight, coveredTop: coveredTop,
            isTall: $isCardTall, place: $cardPlace
        )
    }

    @ViewBuilder
    private func briefingStopSheet() -> some View {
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
            .padSheetHeights([.medium, .large])
            .pageSheetSizingIfAvailable()
            .presentationDragIndicator(.visible)
        }
    }

    private func briefingAssistantSheet() -> some View {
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
        .padSheetHeights([.medium, .large])
        .pageSheetSizingIfAvailable()
        .presentationDragIndicator(.visible)
    }

    private func fplSheetContent() -> some View {
        let plan = PadPlanSheet(
            controller: controller,
            layers: $layers,
            primaryMode: $primaryMode,
            camera: mapCamera,
            isTall: $isPlanTall,
            inspection: $planInspection,
            initialDraftQuery: fplInitialQuery,
            onBriefingLoaded: { bundle in
                showBriefingOnMap(bundle)
            },
            onInspectPlate: { presentedPlateRequest = $0 },
            onPinnedPlateToMap: { pinned in
                applyPinnedPlateSelection(pinned)
            },
            onFocusProfileFix: { fix, fixes in
                focusOrbitOnProfileFix(fix, fixes: fixes)
            },
            onShowRoute: showRouteOnMap,
            tab: fplInitialTab,
            startsTyping: isPlanOpenedToEdit
        )
        return withSheets(plan, on: .plan)
            .sheet(isPresented: Binding { isBriefingOpen && isBriefingInCard } set: { if !$0 { closeBriefing() } }) {
                briefingPanel(isInSheet: true)
                    .padSheetHeights([.medium, .large])
                    .presentationDragIndicator(.visible)
                    .presentationBackground(PadTheme.background.opacity(0.95))
            }
            .padMapSheetPlace(
                isBesideMap: isSheetBesideMap, shortHeight: planShortHeight, coveredTop: coveredTop,
                isTall: $isPlanTall, place: $planPlace
            )
            .onAppear {
                isPlanTall = false
                if orbit.zoom < Self.routeOverviewZoom { showRouteOnMap() }
            }
    }

    /// The panel of layers where the window is too narrow for it to float.
    private func layersSheet() -> some View {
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
        .padSheetHeights([.medium, .large])
        .presentationDragIndicator(.visible)
        .presentationBackground(PadTheme.background.opacity(0.95))
    }

    @ViewBuilder
    private func briefingPanel(isInSheet: Bool) -> some View {
        if let summary = briefingSummary {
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
                onSelect: { item in
                    isCardTall = false
                    selectBriefingItem(item)
                },
                onOpenPdf: controller.activeBriefing?.pdfData == nil ? nil : { item in
                    briefingPdfRequest = BriefingPdfRequest(item: item)
                },
                isPdfLoading: controller.isFetchingBriefingPdf,
                onClose: closeBriefing,
                isPresentedInSheet: isInSheet,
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
                    closeBriefing()
                    showQuickBanner("Briefing removed")
                }
            )
        }
    }

    private func refreshGraphicTfrSelection() {
        mapVisit = mapVisit?.withPresentRestrictions(controller)
        if let visit = planInspection?.visit {
            planInspection = visit.withPresentRestrictions(controller).map(PadPlanInspection.visit)
        }
    }

    // MARK: - Looking at something on the map

    private func focusSearchNavigationPoint(_ pt: NavigationPoint) {
        let zoom = pt.kind == .airport ? 12.2 : (pt.kind == .coordinate ? 11.4 : 10.6)
        inspect(pt.kind == .coordinate ? .spot(controller.heldSpot(at: pt)) : .point(pt))
        isCardRoomMade = true
        mapCamera.move(to: PadMapCameraMove(latitudeDeg: pt.latitudeDeg, longitudeDeg: pt.longitudeDeg, zoom: zoom))
    }

    private func inspectSearchedAirspace(_ air: InspectedAirspace) {
        inspect(.airspace(air))
        isCardRoomMade = true
        mapCamera.move(to: PadMapCameraMove(
            latitudeDeg: air.centerLat, longitudeDeg: air.centerLon, zoom: PadMapCameraMove.airspaceZoom
        ))
    }

    /// Opens the card of what is tapped or found. While the plan is open it opens there.
    private func inspect(_ subject: PadMapSubject) {
        if isFplSheetPresented {
            planInspection = .visit(PadMapVisit(subject))
            isPlanTall = false
        } else {
            mapVisit = PadMapVisit(subject)
            isCardTall = false
        }
    }

    /// What opens at the top of the map, or over it, makes room for what is tapped there.
    private func closeMapPanels() {
        if isMapSearchExpanded {
            withAnimation(.spring(response: 0.25, dampingFraction: 0.88)) { isMapSearchExpanded = false }
        }
        if isLayersPanelExpanded {
            withAnimation(.easeOut(duration: 0.16)) {
                isLayersPanelExpanded = false
                layersSubmenu = nil
            }
        }
    }

    /// The card shows what is being set up over a point, and gives the way back to where it was asked for.
    private func showCrossingCard(_ crossing: PadPointTools.Crossing?) {
        crossingLegNm = nil
        guard let crossing else {
            controller.endCrossingPreview()
            if case .crossing = mapVisit?.subject { mapVisit = nil }
            return
        }
        let visit = isFplSheetPresented ? nil : mapVisit
        isFplSheetPresented = false
        closeMapPanels()
        primaryMode = .map
        mapVisit = visit?.going(to: .crossing(crossing)) ?? PadMapVisit(.crossing(crossing))
        isCardTall = false
        isCardRoomMade = true
    }

    /// The map moves only when the card, or an edge, hides what the card is about. A map that follows the aircraft
    /// goes on doing so.
    private func showLookedAt() async {
        guard primaryMode == .map, let subject = lookedAt, let sheet = sheetOnMap, sheet.isLaidOut else { return }
        if sheet.window != viewportSizeBox.size {
            do { try await Task.sleep(for: Self.layoutDelay) } catch { return }
        }
        if case let .crossing(crossing) = subject {
            if let crossingLegNm { showCrossing(of: crossing.target, legNm: crossingLegNm) }
            return
        }
        guard followMode == .free else {
            isCardRoomMade = true
            return
        }
        guard let place = subject.place, !isSeen(place, beside: sheet) else { return }
        isCardRoomMade = true
        mapCamera.move(to: PadMapCameraMove(place: place))
    }

    /// Whether the map shows a place beside the sheet once it lies still.
    private func isSeen(_ place: MapPlace, beside sheet: PadSheetOnMap) -> Bool {
        let size = viewportSizeBox.size
        let projector = GlobeOrbitProjector(
            viewport: size, orbit: mapCamera.settledView(from: orbit),
            bodyRadiusM: controller.bodyParameters.renderRadiusMeters, middleOffset: sheetOverMap.cover.middleOffset
        )
        guard let point = projector.project(
            latDeg: place.latitudeDeg, lonDeg: place.longitudeDeg, elevationM: max(orbit.centerElevationMeters, 0)
        ) else { return false }
        var cover = coverUnderSheet
        guard !isSheetBesideMap else {
            return MapOpening(width: size.width, height: size.height, cover: cover).shows(point)
        }
        // A sheet from below may leave the map free at its sides.
        let top = size.height - cover.bottom
        cover.bottom = viewportSizeBox.safeAreaInsets.bottom
        return MapOpening(width: size.width, height: size.height, cover: cover).shows(
            point, besides: CGRect(x: sheet.left, y: top, width: sheet.right - sheet.left, height: size.height - top)
        )
    }

    private func routeLegDragHudPill(_ hud: RouteLegDragHudState, viewportSize: CGSize) -> some View {
        let clampedX = min(max(hud.screenPoint.x, 110), max(viewportSize.width - 110, 110))
        let clampedY = max(hud.screenPoint.y - 54, 72)
        let longer = String(format: "%.1f NM %@", abs(hud.deltaNm), hud.deltaNm < 0 ? "shorter" : "longer")
        return PadMapNotice {
            VStack(alignment: .leading, spacing: 0) {
                Text("\(hud.fromIdent) to \(hud.toIdent), \(longer)").font(.padDetail.weight(.semibold))
                if let airspace = hud.airspace {
                    PadStatusLabel(
                        status: airspace.severity.status,
                        text: "\(airspace.name), \(PadAirspaceWords.continued(airspace.altitudeSummary))"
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
        var bearing = mapCamera.bearingDeg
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
        mapCamera.move(to: PadMapCameraMove(
            latitudeDeg: fix.latitudeDeg, longitudeDeg: fix.longitudeDeg, zoom: 12.2, bearingDeg: bearing, pitchDeg: 68
        ))
    }

    /// The display stays in the middle, where the view ahead is, and its instruments clear of the buttons in the
    /// side column. They leave a twentieth of its width free at either side.
    private func hudWidth(onScreenOfWidth width: CGFloat) -> CGFloat {
        let widest = width - 2 * max(width * 0.05, 16)
        guard let column = layoutContext.sideColumn else { return max(widest, 1) }
        return max(min(widest, (width - 2 * column.width) / 0.9), 1)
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
        mapVisit = nil
        presentedPlateRequest = nil
        isFplSheetPresented = false
        primaryMode = .map
        mapCamera.move(to: PadMapCameraMove(
            latitudeDeg: pinned.centerLatitudeDeg, longitudeDeg: pinned.centerLongitudeDeg,
            zoom: pinned.descriptor.kind == .airportDiagram ? 13.8 : 10.6, bearingDeg: 0
        ))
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
        mapCamera.move(to: PadMapCameraMove(
            latitudeDeg: lat, longitudeDeg: lon, zoom: 8.8, bearingDeg: 0.0, pitchDeg: 32.0
        ))
    }

    // MARK: - The route on the map

    /// Farther out than this a route is a dot on the globe.
    private static let routeOverviewZoom = 4.0

    /// Begins with the plan that was open last in view. The map has not been drawn yet, so nothing moves.
    private func startOnRoute() {
        _ = controller.takeRouteEditPlaces()
        let places = controller.flightPlanWaypoints.map(MapPlace.init)
        guard controller.primaryBody == .earth, let view = view(showing: places) else { return }
        shownPlaces = places
        followMode = .free
        orbit = OrbitCameraState(
            latitude: view.latitudeDeg, longitude: view.longitudeDeg, zoom: view.zoom, pitchDeg: 0, bearingDeg: 0
        )
    }

    /// Shows the whole route that is being edited above the plan sheet, north up.
    private func showRouteOnMap() {
        let places = controller.waypoints(for: controller.activeFplEditingSlot).map(MapPlace.init)
        guard places.count > 1, let move = move(toShow: places) else { return }
        isPlanTall = false
        primaryMode = .map
        shownPlaces = places
        mapCamera.move(to: move)
    }

    /// Where the plan stands, or the card.
    private var sheetOnMap: PadSheetOnMap? { isFplSheetPresented ? planPlace : isCardOpen ? cardPlace : nil }

    private var isSheetBesideMap: Bool {
        var layout = layoutContext
        if let window = sheetOnMap?.window { layout.size = window }
        return layout.isPlanBesideMap
    }

    private var hasSheetRoom: Bool { isFplSheetPresented || (isCardOpen && isCardRoomMade) }

    /// What decides how much of the map the sheet leaves free.
    private var sheetOverMap: PadSheetOverMap { overMap(hasSheetRoom ? coverUnderSheet : MapCover()) }

    /// The same for a card that the map has not made room for.
    private var lookedAtMap: PadSheetOverMap { overMap(coverUnderSheet) }

    private func overMap(_ cover: MapCover) -> PadSheetOverMap {
        PadSheetOverMap(window: sheetOnMap?.window ?? layoutContext.size, laidOut: layoutContext.size, cover: cover)
    }

    /// Longer than each of the steps in which iPadOS lays out a window that is folded, unfolded or turned.
    private static let layoutDelay = Duration.milliseconds(400)

    /// The map shows what it showed when the plan or its keyboard comes to lie over it, or the window changes.
    /// A new window waits until it lies still, because on the way there the plan can cover all of the map.
    private func keepInSight() async {
        if sheetOverMap.isOfOtherWindow(than: restingMap) {
            do { try await Task.sleep(for: Self.layoutDelay) } catch { return }
        }
        let before = restingMap.opening
        restingMap = sheetOverMap
        restingMap.size = viewportSizeBox.size
        let opening = restingMap.opening
        guard isFplSheetPresented, opening.showsLess(than: before), primaryMode == .map, followMode == .free,
              controller.primaryBody == .earth, !isOwnshipAirborne,
              let view = FlightPlanRustBridge.mapView(
                  keeping: shownPlaces, in: opening, before: before, now: mapCamera.destination(from: orbit)
              ) else { return }
        mapCamera.move(to: Self.move(to: view))
    }

    /// Short enough that the map answers an edit at once.
    private static let moveDelay = Duration.milliseconds(100)

    /// Shows what an edit is about when the map does not show it already. In flight that is a tap away.
    private func showOnMap(_ places: [MapPlace]) {
        guard primaryMode == .map, controller.primaryBody == .earth, !places.isEmpty else { return }
        guard var move = move(toShow: places, unlessInView: true) else {
            shownPlaces = places
            if case .elsewhere = routeEditNotice { routeEditNotice = nil }
            return
        }
        guard !isOwnshipAirborne else {
            routeEditNotice = .elsewhere(places)
            return
        }
        shownPlaces = places
        move.isUnasked = true
        mapCamera.move(to: move)
    }

    /// Flat and north up, the way a route is read, whichever way the map lay before.
    private func move(toShow places: [MapPlace], unlessInView: Bool = false) -> PadMapCameraMove? {
        view(showing: places, unlessInView: unlessInView).map(Self.move)
    }

    private static func move(to view: MapViewpoint) -> PadMapCameraMove {
        PadMapCameraMove(
            latitudeDeg: view.latitudeDeg, longitudeDeg: view.longitudeDeg, zoom: view.zoom, bearingDeg: 0
        )
    }

    private func view(showing places: [MapPlace], unlessInView: Bool = false) -> MapViewpoint? {
        let size = viewportSizeBox.size
        return FlightPlanRustBridge.mapView(
            showing: places, width: size.width, height: size.height, cover: mapCover,
            now: unlessInView ? mapCamera.destination(from: orbit) : nil
        )
    }

    /// Whether the plan and its keyboard leave anything to be seen of the map.
    private var isMapSeen: Bool {
        let size = viewportSizeBox.size
        return mapCover.leavesMap(width: size.width, height: size.height)
    }

    /// Where the controls at the top begin when a sheet stands beside the map.
    private var leadingEdgeBesideSheet: CGFloat {
        coveredLeft > 0 ? coveredLeft - layoutContext.safeAreaInsets.leading + PadMetrics.controlSpacing : 0
    }

    /// The controls at the top, and the sheet at the bottom or at the left. Without a sheet the map keeps its middle
    /// in the middle of the screen, and what the bar at the bottom covers is left free at the top as well.
    private var mapCover: MapCover {
        if hasSheetRoom { return coverUnderSheet }
        let edge = max(coveredTop, coveredBottom + 8)
        return MapCover(top: edge, bottom: edge)
    }

    private var coverUnderSheet: MapCover {
        MapCover(top: coveredTop, left: coveredLeft, bottom: coveredBottom, right: coveredRight)
    }

    /// The search bar, and below it a notice.
    private var coveredTop: CGFloat {
        layoutContext.topChromePadding + 2 * PadMetrics.buttonSize + 8 + viewportSizeBox.safeAreaInsets.top
    }

    private var coveredLeft: CGFloat { isSheetBesideMap ? sheetOnMap?.right ?? 0 : 0 }

    private var coveredRight: CGFloat { layoutContext.sideColumn?.width ?? 0 }

    /// How much of the map a sheet covers from the bottom, or the dock where there is none.
    private var coveredBottom: CGFloat {
        let edge = viewportSizeBox.safeAreaInsets.bottom
        guard let sheet = sheetOnMap else { return layoutContext.bottomChromePadding + dockHeight + edge }
        let height = isSheetBesideMap ? 0 : isFplSheetPresented ? planShortHeight : cardShortHeight
        return height + max(edge, sheet.keyboardHeight)
    }

    /// Shows the route with its field and what that finds. On a phone the map buttons need the room above.
    private var planShortHeight: CGFloat { layoutContext.cardStrip == nil ? 400 : cardShortHeight }

    private var cardShortHeight: CGFloat {
        let window: CGFloat = sheetOnMap?.window?.height ?? layoutContext.size.height
        return MapCardHeight.short(
            inWindowOf: window, safeBottom: viewportSizeBox.safeAreaInsets.bottom,
            buttonsBottom: layoutContext.isCompact
                ? layoutContext.sideColumn.map { Double($0.top + PadMapButtons.fullHeight) } : nil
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
        mapCamera.move(to: PadMapCameraMove(
            latitudeDeg: lat, longitudeDeg: lon, zoom: zoom, bearingDeg: bearing, pitchDeg: pitch
        ))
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
        case .sendRouteToPanel:
            let result = controller.sendRouteToPanel(controller.panelTransferMode)
            if result.status == .caution, controller.panelSendWarning == nil {
                showQuickBanner(result.text)
            }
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
        isPlanOpenedToEdit = false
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
        if isCardOpen { isCardRoomMade = true }
        // The middle of the map that the panel leaves free. The camera knows of the room for a card.
        let covered = isSidePanelOpen ? layoutContext.leadingChromePadding + PadBriefingPanel.width(in: layoutContext) : 0
        mapCamera.move(to: PadMapCameraMove(
            latitudeDeg: lat, longitudeDeg: OrbitCameraState.longitude(lon, movedLeftBy: covered / 2, zoom: zoom), zoom: zoom, bearingDeg: 0
        ))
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

    /// The point goes to the middle of what the card leaves free, and the leg fits there from whatever
    /// direction it comes.
    private func showCrossing(of target: FlightPlanWaypoint, legNm: Double) {
        let size = viewportSizeBox.size
        let free = MapOpening(width: size.width, height: size.height, cover: coverUnderSheet).free
        guard let view = controller.mapView(
            of: target, legNm: legNm, legPoints: max(min(free.width, free.height) * 0.4, 60),
            rightPoints: 0, downPoints: 0, mapBearingDeg: orbit.bearingDeg
        ) else { return }
        mapCamera.move(to: PadMapCameraMove(
            latitudeDeg: view.latitudeDeg, longitudeDeg: view.longitudeDeg, zoom: view.zoom
        ))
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
        .padSheetHeights([.large])
        .presentationDragIndicator(.visible)
    }

    private func rememberSignInAnswer() {
        hasDeclinedSignIn = BriefingSettingsStore().oidcSession?.isSignedIn != true
    }

    private func attemptLaunchPasskeySignInIfNeeded() async {
        guard !hasCheckedLaunchSignIn, !ProcessInfo.processInfo.arguments.contains("--offline") else { return }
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
    var safeAreaInsets = EdgeInsets()
}

/// A change for the map to show, once anything of the map is seen.
private struct PadShownChange<What: Equatable>: Equatable {
    let what: What
    let isMapSeen: Bool
}

/// The plan or a card over the map, in one window.
private struct PadSheetOverMap: Equatable {
    var window = CGSize.zero
    /// The window that the map is laid out for. While a sheet covers all of the map, that is the one before.
    var laidOut = CGSize.zero
    var cover = MapCover()
    /// Of the map, known once it lies still.
    var size = CGSize.zero

    var opening: MapOpening { MapOpening(width: size.width, height: size.height, cover: cover) }

    func isOfOtherWindow(than other: PadSheetOverMap) -> Bool {
        window != other.window || laidOut != other.laidOut
    }
}

/// What the map has to show beside the open card.
private struct PadSubjectOnMap: Equatable {
    let subject: PadMapSubject?
    let legNm: Double?
    let map: PadSheetOverMap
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

/// Asks before a flight plan is closed with Flight Service.
private struct PadVfrCloseAlert: ViewModifier {
    @Binding var prompt: PendingVfrClosePrompt?
    let onClose: (PendingVfrClosePrompt) -> Void
    let onOpenForm: (PendingVfrClosePrompt) -> Void

    func body(content: Content) -> some View {
        content.alert(
            prompt?.isSarOverdue == true ? "Close Overdue VFR Flight Plan?" : "Close VFR Flight Plan?",
            isPresented: Binding { prompt != nil } set: { if !$0 { prompt = nil } }, presenting: prompt
        ) { request in
            Button(request.suggestedAirport.map { "Close at \($0)" } ?? "Close VFR Plan", role: .destructive) {
                onClose(request)
            }
            Button("Open ICAO Form") { onOpenForm(request) }
            Button("Cancel", role: .cancel) {}
        } message: { request in
            if let airport = request.suggestedAirport {
                Text("Report arrival for \(request.routeTitle) at \(airport) with Flight Service?")
            } else {
                Text("Close active VFR flight plan \(request.routeTitle) with Flight Service?")
            }
        }
    }
}

private extension View {
    /// A page that is not about the map: over the middle of it, as high as the window.
    func padPageSheet() -> some View {
        padSheetHeights([.large]).pageSheetSizingIfAvailable().presentationDragIndicator(.visible)
    }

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
