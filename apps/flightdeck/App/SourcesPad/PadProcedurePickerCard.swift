import SwiftUI
import FlightDeckKit

/// Pilot-centric Terminal Procedures & Approach Plates selector (`Approach` · `Arrival` · `Departure` · `Airport Plates`),
/// supporting georeferenced `Plate on Map`, full-page `View Plate` (`PDFKit`), `Add to Route`, and multi-service
/// chart provider selection (`FAA AeroNav` offline + reserved `Jeppesen`, `Lido mPilot`, `EUROCONTROL`, `Navigraph` stubs).
struct PadProcedurePickerCard: View {
    private enum PickerTab: String, CaseIterable, Identifiable {
        case approach = "Approach"
        case arrival = "Arrival"
        case departure = "Departure"
        case airportPlates = "Plates"

        var id: String { rawValue }
    }

    @Bindable var controller: FlightDeckController
    @Binding var focusedAirportCode: String?
    let onInspectPlate: (PresentedPlateRequest) -> Void
    let onPinnedPlateToMap: (PinnedMapPlate) -> Void

    @State private var activeTab: PickerTab = .approach
    @State private var selectedProcedureId: String?
    @State private var selectedStandalonePlateId: String?
    @State private var selectedRunwayTransition: String?
    @State private var selectedEnrouteOrFeederTransition: String?
    @State private var isVectorsToFinal: Bool = false
    @State private var partialStartFixIdent: String?
    @State private var partialExitFixIdent: String?
    @State private var includeMissedApproach: Bool = true
    @State private var pinPlateOnAdd: Bool = true
    @State private var statusBanner: String?

