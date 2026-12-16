import SwiftUI
import FlightDeckKit

/// Bottom EFB Flight Plan & `Sokoly` GCS command bar (matching `Pilotage` iPadOS placement
/// and `Sokoly-App` control-lease + `AvionicsColorSystem` human-factors semantics), hidden automatically
/// when a modal planner sheet is open.
struct PadBottomFplGcsBar: View {
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var orbit: OrbitCameraState
    @Binding var isFplSheetPresented: Bool
    @Binding var isReceiverSheetPresented: Bool
    /// Called with the bundle after a successful Brief tap so the cockpit can frame it on the map.
    var onBriefingLoaded: (LeidosBriefingBundle) -> Void = { _ in }
    @State private var isCredentialSheetPresented = false

    var body: some View {
        PadGlassContainer(spacing: 10) {
            VStack(spacing: 8) {
                if controller.isPreviewingTrack {
                    kmlScrubberStrip
                }
                mainDockRow
            }
        }
        .frame(maxWidth: 1080)
    }

    // MARK: - Main Bottom Bar Row (Receiver Link | Route Progression & Metrics | Live Telemetry)

    private var mainDockRow: some View {
        let own = controller.latestFrame?.ownship
        let summary = controller.compactFlightPlanSummary(from: own)
        let datumTag = controller.celestialBody.altitudeDatumTag
        let altText: String = {
            guard let altM = own?.altitudeMslM else { return "----" }
            if controller.primaryBody == .earth {
                return String(format: "%.0f FT", altM * 3.28084)
            } else {
                return String(format: "%.0f M", altM)
            }
        }()

        return HStack(spacing: 10) {
            Button {
                isReceiverSheetPresented = true
            } label: {
                HStack(spacing: 5) {
                    Circle()
                        .fill(linkStatusColor)
                        .frame(width: 7, height: 7)
                    Image(systemName: linkStatusSymbol)
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                    Text(linkStatusLabel)
                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                        .foregroundStyle(.primary)
                }
                .padding(.horizontal, 4)
                .padding(.vertical, 2)
            }
            .padGlassPillButtonStyle()
            .accessibilityLabel("Avionics Receiver and Sensor Link")

            Button {
                isFplSheetPresented = true
            } label: {
                minimizedFplStripContent(summary: summary)
                    .padding(.horizontal, 4)
                    .padding(.vertical, 1)
            }
            .padGlassPillButtonStyle()
            .accessibilityLabel("Open Flight Plan and GCS Drawer")

            if summary.hasRoute, controller.primaryBody == .earth, !controller.isPreviewingTrack {
                briefButton
            }

            HStack(spacing: 12) {
                telemetryItem(
                    label: "GS",
                    value: own?.groundSpeedKt.map { String(format: "%.0f KT", $0) } ?? "---"
                )
                telemetryItem(
                    label: "ALT (\(datumTag))",
                    value: altText
                )
                telemetryItem(
                    label: "TRK",
                    value: (own?.groundTrackTrueDeg ?? own?.trueHeadingDeg)
                        .map { String(format: "%03.0f°", $0) } ?? "---°"
                )
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
            .padLiquidGlassCapsule(interactive: false)
        }
    }

    /// Fetches a Leidos route briefing for the current flight plan; hazards land on the map through
    /// `briefingOverlayRevision` (design-briefing-map §4.9).
    private var briefButton: some View {
        Button {
            // Passkey-only build and nobody signed in: open the account page instead of failing.
            if BriefingSettingsStore().needsSignIn {
                isCredentialSheetPresented = true
                return
            }
            Task { @MainActor in
                if let bundle = await controller.requestCurrentRouteBriefing() {
                    onBriefingLoaded(bundle)
                }
            }
        } label: {
            HStack(spacing: 5) {
                if controller.isFetchingBriefing {
                    ProgressView()
                        .controlSize(.mini)
                } else {
                    // A document, not a warning triangle: the button fetches a briefing, it is not an alert.
                    Image(systemName: controller.activeBriefing == nil ? "doc.text" : "doc.text.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.secondary)
                }
                Text("Brief")
                    .font(.system(size: 12, weight: .bold, design: .monospaced))
                    .foregroundStyle(.primary)
            }
            .padding(.horizontal, 4)
            .padding(.vertical, 2)
        }
        .padGlassPillButtonStyle()
        .disabled(controller.isFetchingBriefing)
        .contextMenu {
            if controller.activeBriefing != nil {
                Button {
                    controller.setBriefingOverlayVisible(!controller.briefingOverlayVisible)
                } label: {
                    Label(
                        controller.briefingOverlayVisible ? "Hide briefing on map" : "Show briefing on map",
                        systemImage: controller.briefingOverlayVisible ? "eye.slash" : "eye"
                    )
                }
                Button(role: .destructive) {
                    controller.clearActiveBriefing()
                } label: {
                    Label("Clear briefing", systemImage: "xmark.circle")
                }
            }
            Button {
                isCredentialSheetPresented = true
            } label: {
                Label(BriefingSettingsStore().deviceCredentialsEnabled ? "Briefing credential…" : "Account…",
                      systemImage: BriefingSettingsStore().deviceCredentialsEnabled ? "key" : "person.crop.circle")
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .openBriefingCredentialPage)) { _ in
            isCredentialSheetPresented = true
        }
        .onReceive(NotificationCenter.default.publisher(for: .briefingSignInRequired)) { _ in
            isCredentialSheetPresented = true
        }
        .sheet(isPresented: $isCredentialSheetPresented) {
            PadBriefingCredentialSheet()
                .presentationDetents([.large])
        }
        .accessibilityLabel("Get Flight Service briefing for this route")
    }

    @ViewBuilder
    private func minimizedFplStripContent(summary: CompactFlightPlanSummary) -> some View {
        HStack(spacing: 8) {
            if controller.isPreviewingTrack, !controller.kmlPlayback.route.isEmpty {
                Text(controller.kmlPlayback.route)
                    .font(.system(size: 12.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(.primary)
                    .lineLimit(1)
            } else if summary.hasRoute, let current = summary.currentIdent {
                HStack(spacing: 5) {
                    if let orig = summary.originIdent {
                        Text(orig)
                            .font(.system(size: 12, weight: .bold, design: .monospaced))
                            .foregroundStyle(summary.hasSequencedGapAfterOrigin ? .secondary : .primary)
                        Text(summary.hasSequencedGapAfterOrigin ? "⋯" : "▸")
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .foregroundStyle(summary.hasSequencedGapAfterOrigin ? Color.secondary : PadFplPalette.activeLeg)
                    }

                    // Active GPS `TO` waypoint in vivid FAA Avionics Magenta with crisp white ink.
                    HStack(spacing: 3) {
                        if summary.originIdent == nil || summary.hasSequencedGapAfterOrigin {
                            Text("▸")
                                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        }
                        Text(current)
                            .font(.system(size: 12, weight: .heavy, design: .monospaced))
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 2.5)
                    .background(Color(.sRGB, red: 0.72, green: 0.12, blue: 0.74, opacity: 1.0), in: Capsule())
                    .overlay(Capsule().strokeBorder(PadFplPalette.activeLeg, lineWidth: 1))
                    .foregroundStyle(.white)

                    if let next = summary.nextIdent {
                        Text("→")
                            .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(.secondary)
                        Text(next)
                            .font(.system(size: 12, weight: .bold, design: .monospaced))
                            .foregroundStyle(PadTheme.value)
                    }

                    if let dest = summary.destinationIdent {
                        Text("⋯")
                            .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(.secondary)
                        Text(dest)
                            .font(.system(size: 12, weight: .bold, design: .monospaced))
                            .foregroundStyle(PadTheme.value)
                    }

                    if let rwy = summary.runwayBadge {
                        Text("RW\(rwy)")
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(PadTheme.control, in: Capsule())
                            .overlay(Capsule().strokeBorder(PadFplPalette.plannedRoute.opacity(0.65), lineWidth: 0.8))
                            .foregroundStyle(PadFplPalette.plannedRoute)
                    }
                }
                .lineLimit(1)
                .minimumScaleFactor(0.85)
            } else {
                HStack(spacing: 5) {
                    Image(systemName: "point.bottomleft.forward.to.arrow.triangle.scurvepath.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(PadFplPalette.plannedRoute)
                    Text("Plan Route")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.secondary)
                }
            }

            Spacer(minLength: 4)

            if summary.hasRoute {
                HStack(spacing: 9) {
                    if let brg = summary.bearingTrueDeg {
                        fplMiniMetric(
                            label: summary.usesLiveGroundSpeed ? "BRG" : "CRS",
                            value: String(format: "%03.0f°", brg),
                            tint: PadFplPalette.activeLeg
                        )
                    }
                    if let legNm = summary.legDistanceNm {
                        let distStr: String = {
                            if summary.hasRemainingLegsBeyondCurrent, let remNm = summary.remainingDistanceNm {
                                return "\(Self.formatCompactNm(legNm))/\(Self.formatCompactNm(remNm)) NM"
                            }
                            return "\(Self.formatCompactNm(legNm)) NM"
                        }()
                        fplMiniMetric(label: "DIST", value: distStr, tint: .primary)
                    }
                    if let ete = summary.eteFormatted {
                        fplMiniMetric(label: "ETE", value: ete, tint: .primary)
                    }
                    if let fuel = summary.fuelRequiredGal {
                        let fuelStr = fuel < 10.0
                            ? String(format: "%.1fG", fuel)
                            : String(format: "%.0fG", fuel)
                        fplMiniMetric(label: "FUEL", value: fuelStr, tint: .primary)
                    }
                }
            }

            Text(gcsAuthorityShortBadge)
                .font(.system(size: 9, weight: .heavy, design: .monospaced))
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(gcsAuthorityBackground, in: Capsule())
                .foregroundStyle(gcsAuthorityColor)

            Image(systemName: "chevron.up")
                .font(.system(size: 9.5, weight: .bold))
                .foregroundStyle(.secondary)
        }
    }

    private func fplMiniMetric(label: String, value: String, tint: Color) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(label)
                .font(.system(size: 7.5, weight: .bold, design: .monospaced))
                .foregroundStyle(.secondary)
            Text(value)
                .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                .foregroundStyle(tint)
                .lineLimit(1)
        }
    }

    private static func formatCompactNm(_ nm: Double) -> String {
        if nm < 10.0 {
            return String(format: "%.1f", nm)
        }
        return String(format: "%.0f", nm)
    }

    // MARK: - Integrated KML / GPX Preview Scrubber Row

    private var kmlScrubberStrip: some View {
        let kml = controller.kmlPlayback
        return HStack(spacing: 10) {
            Text("PREVIEW")
                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(PadFplPalette.plannedRoute.opacity(0.18), in: Capsule())
                .foregroundStyle(PadFplPalette.plannedRoute)

            Button {
                controller.setKmlPlayback(
                    paused: !kml.paused,
                    speedMultiplier: max(kml.speedMultiplier, 0.5)
                )
            } label: {
                Image(systemName: kml.paused ? "play.fill" : "pause.fill")
                    .font(.caption.bold())
                    .frame(width: 26, height: 22)
            }
            .buttonStyle(.borderedProminent)
            .tint(kml.paused ? PadFplPalette.confirmed : PadFplPalette.plannedRoute)
            .controlSize(.mini)

            Slider(
                value: Binding(
                    get: { kml.progressFraction },
                    set: { frac in controller.seekKml(fraction: frac) }
                ),
                in: 0.0...1.0
            )
            .tint(PadFplPalette.plannedRoute)

            Text("\(formatDuration(kml.elapsedSeconds))/\(formatDuration(kml.durationSeconds))")
                .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                .foregroundStyle(.primary)
                .frame(width: 82, alignment: .trailing)

            ForEach([Float(1), Float(2), Float(5), Float(10), Float(20)], id: \.self) { spd in
                let selected = abs(kml.speedMultiplier - spd) < 0.1
                Button("\(Int(spd))×") {
                    controller.setKmlPlayback(paused: kml.paused, speedMultiplier: spd)
                }
                .buttonStyle(.bordered)
                .controlSize(.mini)
                .tint(selected ? PadFplPalette.plannedRoute : .secondary)
                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
            }

            Button {
                controller.closeKmlPreview()
                primaryMode = .map
                orbit = .wholeGlobeDefault
            } label: {
                Image(systemName: "xmark.circle.fill")
                    .foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close Track Preview")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .padLiquidGlassCapsule(interactive: true)
    }

    private var linkStatusColor: Color {
        if controller.isPreviewingTrack { return PadFplPalette.plannedRoute }
        if controller.isGarminAccessoryConnected || controller.isConnextConnected || controller.isGdl90Listening || controller.internetAdsbEnabled {
            return PadFplPalette.confirmed
        }
        let st = controller.panelStatus
        if (st.panelTracks + st.hardwareAdsbTracks + st.internetAdsbTracks) > 0 {
            return PadFplPalette.confirmed
        }
        switch controller.gcsState.receiverFamily {
        case .wifiGdl90, .usbAdsBStub, .sokolyGcsTcp: return PadFplPalette.caution
        }
    }

    private var linkStatusSymbol: String {
        if controller.isGarminAccessoryConnected || controller.panelStatus.panelTracks > 0 {
            return "antenna.radiowaves.left.and.right.circle.fill"
        }
        if controller.internetAdsbEnabled || controller.panelStatus.internetAdsbTracks > 0 {
            return "network"
        }
        return controller.gcsState.receiverFamily.symbolName
    }

    private var linkStatusLabel: String {
        let st = controller.panelStatus
        var activeTags: [String] = []
        if controller.isGarminAccessoryConnected || controller.isConnextConnected || st.panelTracks > 0 {
            activeTags.append("PNL")
        }
        if controller.isGdl90Listening || st.hardwareAdsbTracks > 0 {
            activeTags.append("GDL")
        }
        if controller.internetAdsbEnabled || st.internetAdsbTracks > 0 {
            activeTags.append("NET")
        }
        if !activeTags.isEmpty {
            let shownCount = max(st.totalTracks - st.omittedOwnshipTracks, 0)
            let countBadge = (st.visibleTracks > 0 && st.visibleTracks < shownCount)
                ? "\(st.visibleTracks)/\(shownCount)"
                : "\(shownCount)"
            return "\(activeTags.joined(separator: "+")) · \(countBadge)"
        }
        return controller.gcsState.receiverFamily.badgeLabel
    }

    private var gcsAuthorityShortBadge: String {
        if controller.isPreviewingTrack { return "REPLAY" }
        if controller.gcsState.canActuate(isKmlPreview: false) {
            let armTag = controller.gcsState.armTelegraphArmed ? "ARM" : "SAFE"
            return "LEASE · \(armTag)"
        }
        return "OBS"
    }

    private var gcsAuthorityColor: Color {
        if controller.isPreviewingTrack { return PadFplPalette.plannedRoute }
        if controller.gcsState.canActuate(isKmlPreview: false) {
            return controller.gcsState.armTelegraphArmed ? PadFplPalette.caution : PadFplPalette.confirmed
        }
        return .secondary
    }

    private var gcsAuthorityBackground: Color {
        if controller.isPreviewingTrack { return PadFplPalette.plannedRoute.opacity(0.18) }
        if controller.gcsState.canActuate(isKmlPreview: false) {
            return (controller.gcsState.armTelegraphArmed ? PadFplPalette.caution : PadFplPalette.confirmed).opacity(0.20)
        }
        return PadFplPalette.surfaceWell
    }

    private func telemetryItem(label: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label)
                .font(.system(size: 8.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(.secondary)
            Text(value)
                .font(.system(size: 12, weight: .bold, design: .monospaced))
                .foregroundStyle(.primary)
        }
    }

    private func formatDuration(_ sec: Double) -> String {
        let total = max(Int(sec.rounded()), 0)
        return String(format: "%02d:%02d", total / 60, total % 60)
    }
}

enum PadFplSheetTab: String, CaseIterable, Identifiable {
    case route = "Route & NavLog"
    case profile = "Profile"
    var id: String { rawValue }
}

/// Interactive EFB Flight Plan bubble editor + Typed NavLog + Embedded Vertical Profile + Destination 3D Runway + `Sokoly` GCS sheet.
struct PadFplAndGcsSheet: View {
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var orbit: OrbitCameraState
    var initialDraftQuery: String = ""
    var initialTab: PadFplSheetTab = .route
    var onInspectPlate: (PresentedPlateRequest) -> Void = { _ in }
    var onPinnedPlateToMap: ((PinnedMapPlate) -> Void)? = nil
    var onInspectWaypointDetails: ((NavigationPoint) -> Void)? = nil
    var onFocusProfileFix: ((VerticalProfileFixPoint, [VerticalProfileFixPoint]) -> Void)? = nil
    @Environment(\.dismiss) private var dismiss
    @State private var selectedTab: PadFplSheetTab = .route
    @State private var profileSlice: CorridorProfileSlice = CorridorProfileSlice()
    @State private var editedNavLogWaypointItem: EditedRouteWaypointItem?
    @State private var focusedProcedureAirport: String?
    @State private var inlineDetailsWaypoint: NavigationPoint?
    @State private var isPilotSheetPresented = false
    @State private var isVehicleSheetPresented = false
    @State private var isPlanListSheetPresented = false
    @State private var filingDraftRecord: FlightPlanRecord?
    @State private var isAccountSheetPresented = false

    var body: some View {
        NavigationStack {
            ScrollViewReader { scrollProxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        Picker("Flight Plan View", selection: $selectedTab) {
                            ForEach(PadFplSheetTab.allCases) { tab in
                                Text(tab.rawValue).tag(tab)
                            }
                        }
                        .pickerStyle(.segmented)

                        if selectedTab == .profile {
                            embeddedProfileSection
                        } else {
                            PadRouteFlowEditor(
                                controller: controller,
                                primaryMode: $primaryMode,
                                orbit: $orbit,
                                initialDraftQuery: initialDraftQuery,
                                onInspectPlate: onInspectPlate,
                                onPinnedPlateToMap: { pinned in
                                    focusCameraOnPinnedPlate(pinned)
                                    dismiss()
                                },
                                onInspectWaypointDetails: { pt in
                                    inlineDetailsWaypoint = pt
                                },
                                onFocusAirportProcedures: { airportCode in
                                    focusedProcedureAirport = airportCode
                                    withAnimation(.easeInOut(duration: 0.22)) {
                                        scrollProxy.scrollTo("proceduresPickerAnchor", anchor: .top)
                                    }
                                }
                            )

                            if controller.primaryBody == .earth {
                                cruisePerformanceStrip
                                PadProcedurePickerCard(
                                    controller: controller,
                                    focusedAirportCode: $focusedProcedureAirport,
                                    onInspectPlate: onInspectPlate,
                                    onPinnedPlateToMap: { pinned in
                                        focusCameraOnPinnedPlate(pinned)
                                        dismiss()
                                    }
                                )
                                .id("proceduresPickerAnchor")
                            }

                            if !controller.flightPlanWaypoints.isEmpty {
                                routeNavLogSection
                            }

                            if controller.primaryBody == .earth {
                                destinationRunwaySection
                            }

                            corridorBookmarksSection
                            sokolyGcsControlSection
                        }
                    }
                    .padding(16)
                }
            }
            .onAppear {
                selectedTab = initialTab
                profileSlice = controller.corridorProfileSlice(cruiseAltitudeFt: controller.plannedCruiseAltitudeFt)
            }
            .onChange(of: selectedTab) { _, tab in
                if tab == .profile {
                    profileSlice = controller.corridorProfileSlice(cruiseAltitudeFt: controller.plannedCruiseAltitudeFt)
                }
            }
            .onChange(of: controller.plannedCruiseAltitudeFt) { _, alt in
                if selectedTab == .profile {
                    profileSlice = controller.corridorProfileSlice(cruiseAltitudeFt: alt)
                }
            }
            .navigationTitle("Flight Plan & Sokoly GCS")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Menu {
                        Button {
                            if let draft = try? controller.createFlightPlanDraftFromActiveRoute() {
                                filingDraftRecord = draft
                            }
                        } label: {
                            Label("File / Manage ICAO Plan…", systemImage: "paperplane")
                        }
                        Button {
                            isPlanListSheetPresented = true
                        } label: {
                            Label("Saved & Filed Plans…", systemImage: "list.bullet.rectangle")
                        }
                        Button {
                            isVehicleSheetPresented = true
                        } label: {
                            Label("Aircraft & Equipment…", systemImage: "airplane")
                        }
                        Button {
                            isPilotSheetPresented = true
                        } label: {
                            Label("Pilot Profile…", systemImage: "person.text.rectangle")
                        }
                        Divider()
                        Button {
                            isAccountSheetPresented = true
                        } label: {
                            let isSignedIn: Bool = if case .authenticated = controller.authSessionGate {
                                true
                            } else {
                                false
                            }
                            Label(
                                isSignedIn ? "Account (Signed In)…" : "Sign In to File…",
                                systemImage: isSignedIn ? "person.crop.circle.badge.checkmark" : "person.badge.key"
                            )
                        }
                    } label: {
                        Label("Filing", systemImage: "doc.badge.gearshape")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .sheet(isPresented: $isPilotSheetPresented) {
                PadPilotProfileSheet(controller: controller)
                    .presentationDetents([.large])
                    .presentationDragIndicator(.visible)
            }
            .sheet(isPresented: $isVehicleSheetPresented) {
                PadVehicleEditorSheet(controller: controller)
                    .presentationDetents([.large])
                    .presentationDragIndicator(.visible)
            }
            .sheet(isPresented: $isPlanListSheetPresented) {
                PadFlightPlanListSheet(controller: controller) { rec in
                    isPlanListSheetPresented = false
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) {
                        filingDraftRecord = rec
                    }
                }
                .presentationDetents([.large])
                .presentationDragIndicator(.visible)
            }
            .sheet(item: $filingDraftRecord) { rec in
                PadFlightPlanFilingSheet(controller: controller, initialRecord: rec)
                    .presentationDetents([.large])
                    .presentationDragIndicator(.visible)
            }
            .sheet(isPresented: $isAccountSheetPresented) {
                PadBriefingCredentialSheet()
                    .presentationDetents([.large])
                    .presentationDragIndicator(.visible)
            }
            .onReceive(NotificationCenter.default.publisher(for: .oidcSessionDidChange)) { _ in
                controller.reloadUserFilingStore()
            }
            .sheet(item: $editedNavLogWaypointItem) { item in
                PadWaypointRouteEditSheet(controller: controller, waypointId: item.waypointId)
                    .presentationDetents([.medium, .large])
                    .presentationDragIndicator(.visible)
            }
            .navigationDestination(item: $inlineDetailsWaypoint) { wpPoint in
                PadWaypointDetailsSheet(
                    controller: controller,
                    point: wpPoint,
                    primaryMode: $primaryMode,
                    orbit: $orbit,
                    onInspectPlate: onInspectPlate,
                    onPinnedPlateToMap: { pinned in
                        focusCameraOnPinnedPlate(pinned)
                        dismiss()
                    },
                    onBanner: { _ in },
                    embeddedInParentStack: true
                )
            }
        }
    }

    @ViewBuilder
    private var embeddedProfileSection: some View {
        VStack(alignment: .leading, spacing: 14) {
            cruisePerformanceStrip

            if let profileSnap = controller.buildVerticalProfileSnapshot(ownship: controller.latestFrame?.ownship) {
                PadVerticalProfileStrip(
                    controller: controller,
                    snapshot: profileSnap,
                    onFocusFix: { fix in
                        onFocusProfileFix?(fix, profileSnap.fixes)
                        dismiss()
                    }
                )
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    Label("No Active Route Corridor", systemImage: "chart.xyaxis.line")
                        .font(.subheadline.weight(.bold))
                        .foregroundStyle(PadFplPalette.plannedRoute)
                    Text("Add at least two waypoints in Route & NavLog (or preview an instrument procedure) to display terrain elevation, hazards, and vertical corridor profile.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padSheetSectionSurface(cornerRadius: 16)
            }

            // Future-ready vertical Profile corridor slices backed by `flightdeck_core::profile::ProfileSlice`.
            VStack(alignment: .leading, spacing: 10) {
                Text("CORRIDOR LAYERS")
                    .font(.system(size: 10, weight: .heavy, design: .monospaced))
                    .foregroundStyle(.secondary)

                HStack(spacing: 8) {
                    profileLayerChip(
                        title: "Terrain",
                        detail: controller.verticalProfileTerrainSamples.isEmpty ? "DEM Idle" : "\(controller.verticalProfileTerrainSamples.count) pts",
                        active: !controller.verticalProfileTerrainSamples.isEmpty
                    )
                    profileLayerChip(
                        title: "Weather",
                        detail: profileSlice.hazards.isEmpty ? "No Advisories" : "\(profileSlice.hazards.count) Hazard(s)",
                        active: !profileSlice.hazards.isEmpty
                    )
                    profileLayerChip(
                        title: "Airspace",
                        detail: profileSlice.airspaces.isEmpty ? "Slice Ready" : "\(profileSlice.airspaces.count) Vol",
                        active: !profileSlice.airspaces.isEmpty
                    )
                    profileLayerChip(
                        title: "Winds & Fuel Opt",
                        detail: profileSlice.windGrid.isEmpty ? "Aloft Hook" : "\(profileSlice.windGrid.count) Lvls",
                        active: !profileSlice.windGrid.isEmpty
                    )
                }

                if !profileSlice.hazards.isEmpty {
                    ForEach(profileSlice.hazards) { hz in
                        HStack(spacing: 8) {
                            Text(hz.kind.uppercased())
                                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(Color.orange.opacity(0.20), in: Capsule())
                                .foregroundStyle(Color.orange)
                            Text(hz.summary)
                                .font(.system(size: 11.5, weight: .semibold))
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                            Spacer()
                            Text(String(format: "%.0f–%.0f NM", hz.startNm, hz.endNm))
                                .font(.system(size: 10.5, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }
            .padding(14)
            .padSheetSectionSurface(cornerRadius: 16)
        }
    }

    private func profileLayerChip(title: String, detail: String, active: Bool) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
                .font(.system(size: 10.5, weight: .bold))
                .foregroundStyle(active ? PadFplPalette.plannedRoute : .primary)
            Text(detail)
                .font(.system(size: 9.5, design: .monospaced))
                .foregroundStyle(.secondary)
                .lineLimit(1)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            active ? PadFplPalette.plannedRoute.opacity(0.14) : PadFplPalette.surfaceWell,
            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
        )
    }

    private var cruisePerformanceStrip: some View {
        let altDisplay = controller.plannedCruiseAltitudeFt >= 18_000 && controller.plannedCruiseAltitudeFt % 100 == 0
            ? "FL\(controller.plannedCruiseAltitudeFt / 100)"
            : "\(controller.plannedCruiseAltitudeFt) FT"

        return HStack(spacing: 12) {
            Label("Cruise Plan", systemImage: "gauge.with.dots.needle.33percent")
                .font(.caption.weight(.bold))
                .foregroundStyle(.secondary)

            Spacer()

            HStack(spacing: 6) {
                Text("ALT")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(.secondary)
                Stepper(
                    altDisplay,
                    value: $controller.plannedCruiseAltitudeFt,
                    in: 500...45_000,
                    step: 500
                )
                .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                .foregroundStyle(PadFplPalette.plannedRoute)
                .fixedSize()
            }

            HStack(spacing: 6) {
                Text("KTAS")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(.secondary)
                Stepper(
                    String(format: "%.0f KT", controller.plannedCruiseKtas),
                    value: $controller.plannedCruiseKtas,
                    in: 45...480,
                    step: 5
                )
                .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                .foregroundStyle(.primary)
                .fixedSize()
            }

            HStack(spacing: 6) {
                Text("FLOW")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(.secondary)
                Stepper(
                    String(format: "%.1f GPH", controller.plannedFuelFlowGph),
                    value: $controller.plannedFuelFlowGph,
                    in: 2.0...180.0,
                    step: 0.5
                )
                .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                .foregroundStyle(.primary)
                .fixedSize()
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private func focusCameraOnPinnedPlate(_ pinned: PinnedMapPlate) {
        if let onPinnedPlateToMap {
            onPinnedPlateToMap(pinned)
            return
        }
        orbit = OrbitCameraState(
            latitude: pinned.centerLatitudeDeg,
            longitude: pinned.centerLongitudeDeg,
            zoom: pinned.descriptor.kind == .airportDiagram ? 13.8 : 10.6,
            pitchDeg: 0.0,
            bearingDeg: 0.0
        )
        primaryMode = .map
    }

    // MARK: - Typed Waypoint NavLog Leg Table

    private struct PadNavLogRow: Identifiable {
        let id: UUID
        let index: Int
        let waypoint: FlightPlanWaypoint
        let isActive: Bool
        let isPast: Bool
        let leg: RouteLegMetrics?
    }

    private var routeNavLogSection: some View {
        let bodyR = controller.bodyParameters.renderRadiusMeters
        let waypoints = controller.flightPlanWaypoints
        let activeIdx = controller.activeWaypointIndex
        let clampedActiveIdx = waypoints.count >= 2
            ? min(max(activeIdx, 1), waypoints.count - 1)
            : max(activeIdx, 0)
        let rows: [PadNavLogRow] = waypoints.enumerated().map { idx, wp in
            let leg: RouteLegMetrics? = if idx > 0 {
                RouteLegMetrics.between(
                    lat1Deg: waypoints[idx - 1].latitudeDeg,
                    lon1Deg: waypoints[idx - 1].longitudeDeg,
                    lat2Deg: wp.latitudeDeg,
                    lon2Deg: wp.longitudeDeg,
                    radiusMeters: bodyR
                )
            } else {
                nil
            }
            return PadNavLogRow(
                id: wp.id,
                index: idx,
                waypoint: wp,
                isActive: idx == activeIdx,
                isPast: waypoints.count >= 2 && idx + 1 < clampedActiveIdx && idx != activeIdx,
                leg: leg
            )
        }

        let loadedProcedures = [
            controller.activeDepartureProcedure,
            controller.activeArrivalProcedure,
            controller.activeApproachProcedure,
        ].compactMap { $0 }

        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("WAYPOINT NAVLOG (ALT · TURN · LEG DISTANCE)")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(.secondary)
                Spacer()
                Text("Tap ALT/TURN to edit")
                    .font(.system(size: 9.5, weight: .medium))
                    .foregroundStyle(.tertiary)
            }

            if !loadedProcedures.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(loadedProcedures) { proc in
                            HStack(spacing: 4) {
                                Text(proc.summaryLabel)
                                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                                    .foregroundStyle(PadFplPalette.plannedRoute)
                                Button {
                                    controller.clearLoadedProcedure(kind: proc.kind)
                                } label: {
                                    Image(systemName: "xmark.circle.fill")
                                        .font(.system(size: 10))
                                        .foregroundStyle(.secondary)
                                }
                                .buttonStyle(.plain)
                            }
                            .padding(.horizontal, 8)
                            .padding(.vertical, 3.5)
                            .background(PadFplPalette.plannedRoute.opacity(0.14), in: Capsule())
                        }
                    }
                }
            }

            ForEach(rows) { row in
                let idx = row.index
                let wp = row.waypoint
                let isActive = row.isActive
                let isPast = row.isPast
                let leg = row.leg
                let wpSemanticColor: Color = (wp.kind == .airport) ? PadFplPalette.plannedRoute : PadFplPalette.waypoint
                let identColor: Color = isActive
                    ? PadFplPalette.activeLeg
                    : (isPast ? .secondary : .primary)
                let badgeFg: Color = isActive
                    ? PadFplPalette.activeLeg
                    : (isPast ? .secondary : wpSemanticColor)
                let altLabel = wp.effectiveAltitudeDisplayTag
                let turnLabel = wp.turnBadgeText
                let hasPilotEdit = wp.altitudeConstraint.isAssigned || wp.turnType != .flyBy || wp.turnDirection != .auto

                HStack(spacing: 8) {
                    Text(isActive ? "▸\(String(format: "%02d", idx + 1))" : String(format: "%02d", idx + 1))
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(isActive ? PadFplPalette.activeLeg : .secondary)
                        .frame(width: 26, alignment: .trailing)

                    if wp.kind == .airport {
                        Image(systemName: "airplane.circle.fill")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundStyle(isActive ? PadFplPalette.activeLeg : (isPast ? Color.secondary : PadFplPalette.plannedRoute))
                            .frame(width: 52)
                    } else {
                        Text(wp.kind.badge)
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .frame(width: 52)
                            .padding(.vertical, 3)
                            .background(badgeFg.opacity(0.14), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                            .foregroundStyle(badgeFg)
                    }

                    Text(wp.ident)
                        .font(.system(size: 13, weight: .bold, design: .monospaced))
                        .foregroundStyle(identColor)
                        .frame(minWidth: 54, alignment: .leading)

                    if !wp.airwayOrProcedureTag.isEmpty {
                        Text(wp.airwayOrProcedureTag)
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(PadFplPalette.surfaceWell, in: Capsule())
                            .foregroundStyle(.secondary)
                    }

                    Button {
                        editedNavLogWaypointItem = EditedRouteWaypointItem(waypointId: wp.id)
                    } label: {
                        HStack(spacing: 4) {
                            if !altLabel.isEmpty {
                                Text(altLabel)
                            }
                            if !turnLabel.isEmpty {
                                Text(turnLabel)
                                    .foregroundStyle(PadFplPalette.activeLeg)
                            }
                            if altLabel.isEmpty && turnLabel.isEmpty {
                                Text("+ ALT/TURN")
                            }
                        }
                        .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2.5)
                        .background(
                            hasPilotEdit ? PadFplPalette.confirmed.opacity(0.16) : PadFplPalette.surfaceWell,
                            in: Capsule()
                        )
                        .foregroundStyle(
                            hasPilotEdit
                                ? PadFplPalette.confirmed
                                : (altLabel.isEmpty && turnLabel.isEmpty ? .secondary : .primary)
                        )
                    }
                    .buttonStyle(.plain)

                    Spacer(minLength: 4)

                    if let leg {
                        Text(String(format: "%03.0f°T · %.1f NM", leg.initialBearingTrueDeg, leg.distanceNauticalMiles))
                            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(isActive ? PadFplPalette.activeLeg : (isPast ? .secondary : .primary))
                    } else {
                        Text("ORIGIN")
                            .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }

                    Button(isActive ? "ACTIVE" : "DTO") {
                        controller.activateDirectTo(waypointId: wp.id)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.mini)
                    .tint(isActive ? PadFplPalette.activeLeg : PadFplPalette.plannedRoute)
                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(
                    isActive
                        ? Color(.sRGB, red: 0.28, green: 0.08, blue: 0.30, opacity: 0.72)
                        : PadTheme.control.opacity(0.55),
                    in: RoundedRectangle(cornerRadius: 11, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 11, style: .continuous)
                        .strokeBorder(isActive ? PadFplPalette.activeLeg.opacity(0.75) : .clear, lineWidth: 1)
                )
            }
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    @ViewBuilder
    private var destinationRunwaySection: some View {
        if let dest = controller.destinationAirportWaypoint, !dest.runways.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text("Arrival Runway (\(dest.ident))")
                        .font(.caption.weight(.bold))
                        .foregroundStyle(.secondary)
                    Spacer()
                    Button {
                        orbit = OrbitCameraState(
                            latitude: dest.latitudeDeg,
                            longitude: dest.longitudeDeg,
                            zoom: 13.6,
                            pitchDeg: 66.0,
                            bearingDeg: orbit.bearingDeg
                        )
                        primaryMode = .map
                        dismiss()
                    } label: {
                        Label("Inspect 3D Threshold", systemImage: "view.3d")
                            .font(.caption.weight(.semibold))
                    }
                    .buttonStyle(.bordered)
                    .tint(PadFplPalette.plannedRoute)
                    .controlSize(.small)
                }

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(dest.runways, id: \.self) { rwy in
                            let selected = (controller.destinationRunway == rwy)
                            Button("RWY \(rwy)") {
                                controller.selectDestinationRunway(rwy)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .tint(selected ? PadFplPalette.plannedRoute : .secondary)
                            .font(.caption.monospaced().bold())
                        }
                    }
                }
            }
            .padding(12)
            .padSheetSectionSurface(cornerRadius: 16)
        }
    }

    private var corridorBookmarksSection: some View {
        let bookmarks = NavigationBookmark.forPrimaryBody(controller.primaryBody)
        return VStack(alignment: .leading, spacing: 8) {
            Text("OPERATIONAL CORRIDORS & MULTI-TYPE ROUTES")
                .font(.system(size: 10, weight: .bold, design: .monospaced))
                .foregroundStyle(.secondary)

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                ForEach(bookmarks) { bm in
                    Button {
                        if !bm.routeCodes.isEmpty {
                            controller.setFlightPlanCodes(bm.routeCodes)
                        }
                        if bm.id == "kjac_ils_z_19" {
                            let approaches = controller.availableCifpProcedures(forAirport: "KJAC", kind: .approach)
                            if let ilsz = approaches.first(where: {
                                $0.procedureIdent == "I19-Z" || $0.procedureIdent == "I19Z" || $0.humanTitle.contains("ILS Z")
                            }) {
                                let via = ilsz.enrouteOrFeederTransitions.first(where: { $0.ident == "MOSSS" })?.ident
                                    ?? ilsz.enrouteOrFeederTransitions.first(where: { $0.ident == "TOCUD" })?.ident
                                    ?? ilsz.enrouteOrFeederTransitions.first?.ident
                                _ = controller.applyCifpProcedure(
                                    ilsz,
                                    enrouteOrFeederTransitionIdent: via,
                                    includeMissedApproach: true
                                )
                                if let plateDesc = controller.resolvePlateDescriptor(for: ilsz) {
                                    _ = controller.pinPlateToMap(
                                        plateDesc,
                                        procedure: ilsz,
                                        enrouteOrFeederTransitionIdent: via
                                    )
                                } else {
                                    controller.clearPinnedMapPlate()
                                }
                            }
                        }
                        orbit = bm.state
                        primaryMode = .map
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(bm.title)
                                .font(.caption.monospaced().bold())
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                            Text(bm.subtitle)
                                .font(.system(size: 9.5))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(10)
                        .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private var sokolyGcsControlSection: some View {
        let canActuate = controller.gcsState.canActuate(isKmlPreview: controller.isPreviewingTrack)
        let gateNote = controller.gcsState.gatingReason(isKmlPreview: controller.isPreviewingTrack)

        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Sokoly GCS Control Plane", systemImage: "dot.radiowaves.left.and.right")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(.primary)
                Spacer()
                Text(canActuate ? "ACTIVE LEASE" : "OBSERVING")
                    .font(.system(size: 10, weight: .heavy, design: .monospaced))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 3)
                    .background(canActuate ? PadFplPalette.confirmed.opacity(0.18) : PadFplPalette.surfaceWell, in: Capsule())
                    .foregroundStyle(canActuate ? PadFplPalette.confirmed : .secondary)
            }

            HStack(spacing: 12) {
                Toggle(
                    "Acquire Control Lease",
                    isOn: Binding(
                        get: { controller.gcsState.hasControlLease },
                        set: { want in
                            if controller.gcsState.receiverFamily.supportsControlUplink, !controller.isPreviewingTrack {
                                controller.gcsState.hasControlLease = want
                                if !want { controller.gcsState.armTelegraphArmed = false }
                            }
                        }
                    )
                )
                .disabled(!controller.gcsState.receiverFamily.supportsControlUplink || controller.isPreviewingTrack)
                .font(.caption.weight(.semibold))
                .tint(PadFplPalette.confirmed)

                Toggle("ARM Telegraph", isOn: $controller.gcsState.armTelegraphArmed)
                    .disabled(!canActuate)
                    .font(.caption.weight(.semibold))
                    .tint(PadFplPalette.caution)
            }

            HStack(spacing: 8) {
                ForEach(["NAV FPL", "HOLD", "ALT HOLD", "RTL"], id: \.self) { cmd in
                    let engaged = (controller.gcsState.activeGuidanceMode == cmd)
                    Button(cmd) {
                        controller.executeGcsCommand(cmd)
                    }
                    .disabled(!canActuate)
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                    .tint(engaged ? PadFplPalette.confirmed : PadFplPalette.plannedRoute)
                    .font(.caption.monospaced().bold())
                }
            }

            Text(gateNote ?? controller.gcsState.lastCommandNote)
                .font(.caption2.monospaced())
                .foregroundStyle(gateNote != nil ? PadFplPalette.caution : .secondary)
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
    }
}

/// Multi-Source Surveillance (`Internet ADS-B` + `Hardware GDL-90` + `Garmin Connext Panel`),
/// Ownship ADS-B Detection/Omission, Panel Flight Plan Transfer, and Earth Vertical Datum sheet.
struct PadReceiverAndDatumSheet: View {
    @Bindable var controller: FlightDeckController
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let st = controller.panelStatus

        return NavigationStack {
            Form {
                if controller.primaryBody == .earth {
                    Section("Multi-Source Surveillance (world-surveillance)") {
                        HStack {
                            Label("Active Fused Targets", systemImage: "dot.radiowaves.left.and.right")
                                .font(.subheadline.weight(.semibold))
                            Spacer()
                            Text("\(max(st.totalTracks - st.omittedOwnshipTracks - st.dedupedGhostTracks, 0)) shown · \(st.dedupedGhostTracks) deduped · \(st.omittedOwnshipTracks) own omitted")
                                .font(.caption.monospaced().bold())
                                .foregroundStyle(PadTheme.value)
                        }

                        HStack(spacing: 8) {
                            sourceCountBadge(label: "PNL", count: st.panelTracks, active: controller.isGarminAccessoryConnected || controller.isConnextConnected || st.panelTracks > 0)
                            sourceCountBadge(label: "GDL-90", count: st.hardwareAdsbTracks, active: controller.isGdl90Listening || st.hardwareAdsbTracks > 0)
                            sourceCountBadge(label: "INTERNET", count: st.internetAdsbTracks, active: controller.internetAdsbEnabled || st.internetAdsbTracks > 0)
                            sourceCountBadge(label: "DEDUP", count: st.dedupedGhostTracks, active: st.dedupedGhostTracks > 0)
                            sourceCountBadge(label: "MULTI", count: st.multiSourceTracks, active: st.multiSourceTracks > 0)
                        }
                        .padding(.vertical, 2)

                        Toggle(
                            isOn: Binding(
                                get: { controller.garminAccessoryEnabled },
                                set: { controller.setGarminAccessoryEnabled($0) }
                            )
                        ) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Garmin Panel (Bluetooth / USB ExternalAccessory)")
                                    .font(.subheadline.weight(.semibold))
                                Text("\(controller.connectedAccessorySummary) · \(controller.garminProtocolIdentifier)")
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(PadTheme.label)
                            }
                        }
                        .tint(PadTheme.active)

                        Toggle(
                            isOn: Binding(
                                get: { controller.isGdl90Listening },
                                set: { _ in controller.toggleGdl90Listener() }
                            )
                        ) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Hardware ADS-B Receiver (GDL-90 UDP :\(String(controller.gdl90Port)))")
                                    .font(.subheadline.weight(.semibold))
                                Text("Sentry, Stratux, Garmin GDL 50/52, SkyEcho — fuses concurrently with Panel & Internet")
                                    .font(.caption2)
                                    .foregroundStyle(PadTheme.label)
                            }
                        }
                        .tint(PadTheme.active)

                        Toggle(
                            isOn: Binding(
                                get: { controller.internetAdsbEnabled },
                                set: { controller.setInternetAdsbEnabled($0, persist: true) }
                            )
                        ) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Internet ADS-B Feed (adsb.lol / adsb.fi)")
                                    .font(.subheadline.weight(.semibold))
                                Text(controller.internetAdsbStatus)
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(PadTheme.label)
                            }
                        }
                        .tint(PadTheme.active)

                        if controller.internetAdsbEnabled {
                            Stepper(
                                "Internet Query Radius: \(controller.internetAdsbRadiusNm) NM",
                                value: $controller.internetAdsbRadiusNm,
                                in: 20...200,
                                step: 20
                            )
                            .font(.caption.monospaced())
                        }
                    }

                    Section("SVS Attitude & Garmin GNSS / Own IMU Fusion") {
                        HStack {
                            Label("Active Nav · Attitude", systemImage: "gyroscope")
                                .font(.subheadline.weight(.semibold))
                            Spacer()
                            Text(st.svsSensorBadgeText)
                                .font(.caption.monospaced().bold())
                                .foregroundStyle(PadTheme.active)
                        }

                        Picker("SVS Attitude Mode", selection: $controller.attitudeFusionMode) {
                            ForEach(SvsAttitudeFusionMode.allCases) { mode in
                                Text(mode.shortTitle).tag(mode)
                            }
                        }
                        .pickerStyle(.segmented)

                        HStack(spacing: 10) {
                            Button {
                                _ = controller.cageAttitudeZero()
                            } label: {
                                Label(
                                    st.mountCaged ? "Re-Cage Pitch & Roll (0°)" : "Zero Pitch & Roll (Cage 0°)",
                                    systemImage: "level"
                                )
                                .frame(maxWidth: .infinity)
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(PadTheme.commanded)
                            .controlSize(.small)

                            if st.mountCaged {
                                Button("Reset Mount") {
                                    controller.resetAttitudeCage()
                                }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                                .tint(PadTheme.label)
                            }
                        }

                        Toggle(
                            "Internal iPad GPS & Barometer Fallback",
                            isOn: $controller.allowDeviceGnssFallback
                        )
                        .tint(PadTheme.active)

                        Text(controller.attitudeFusionMode.detailSubtitle)
                            .font(.caption2)
                            .foregroundStyle(PadTheme.label)
                    }

                    Section("Ownship ADS-B Detection & Omission") {
                        Toggle(
                            "Omit Ownship ADS-B Shadow",
                            isOn: Binding(
                                get: { controller.omitOwnshipAdsb },
                                set: { controller.setOwnshipAdsbFilter(omit: $0) }
                            )
                        )
                        .tint(PadTheme.commanded)

                        HStack {
                            Text("Detected Identity")
                            Spacer()
                            Text(st.ownshipBadgeText)
                                .font(.caption.monospaced().bold())
                                .foregroundStyle(st.ownshipIcaoHex.isEmpty && st.ownshipCallsign.isEmpty ? PadTheme.label : PadTheme.active)
                        }

                        HStack(spacing: 8) {
                            TextField(
                                "Manual Tail or ICAO24 (e.g. N9758H or AD99B0)",
                                text: $controller.manualOwnshipFilter
                            )
                            .font(.caption.monospaced())
                            .textInputAutocapitalization(.characters)
                            .autocorrectionDisabled()
                            .onSubmit {
                                controller.setOwnshipAdsbFilter(
                                    omit: controller.omitOwnshipAdsb,
                                    manualQuery: controller.manualOwnshipFilter
                                )
                            }

                            Button("Apply") {
                                controller.setOwnshipAdsbFilter(
                                    omit: controller.omitOwnshipAdsb,
                                    manualQuery: controller.manualOwnshipFilter
                                )
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .tint(PadTheme.commanded)
                        }

                        Text("Automatically reads Mode-S ICAO24 & callsign from Garmin Panel (svc 0x30 slot 0) or GDL-90 (0x0A), or computes 24-bit Mode-S from US N-number.")
                            .font(.caption2)
                            .foregroundStyle(PadTheme.label)
                    }

                    Section("Garmin Panel Flight Plan Sync & TCP Relay") {
                        HStack {
                            Text("Panel Handshake")
                            Spacer()
                            Text(
                                st.panelModel.isEmpty
                                    ? "\(st.panelPhase)\(st.panelAuthenticated ? " · Auth OK" : "")"
                                    : "\(st.panelModel) (\(st.panelFirmware)) · \(st.panelAuthenticated ? "Auth OK" : st.panelPhase)"
                            )
                            .font(.caption.monospaced().bold())
                            .foregroundStyle(st.panelAuthenticated ? PadTheme.active : PadTheme.label)
                        }

                        Toggle("Auto-Sync Panel Direct-To & Route", isOn: $controller.autoSyncPanelRoute)
                            .tint(PadTheme.active)

                        HStack {
                            Text("Panel Telemetry")
                            Spacer()
                            let fmtTag = st.panelAhrsFormatHex.isEmpty ? "" : " (\(st.panelAhrsFormatHex))"
                            Text("RX \(st.panelConnextRecords) · NMEA \(st.panelNmeaRxCount) · AHRS \(st.panelAhrsRxCount)\(fmtTag) · 0x30 \(st.panelTrafficRxCount) · FPL \(st.panelRouteRxCount)/\(st.panelRouteTxCount)")
                                .font(.caption2.monospaced())
                                .foregroundStyle(st.panelRegistrationSent ? PadTheme.value : PadTheme.label)
                                .lineLimit(2)
                                .multilineTextAlignment(.trailing)
                        }

                        HStack {
                            Text("Panel Route")
                            Spacer()
                            Text(st.panelRoutePreview)
                                .font(.caption.monospaced())
                                .foregroundStyle(PadTheme.value)
                                .lineLimit(1)
                        }

                        if let dep = st.panelDepartureTag {
                            HStack {
                                Text("Panel SID")
                                Spacer()
                                Text(dep).font(.caption.monospaced().bold()).foregroundStyle(PadTheme.commanded)
                            }
                        }
                        if let arr = st.panelArrivalTag {
                            HStack {
                                Text("Panel STAR")
                                Spacer()
                                Text(arr).font(.caption.monospaced().bold()).foregroundStyle(PadTheme.commanded)
                            }
                        }
                        if let app = st.panelApproachTag {
                            HStack {
                                Text("Panel Approach")
                                Spacer()
                                Text(app).font(.caption.monospaced().bold()).foregroundStyle(PadTheme.commanded)
                            }
                        }

                        if !st.panelLastFpnRaw.isEmpty {
                            Text("RX: \(st.panelLastFpnRaw)")
                                .font(.system(size: 10, design: .monospaced))
                                .foregroundStyle(PadTheme.label)
                                .lineLimit(2)
                        }
                        if !st.panelLastTxFpnRaw.isEmpty {
                            Text("TX: \(st.panelLastTxFpnRaw)")
                                .font(.system(size: 10, design: .monospaced))
                                .foregroundStyle(PadTheme.commanded)
                                .lineLimit(2)
                        }

                        Picker("Panel FPN Upload Format", selection: $controller.panelTransferMode) {
                            ForEach(PanelFlightPlanTransferMode.allCases) { mode in
                                Text(mode.rawValue).tag(mode)
                            }
                        }
                        .pickerStyle(.segmented)

                        HStack(spacing: 10) {
                            Button {
                                _ = controller.getPlanFromPanel()
                            } label: {
                                Label("Get Plan from Panel", systemImage: "square.and.arrow.down")
                                    .frame(maxWidth: .infinity)
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(PadTheme.commanded)
                            .controlSize(.small)

                            Button {
                                _ = controller.sendPlanToPanel()
                            } label: {
                                let confirmed = controller.panelSyncNote.hasPrefix("Panel confirmed")
                                Label(
                                    confirmed ? "Confirmed on Panel" : "Send Plan to Panel",
                                    systemImage: confirmed ? "checkmark.circle.fill" : "square.and.arrow.up"
                                )
                                    .frame(maxWidth: .infinity)
                            }
                            .disabled(controller.flightPlanWaypoints.isEmpty)
                            .buttonStyle(.borderedProminent)
                            .tint(controller.panelSyncNote.hasPrefix("Panel confirmed") ? PadTheme.active : PadTheme.plan)
                            .controlSize(.small)
                        }

                        if !controller.panelSyncNote.isEmpty {
                            let isConfirmed = controller.panelSyncNote.hasPrefix("Panel confirmed")
                            let isWarning = controller.panelSyncNote.contains("connect")
                                || controller.panelSyncNote.contains("incomplete")
                                || controller.panelSyncNote.contains("Failed")
                                || controller.panelSyncNote.contains("Unable")
                            HStack(spacing: 6) {
                                Image(systemName: isConfirmed ? "checkmark.seal.fill" : (isWarning ? "exclamationmark.triangle.fill" : "paperplane.fill"))
                                    .font(.caption2)
                                Text(controller.panelSyncNote)
                                    .font(.caption2.monospaced())
                            }
                            .foregroundStyle(isConfirmed ? PadTheme.active : (isWarning ? PadTheme.caution : PadTheme.commanded))
                        }

                        Text("Spec: Connext `FPN/RI` sends lateral fixes (`:F:`) or GFP procedures (`:D:/:A:/:AP:`). Altitude constraints & turn types remain local to EFB; GPS 175 rejects procedures that differ from panel NavData.")
                            .font(.caption2)
                            .foregroundStyle(PadTheme.label)

                        VStack(alignment: .leading, spacing: 6) {
                            Toggle("Auto-connect Simulate on Wi-Fi", isOn: $controller.autoConnectSimulator)
                                .font(.caption)
                            if let extName = controller.externalSimLabel, controller.externalSimPacketsReceived > 0 {
                                Label(
                                    "Receiving \(extName) on UDP :\(String(controller.xplaneUdpPort)) (\(controller.externalSimPacketsReceived) msgs)",
                                    systemImage: "dot.radiowaves.left.and.right"
                                )
                                .font(.caption2.monospaced())
                                .foregroundStyle(PadTheme.active)
                            }
                            if controller.discoveredSimulators.isEmpty {
                                Text("Listening on Wi-Fi UDP :63093 (Simulate) & :\(String(controller.xplaneUdpPort)) (X-Plane / MSFS)…")
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(PadTheme.label)
                            } else {
                                ForEach(controller.discoveredSimulators) { sim in
                                    Button {
                                        controller.connectDiscoveredSimulator(sim)
                                    } label: {
                                        HStack {
                                            VStack(alignment: .leading, spacing: 2) {
                                                Text("\(sim.host) — \(sim.vehicle)")
                                                    .font(.caption.bold())
                                                Text(
                                                    sim.connextPort > 0
                                                        ? "\(sim.address):\(String(sim.connextPort)) · GDL-90 :\(String(sim.gdl90Port))"
                                                        : "\(sim.address) · UDP :\(String(sim.gdl90Port)) / :\(String(controller.xplaneUdpPort))"
                                                )
                                                    .font(.caption2.monospaced())
                                                    .foregroundStyle(PadTheme.label)
                                            }
                                            Spacer()
                                            let isCurrent = sim.connextPort > 0
                                                ? (controller.isConnextConnected
                                                    && controller.connextHost == sim.address
                                                    && controller.connextPort == sim.connextPort)
                                                : (controller.sourceMode == .gdl90LiveUdp
                                                    && (controller.connectedSimulatorLabel ?? "").hasPrefix(sim.host))
                                            Text(isCurrent ? "Connected" : "Connect")
                                                .font(.caption2.bold())
                                                .foregroundStyle(isCurrent ? PadTheme.active : PadTheme.plan)
                                        }
                                        .padding(.vertical, 4)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }

                        HStack {
                            TextField("Connext TCP Relay Host", text: $controller.connextHost)
                                .font(.caption.monospaced())
                            Button(controller.isConnextConnected ? "Disconnect" : "Connect :\(String(controller.connextPort))") {
                                controller.toggleConnextConnection()
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .tint(controller.isConnextConnected ? PadTheme.caution : PadTheme.active)
                        }
                    }
                }

                Section("GCS Link Authority & Telemetry Source") {
                    Picker("GCS Link Family", selection: Binding(
                        get: { controller.gcsState.receiverFamily },
                        set: { controller.selectReceiverFamily($0) }
                    )) {
                        ForEach(AvionicsReceiverFamily.allCases) { fam in
                            Label(fam.rawValue, systemImage: fam.symbolName).tag(fam)
                        }
                    }

                    Picker("Telemetry Profile", selection: $controller.sourceMode) {
                        Text(TelemetrySourceMode.connextLiveTcp.title).tag(TelemetrySourceMode.connextLiveTcp)
                        Text(TelemetrySourceMode.gdl90LiveUdp.title).tag(TelemetrySourceMode.gdl90LiveUdp)
                    }
                }

                if controller.primaryBody == .earth {
                    Section("Earth Vertical Altitude Datum") {
                        Picker("Altitude Datum", selection: Binding(
                            get: { controller.earthVerticalDatum },
                            set: { controller.setEarthVerticalDatum($0) }
                        )) {
                            ForEach(EarthVerticalDatum.allCases) { datum in
                                VStack(alignment: .leading) {
                                    Text(datum.title)
                                    Text(datum.subtitle)
                                        .font(.caption2)
                                        .foregroundStyle(PadTheme.label)
                                }
                                .tag(datum)
                            }
                        }
                        .pickerStyle(.inline)
                    }
                }
            }
            .navigationTitle("Surveillance, Panel & Datum")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }

    private func sourceCountBadge(label: String, count: Int, active: Bool) -> some View {
        VStack(spacing: 2) {
            Text(label)
                .font(.system(size: 8.5, weight: .bold, design: .monospaced))
                .foregroundStyle(active ? PadTheme.active : PadTheme.label)
            Text("\(count)")
                .font(.system(size: 13, weight: .heavy, design: .monospaced))
                .foregroundStyle(active ? PadTheme.value : PadTheme.disabled)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 6)
        .background(
            active ? PadTheme.active.opacity(0.14) : PadTheme.control.opacity(0.65),
            in: RoundedRectangle(cornerRadius: 8, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(active ? PadTheme.active.opacity(0.45) : PadTheme.separator, lineWidth: 1)
        )
    }
}