    var body: some View {
        let validity = controller.cifpValidity
        let isUsable = controller.isCifpUsable

        VStack(alignment: .leading, spacing: 10) {
            headerBar(validity: validity, isUsable: isUsable)

            if let stubNote = controller.chartProviders.stubFallbackNotice {
                HStack(spacing: 6) {
                    Image(systemName: "link.badge.plus")
                        .font(.caption2)
                        .foregroundStyle(PadFplPalette.caution)
                    Text(stubNote)
                        .font(.system(size: 10, weight: .medium))
                        .foregroundStyle(PadFplPalette.caution)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(PadFplPalette.caution.opacity(0.16), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            }

            if !isUsable {
                expiredProceduresBanner(validity: validity)
            } else if departureAirportCode == nil && arrivalAirportCode == nil && (focusedAirportCode ?? "").isEmpty {
                Text("Enter a departure or destination airport above to browse Approaches, Arrivals, Departures, and Airport Diagrams.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else {
                activeLoadedProceduresStrip
                tabSelectorRow
                if activeTab == .airportPlates {
                    standalonePlatesBody
                } else {
                    procedureSelectionBody
                }
            }

            if let banner = statusBanner {
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.caption2)
                        .foregroundStyle(PadFplPalette.confirmed)
                    Text(banner)
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(PadFplPalette.confirmed)
                }
            }
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
        .onAppear {
            syncDefaultSelection()
            pushLivePreview()
        }
        .onDisappear {
            controller.setProcedurePreview(nil)
        }
        .onChange(of: controller.flightPlanWaypoints.map(\.ident)) { _, _ in
            syncDefaultSelection()
        }
        .onChange(of: focusedAirportCode) { _, newCode in
            selectedProcedureId = nil
            selectedRunwayTransition = nil
            selectedEnrouteOrFeederTransition = nil
            isVectorsToFinal = false
            partialStartFixIdent = nil
            partialExitFixIdent = nil
            if let apt = newCode?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(), !apt.isEmpty {
                if apt == departureAirportCode && apt != arrivalAirportCode && !controller.availableCifpProcedures(forAirport: apt, kind: .sid).isEmpty {
                    activeTab = .departure
                } else if !controller.availableCifpProcedures(forAirport: apt, kind: .approach).isEmpty {
                    activeTab = .approach
                } else if !controller.availableCifpProcedures(forAirport: apt, kind: .star).isEmpty {
                    activeTab = .arrival
                } else if !controller.availableCifpProcedures(forAirport: apt, kind: .sid).isEmpty {
                    activeTab = .departure
                }
            }
            syncTransitionsForCurrentProcedure()
        }
    }

    // MARK: - Header & Multi-Provider Chart Service Menu

    private func headerBar(validity: AeroPackValidity, isUsable: Bool) -> some View {
        let cycleColor = isUsable ? PadFplPalette.confirmed : PadFplPalette.destructive
        return HStack(spacing: 8) {
            Label("Procedures & Plates", systemImage: "doc.richtext.fill")
                .font(.subheadline.weight(.bold))
                .foregroundStyle(.primary)

            Spacer()

            chartProviderMenu

            Text(validity.shortTag)
                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                .padding(.horizontal, 7)
                .padding(.vertical, 3)
                .background(cycleColor.opacity(0.16), in: Capsule())
                .foregroundStyle(cycleColor)
        }
    }

    private var chartProviderMenu: some View {
        Menu {
            Section("Primary Chart & Procedure Source") {
                ForEach(controller.chartProviders.providers) { provider in
                    let isPreferred = (controller.chartProviders.preferredProviderId == provider.id)
                    let badge: String = switch provider.status {
                    case .activeOffline(let cyc): cyc
                    case .subscriptionStub(let tag): tag
                    }
                    Button {
                        controller.chartProviders.selectPreferredProvider(provider.id)
                    } label: {
                        Label(
                            "\(provider.shortTitle) (\(badge))",
                            systemImage: isPreferred ? "checkmark.circle.fill" : "circle"
                        )
                    }
                }
            }

            Section("Simultaneous Multi-Service Subscriptions") {
                ForEach(controller.chartProviders.providers) { provider in
                    let isEnabled = controller.chartProviders.enabledProviderIds.contains(provider.id)
                    Button {
                        controller.chartProviders.toggleProviderEnabled(provider.id)
                    } label: {
                        Label(
                            "\(provider.fullName)",
                            systemImage: isEnabled ? "checkmark.square.fill" : "square"
                        )
                    }
                }
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: "square.stack.3d.up.fill")
                    .font(.system(size: 10, weight: .semibold))
                Text(controller.chartProviders.activeSummaryLabel)
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 8.5, weight: .bold))
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 4)
            .background(PadFplPalette.plannedRoute.opacity(0.15), in: Capsule())
            .foregroundStyle(PadFplPalette.plannedRoute)
        }
    }

    private func expiredProceduresBanner(validity: AeroPackValidity) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "xmark.octagon.fill")
                .foregroundStyle(PadFplPalette.destructive)
            VStack(alignment: .leading, spacing: 1) {
                Text("PROCEDURES & PLATES PACK INVALID (\(validity.badgeText))")
                    .font(.system(size: 10.5, weight: .heavy, design: .monospaced))
                    .foregroundStyle(PadFplPalette.destructive)
                Text("Published Approaches, Arrivals, Departures, and Procedure Plates are suppressed until a current 28-day cycle is synced.")
                    .font(.system(size: 9.5))
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
        }
        .padding(10)
        .background(PadFplPalette.destructive.opacity(0.14), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    // MARK: - Airport & Tab Resolution

    private var departureAirportCode: String? {
        controller.departureAirportWaypoint?.ident
    }

    private var arrivalAirportCode: String? {
        controller.flightPlanWaypoints.last(where: { $0.kind == .airport })?.ident
    }

    private var currentProcedureKind: CifpProcedureKind {
        switch activeTab {
        case .approach, .airportPlates: .approach
        case .arrival: .star
        case .departure: .sid
        }
    }

    private func targetAirport(for tab: PickerTab) -> String? {
        if let focused = focusedAirportCode?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
           !focused.isEmpty {
            return focused
        }
        switch tab {
        case .departure:
            return departureAirportCode ?? arrivalAirportCode
        case .approach, .arrival, .airportPlates:
            return arrivalAirportCode ?? departureAirportCode
        }
    }

    private var activeProcedures: [CifpProcedureSummary] {
        guard let apt = targetAirport(for: activeTab) else { return [] }
        return controller.availableCifpProcedures(forAirport: apt, kind: currentProcedureKind)
    }

    private var selectedProcedure: CifpProcedureSummary? {
        let list = activeProcedures
        if let sel = selectedProcedureId,
           let match = list.first(where: { $0.id == sel }) {
            return match
        }
        return list.first
    }

    private var routeAirportCodes: [String] {
        var airports: [String] = []
        for wp in controller.flightPlanWaypoints where wp.kind == .airport {
            if !airports.contains(wp.ident) {
                airports.append(wp.ident)
            }
        }
        if let focused = focusedAirportCode?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
           !focused.isEmpty,
           !airports.contains(focused) {
            airports.append(focused)
        }
        return airports
    }

    private var allRouteAirportPlates: [ProcedurePlateDescriptor] {
        routeAirportCodes.flatMap { controller.availablePlates(forAirport: $0) }
    }

    private var tabSelectorRow: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !routeAirportCodes.isEmpty {
                let currentApt = targetAirport(for: activeTab)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Text("AIRPORT")
                            .font(.system(size: 9, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                        ForEach(routeAirportCodes, id: \.self) { apt in
                            let selected = (currentApt == apt)
                            Button {
                                focusedAirportCode = apt
                            } label: {
                                Text(apt)
                                    .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 3.5)
                                    .background(
                                        selected ? PadFplPalette.plannedRoute.opacity(0.22) : PadFplPalette.surfaceWell,
                                        in: Capsule()
                                    )
                                    .foregroundStyle(selected ? PadFplPalette.plannedRoute : .secondary)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }

            Picker("Procedure Type", selection: $activeTab) {
                ForEach(PickerTab.allCases) { tab in
                    Text(segmentLabel(for: tab)).tag(tab)
                }
            }
            .pickerStyle(.segmented)
            .onChange(of: activeTab) { _, _ in
                selectedProcedureId = nil
                selectedRunwayTransition = nil
                selectedEnrouteOrFeederTransition = nil
                isVectorsToFinal = false
                partialStartFixIdent = nil
                partialExitFixIdent = nil
                syncTransitionsForCurrentProcedure()
            }

            if activeTab != .airportPlates, let apt = targetAirport(for: activeTab) {
                Text("\(apt) \(activeTab.rawValue)s")
                    .font(.system(size: 10, weight: .semibold, design: .monospaced))
                    .foregroundStyle(PadFplPalette.plannedRoute)
            }
        }
    }

    private func segmentLabel(for tab: PickerTab) -> String {
        let count: Int = switch tab {
        case .approach:
            targetAirport(for: tab).map { controller.availableCifpProcedures(forAirport: $0, kind: .approach).count } ?? 0
        case .arrival:
            targetAirport(for: tab).map { controller.availableCifpProcedures(forAirport: $0, kind: .star).count } ?? 0
        case .departure:
            targetAirport(for: tab).map { controller.availableCifpProcedures(forAirport: $0, kind: .sid).count } ?? 0
        case .airportPlates:
            allRouteAirportPlates.count
        }
        return "\(tab.rawValue) (\(count))"
    }

    // MARK: - Procedure Selection (`Approach`, `Arrival`, `Departure`)

    @ViewBuilder
    private var procedureSelectionBody: some View {
        let list = activeProcedures
        if list.isEmpty {
            Text("No published \(activeTab.rawValue) procedures for \(targetAirport(for: activeTab) ?? "this airport").")
                .font(.caption)
                .foregroundStyle(.secondary)
        } else {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(list) { proc in
                        let isSelected = (selectedProcedure?.id == proc.id)
                        Button {
                            selectedProcedureId = proc.id
                            syncTransitions(for: proc)
                            pushLivePreview()
                        } label: {
                            HStack(spacing: 5) {
                                Text(proc.humanTitle)
                                    .font(.system(size: 11, weight: .bold, design: .monospaced))
                                if let rwy = proc.associatedRunwayDesignator {
                                    Text("RWY \(rwy)")
                                        .font(.system(size: 8.5, weight: .heavy, design: .monospaced))
                                        .padding(.horizontal, 5)
                                        .padding(.vertical, 1.5)
                                        .background(PadFplPalette.confirmed.opacity(0.16), in: Capsule())
                                        .foregroundStyle(PadFplPalette.confirmed)
                                }
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(
                                isSelected ? PadFplPalette.plannedRoute.opacity(0.20) : PadFplPalette.surfaceWell,
                                in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                            )
                            .foregroundStyle(isSelected ? PadFplPalette.plannedRoute : .primary)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            if let proc = selectedProcedure {
                transitionAndPlateControls(for: proc)
            }
        }
    }

    @ViewBuilder
    private var activeLoadedProceduresStrip: some View {
        let loaded = [
            controller.activeDepartureProcedure,
            controller.activeArrivalProcedure,
            controller.activeApproachProcedure,
        ].compactMap { $0 }
        if !loaded.isEmpty {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    Text("ACTIVE:")
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .foregroundStyle(.secondary)
                    ForEach(loaded) { sel in
                        HStack(spacing: 4) {
                            Text(sel.summaryLabel)
                                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                                .foregroundStyle(PadFplPalette.confirmed)
                            Button {
                                controller.clearLoadedProcedure(kind: sel.kind)
                            } label: {
                                Image(systemName: "xmark.circle.fill")
                                    .font(.system(size: 10))
                                    .foregroundStyle(.secondary)
                            }
                            .buttonStyle(.plain)
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3.5)
                        .background(PadFplPalette.confirmed.opacity(0.14), in: Capsule())
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func transitionAndPlateControls(for proc: CifpProcedureSummary) -> some View {
        let feeders = proc.enrouteOrFeederTransitions
        let rwys = proc.runwayTransitions
        let plateDesc = controller.resolvePlateDescriptor(for: proc)
        let assembledPreview = controller.activeCifpDatabase?.assembleProcedure(
            for: proc,
            runwayTransitionIdent: selectedRunwayTransition,
            enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : selectedEnrouteOrFeederTransition,
            isVectorsToFinal: proc.kind == .approach && isVectorsToFinal,
            partialStartFixIdent: proc.kind == .sid ? partialStartFixIdent : nil,
            partialExitFixIdent: proc.kind == .sid ? partialExitFixIdent : nil,
            includeMissedApproach: includeMissedApproach
        )

        VStack(alignment: .leading, spacing: 8) {
            if proc.kind == .approach {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Text("IAF / Vectors:")
                            .font(.system(size: 10, weight: .semibold, design: .monospaced))
                            .foregroundStyle(.secondary)

                        transitionChip(
                            title: "Vectors to Final (VTF)",
                            isSelected: isVectorsToFinal
                        ) {
                            isVectorsToFinal = true
                            selectedEnrouteOrFeederTransition = nil
                            pushLivePreview()
                        }

                        if feeders.isEmpty {
                            transitionChip(
                                title: "Full Core (IAF)",
                                isSelected: !isVectorsToFinal
                            ) {
                                isVectorsToFinal = false
                                selectedEnrouteOrFeederTransition = nil
                                pushLivePreview()
                            }
                        } else {
                            transitionChip(
                                title: "Core Only",
                                isSelected: !isVectorsToFinal && selectedEnrouteOrFeederTransition == nil
                            ) {
                                isVectorsToFinal = false
                                selectedEnrouteOrFeederTransition = nil
                                pushLivePreview()
                            }

                            ForEach(feeders) { tr in
                                transitionChip(
                                    title: "IAF \(tr.ident)",
                                    isSelected: !isVectorsToFinal && selectedEnrouteOrFeederTransition == tr.ident
                                ) {
                                    isVectorsToFinal = false
                                    selectedEnrouteOrFeederTransition = tr.ident
                                    pushLivePreview()
                                }
                            }
                        }
                    }
                }
            } else if !feeders.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Text(proc.kind == .sid ? "Enroute Exit:" : "Transition:")
                            .font(.system(size: 10, weight: .semibold, design: .monospaced))
                            .foregroundStyle(.secondary)

                        transitionChip(
                            title: proc.kind == .sid ? "Core Only (Partial)" : "Core Only",
                            isSelected: selectedEnrouteOrFeederTransition == nil
                        ) {
                            selectedEnrouteOrFeederTransition = nil
                        }

                        ForEach(feeders) { tr in
                            transitionChip(
                                title: tr.ident,
                                isSelected: selectedEnrouteOrFeederTransition == tr.ident
                            ) {
                                selectedEnrouteOrFeederTransition = tr.ident
                            }
                        }
                    }
                }
            }

            if !rwys.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Text("Runway:")
                            .font(.system(size: 10, weight: .semibold, design: .monospaced))
                            .foregroundStyle(.secondary)

                        if proc.kind == .sid && rwys.count > 1 {
                            transitionChip(
                                title: "All (No RWY)",
                                isSelected: selectedRunwayTransition == nil
                            ) {
                                selectedRunwayTransition = nil
                            }
                        }

                        ForEach(rwys) { tr in
                            transitionChip(
                                title: tr.ident,
                                isSelected: selectedRunwayTransition == tr.ident
                            ) {
                                selectedRunwayTransition = tr.ident
                            }
                        }
                    }
                }
            }

            if let preview = assembledPreview {
                procedureLegsPreviewStrip(proc: proc, preview: preview)
            }

            HStack(spacing: 8) {
                if proc.kind == .approach {
                    Toggle("Missed", isOn: $includeMissedApproach)
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .tint(PadFplPalette.plannedRoute)
                        .toggleStyle(.switch)
                        .controlSize(.mini)
                        .onChange(of: includeMissedApproach) { _, _ in
                            pushLivePreview()
                        }
                }

                if plateDesc?.supportsMapOverlay == true {
                    Toggle("Pin Plate", isOn: $pinPlateOnAdd)
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .tint(PadFplPalette.confirmed)
                        .toggleStyle(.switch)
                        .controlSize(.mini)
                }

                Spacer(minLength: 4)

                if let plateDesc {
                    Button {
                        onInspectPlate(
                            PresentedPlateRequest(
                                descriptor: plateDesc,
                                procedure: proc,
                                runwayTransitionIdent: selectedRunwayTransition,
                                enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : selectedEnrouteOrFeederTransition
                            )
                        )
                    } label: {
                        Label("View Plate", systemImage: "doc.text.magnifyingglass")
                            .font(.system(size: 11, weight: .bold, design: .monospaced))
                    }
                    .buttonStyle(.bordered)
                    .tint(PadFplPalette.plannedRoute)
                    .controlSize(.small)

                    if plateDesc.supportsMapOverlay {
                        Button {
                            if let pinned = controller.pinPlateToMap(
                                plateDesc,
                                procedure: proc,
                                runwayTransitionIdent: selectedRunwayTransition,
                                enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : selectedEnrouteOrFeederTransition
                            ) {
                                statusBanner = "Pinned \(proc.airportIdent) \(proc.humanTitle) plate onto moving map"
                                onPinnedPlateToMap(pinned)
                            } else {
                                statusBanner = controller.lastPlatePinError ?? "Unable to georeference \(proc.airportIdent) \(proc.humanTitle)"
                            }
                        } label: {
                            Label("Plate on Map", systemImage: "map.fill")
                                .font(.system(size: 11, weight: .bold, design: .monospaced))
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(PadFplPalette.plannedRoute)
                        .controlSize(.small)
                    }
                } else {
                    Label("No d-TPP", systemImage: "arrow.down.doc")
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 5)
                        .background(PadFplPalette.surfaceWell, in: Capsule())
                }

                Button {
                    let count = controller.applyCifpProcedure(
                        proc,
                        runwayTransitionIdent: selectedRunwayTransition,
                        enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : selectedEnrouteOrFeederTransition,
                        isVectorsToFinal: proc.kind == .approach && isVectorsToFinal,
                        partialStartFixIdent: proc.kind == .sid ? partialStartFixIdent : nil,
                        partialExitFixIdent: proc.kind == .sid ? partialExitFixIdent : nil,
                        includeMissedApproach: includeMissedApproach
                    )
                    let via: String = if proc.kind == .approach && isVectorsToFinal {
                        "Vectors to Final"
                    } else if proc.kind == .sid && (partialStartFixIdent != nil || partialExitFixIdent != nil) {
                        "Partial SID"
                    } else {
                        selectedEnrouteOrFeederTransition ?? selectedRunwayTransition ?? "Core"
                    }
                    if pinPlateOnAdd, let plateDesc, plateDesc.supportsMapOverlay,
                       let pinned = controller.pinPlateToMap(
                           plateDesc,
                           procedure: proc,
                           runwayTransitionIdent: selectedRunwayTransition,
                           enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : selectedEnrouteOrFeederTransition
                       ) {
                        statusBanner = "Loaded & pinned \(proc.airportIdent) \(proc.humanTitle) (\(via), \(count) fixes)"
                        onPinnedPlateToMap(pinned)
                    } else {
                        statusBanner = "Loaded \(proc.airportIdent) \(proc.humanTitle) (\(via), \(count) fixes)"
                    }
                } label: {
                    Label("Add to Route", systemImage: "plus.circle.fill")
                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                }
                .buttonStyle(.borderedProminent)
                .tint(PadFplPalette.activeLeg)
                .controlSize(.small)
            }
        }
    }

    @ViewBuilder
    private func procedureLegsPreviewStrip(
        proc: CifpProcedureSummary,
        preview: CifpAssembledProcedure
    ) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Text(proc.kind == .sid ? "LEGS PREVIEW (TAP FIX TO TRIM PARTIAL SID)" : "PROCEDURE LEGS PREVIEW")
                    .font(.system(size: 9, weight: .heavy, design: .monospaced))
                    .foregroundStyle(.secondary)

                Spacer()

                if proc.kind == .sid && (partialStartFixIdent != nil || partialExitFixIdent != nil) {
                    Button("Reset Partial") {
                        partialStartFixIdent = nil
                        partialExitFixIdent = nil
                    }
                    .font(.system(size: 9.5, weight: .bold))
                    .buttonStyle(.bordered)
                    .tint(PadFplPalette.plannedRoute)
                    .controlSize(.mini)
                }
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 5) {
                    if proc.kind == .approach && isVectorsToFinal {
                        Text("VTF EXTN 5 NM")
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .padding(.horizontal, 7)
                            .padding(.vertical, 3.5)
                            .background(PadFplPalette.activeLeg.opacity(0.18), in: Capsule())
                            .foregroundStyle(PadFplPalette.activeLeg)
                    } else if preview.hasVectorLegs {
                        Text("RADAR VECTORS")
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .padding(.horizontal, 7)
                            .padding(.vertical, 3.5)
                            .background(PadFplPalette.caution.opacity(0.18), in: Capsule())
                            .foregroundStyle(PadFplPalette.caution)
                    }

                    ForEach(Array(preview.waypoints.enumerated()), id: \.offset) { idx, wp in
                        let chipLabel: String = {
                            var s = wp.ident
                            if !wp.procedureRoleTag.isEmpty { s += " (\(wp.procedureRoleTag))" }
                            if wp.turnType == .flyOver { s += " ◎" }
                            if !wp.altitudeConstraint.conciseLabel.isEmpty { s += " \(wp.altitudeConstraint.conciseLabel)" }
                            return s
                        }()
                        let canTrimSid = (proc.kind == .sid && preview.waypoints.count >= 2)
                        Button {
                            guard canTrimSid else { return }
                            if idx == 0 {
                                partialStartFixIdent = nil
                            } else if partialStartFixIdent == nil {
                                partialStartFixIdent = wp.ident
                            } else {
                                partialExitFixIdent = wp.ident
                            }
                        } label: {
                            Text(chipLabel)
                                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                                .padding(.horizontal, 7)
                                .padding(.vertical, 3.5)
                                .background(
                                    (wp.ident == partialStartFixIdent || wp.ident == partialExitFixIdent)
                                        ? PadFplPalette.confirmed.opacity(0.20)
                                        : PadFplPalette.surfaceWell,
                                    in: Capsule()
                                )
                                .foregroundStyle(
                                    wp.procedureRoleTag.contains("FAF") || wp.procedureRoleTag.contains("IAF")
                                        ? PadFplPalette.plannedRoute
                                        : .primary
                                )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            if preview.isPartial || preview.hasVectorLegs || preview.isVectorsToFinal {
                let note: String = if preview.isVectorsToFinal {
                    "VTF trims feeder IAFs and draws 5 NM extended final inbound to \(preview.vtfFafIdent ?? "FAF"). GPS 175 accepts `:AP:\(proc.procedureIdent)`."
                } else if preview.isPartial {
                    "Partial SID — automatically expands as explicit `:F:` fixes when sent to Garmin panel."
                } else {
                    "Contains heading/vector legs (`VA/VI/VM`) — radar vectors expected."
                }
                Text(note)
                    .font(.system(size: 9.5))
                    .foregroundStyle(.secondary)
            }
        }
    }

    // MARK: - Standalone Airport Diagrams & Terminal Plates (`Plates` Tab)

    @ViewBuilder
    private var standalonePlatesBody: some View {
        let plates = allRouteAirportPlates
        if controller.plateLibrary.isEmpty {
            Text("No current procedure charts on this iPad — download them in Downloads.")
                .font(.caption)
                .foregroundStyle(PadFplPalette.caution)
        } else if plates.isEmpty {
            Text("No downloaded d-TPP charts for \(arrivalAirportCode ?? departureAirportCode ?? "this airport") on this iPad — download its d-TPP volume in Downloads.")
                .font(.caption)
                .foregroundStyle(.secondary)
        } else {
            VStack(alignment: .leading, spacing: 5) {
                ForEach(plates.prefix(12)) { plate in
                    HStack(spacing: 8) {
                        Text(plate.airportIdent)
                            .font(.system(size: 11, weight: .heavy, design: .monospaced))
                            .foregroundStyle(PadFplPalette.plannedRoute)
                            .frame(width: 44, alignment: .leading)

                        Text(plate.kind.badge)
                            .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(PadFplPalette.surfaceWell, in: Capsule())
                            .foregroundStyle(.secondary)

                        Text(plate.title)
                            .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(.primary)
                            .lineLimit(1)

                        Spacer(minLength: 4)

                        if plate.supportsMapOverlay {
                            Button("Plate on Map") {
                                if let pinned = controller.pinPlateToMap(plate) {
                                    onPinnedPlateToMap(pinned)
                                } else {
                                    statusBanner = controller.lastPlatePinError ?? "Unable to georeference \(plate.airportIdent) \(plate.title)"
                                }
                            }
                            .buttonStyle(.bordered)
                            .tint(PadFplPalette.plannedRoute)
                            .controlSize(.mini)
                            .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                        }

                        Button("View") {
                            onInspectPlate(
                                PresentedPlateRequest(
                                    descriptor: plate,
                                    procedure: nil,
                                    runwayTransitionIdent: nil,
                                    enrouteOrFeederTransitionIdent: nil
                                )
                            )
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(PadFplPalette.plannedRoute)
                        .controlSize(.mini)
                        .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                    }
                    .padding(.horizontal, 9)
                    .padding(.vertical, 6)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
            }
        }
    }

    private func transitionChip(title: String, isSelected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 10, weight: .bold, design: .monospaced))
                .padding(.horizontal, 9)
                .padding(.vertical, 4)
                .background(
                    isSelected ? PadFplPalette.plannedRoute.opacity(0.20) : PadFplPalette.surfaceWell,
                    in: Capsule()
                )
                .foregroundStyle(isSelected ? PadFplPalette.plannedRoute : .secondary)
        }
        .buttonStyle(.plain)
    }

    private func syncDefaultSelection() {
        if let arr = arrivalAirportCode,
           !controller.availableCifpProcedures(forAirport: arr, kind: .approach).isEmpty {
            if activeTab != .airportPlates {
                activeTab = .approach
            }
        } else if let dep = departureAirportCode,
                  !controller.availableCifpProcedures(forAirport: dep, kind: .sid).isEmpty {
            if activeTab != .airportPlates {
                activeTab = .departure
            }
        }
        syncTransitionsForCurrentProcedure()
    }

    private func syncTransitionsForCurrentProcedure() {
        if let proc = selectedProcedure {
            selectedProcedureId = proc.id
            syncTransitions(for: proc)
        }
    }

    private func syncTransitions(for proc: CifpProcedureSummary) {
        partialStartFixIdent = nil
        partialExitFixIdent = nil
        if let curEnr = selectedEnrouteOrFeederTransition,
           proc.enrouteOrFeederTransitions.contains(where: { $0.ident == curEnr }) {
            // Keep valid feeder/enroute transition.
        } else {
            selectedEnrouteOrFeederTransition = proc.enrouteOrFeederTransitions.first?.ident
        }

        if let curRwy = selectedRunwayTransition,
           proc.runwayTransitions.contains(where: { $0.ident == curRwy }) {
            // Keep valid runway transition.
        } else {
            selectedRunwayTransition = proc.runwayTransitions.first?.ident
        }
        pushLivePreview()
    }

    private func pushLivePreview() {
        guard activeTab != .airportPlates, let proc = selectedProcedure else {
            controller.setProcedurePreview(nil)
            return
        }
        controller.setProcedurePreview(
            proc,
            runwayTransitionIdent: selectedRunwayTransition,
            enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : selectedEnrouteOrFeederTransition,
            includeMissedApproach: includeMissedApproach
        )
    }
}
