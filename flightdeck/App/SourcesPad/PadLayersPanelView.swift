import SwiftUI
import FlightDeckKit

/// Top-leading icon-only Layers button (`square.3.layers.3d`, zero text on the button)
/// and its adaptive 2-column Liquid Glass Surface + Chart + Airmass Weather + Phase Traffic popover.
struct PadLayersControlCluster: View {
    @Bindable var controller: FlightDeckController
    @Binding var layers: PadLayerConfiguration
    @Binding var isExpanded: Bool
    @Binding var activeSubmenu: LayersSubmenuPage?
    let effectiveZoom: Double
    let onSelectPrimaryBody: (PrimaryCelestialBody) -> Void
    let onOpenDownloads: () -> Void

    @Namespace private var layersNamespace

    private var hasSuppressedLayerAlert: Bool {
        guard controller.primaryBody == .earth else { return false }
        let store = controller.dataPackStore
        if layers.airspace3D, !store.validity(for: .faaNasrAirspace).isValidForUse {
            return true
        }
        if layers.aeroNavOverlay, store.validity(for: .faaNasrWaypoints).isExpiredInvalid {
            return true
        }
        if layers.airportSurface, layers.airportRunways, store.validity(for: .faaAirportSurface).isExpiredInvalid {
            return true
        }
        switch layers.aeroChart {
        case .none:
            return false
        case .usVfr:
            return !store.usVfrChartStatus().isValidForUse
        case .ifrLow:
            return !store.validity(for: .faaIfrLow).isValidForUse
        case .ifrHigh:
            return !store.validity(for: .faaIfrHigh).isValidForUse
        }
    }

    var body: some View {
        PadGlassContainer(spacing: 10) {
            VStack(alignment: .leading, spacing: 10) {
                if !isExpanded {
                    Button {
                        isExpanded = true
                    } label: {
                        ZStack(alignment: .topTrailing) {
                            Image(systemName: controller.primaryBody == .earth ? "square.3.layers.3d" : controller.primaryBody.symbolName)
                                .font(.system(size: 18, weight: .semibold))
                                .foregroundStyle(PadTheme.value)
                                .frame(width: PadMetrics.buttonSize, height: PadMetrics.buttonSize)
                                .contentShape(Circle())

                            if hasSuppressedLayerAlert {
                                Circle()
                                    .fill(PadTheme.warning)
                                    .frame(width: 10, height: 10)
                                    .offset(x: -1, y: 1)
                            } else if controller.primaryBody != .earth {
                                Circle()
                                    .fill(PadTheme.caution)
                                    .frame(width: 9, height: 9)
                                    .offset(x: -2, y: 2)
                            }
                        }
                    }
                    .buttonStyle(.plain)
                    .padClearGlassCircle()
                    .padGlassEffectID("flightdeck.layers.button", in: layersNamespace)
                    .transition(.scale(scale: 0.9, anchor: .topLeading).combined(with: .opacity))
                    .accessibilityLabel("Map Layers and Reference Body")
                } else {
                    PadLayersPanelCard(
                        controller: controller,
                        layers: $layers,
                        activeSubmenu: $activeSubmenu,
                        effectiveZoom: effectiveZoom,
                        onSelectPrimaryBody: onSelectPrimaryBody,
                        onOpenDownloads: {
                            isExpanded = false
                            activeSubmenu = nil
                            onOpenDownloads()
                        },
                        onClose: {
                            isExpanded = false
                            activeSubmenu = nil
                        }
                    )
                    .padGlassEffectID("flightdeck.layers.card", in: layersNamespace)
                    .padGlassMatchedGeometryTransition()
                    .transition(.scale(scale: 0.18, anchor: .topLeading).combined(with: .opacity))
                }
            }
        }
        .animation(.spring(response: 0.34, dampingFraction: 0.82), value: isExpanded)
    }
}

/// Adaptive 2-column (landscape/regular) or stacked (compact) Liquid Glass Layers popover.
private struct PadLayersPanelCard: View {
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Bindable var controller: FlightDeckController
    @Binding var layers: PadLayerConfiguration
    @Binding var activeSubmenu: LayersSubmenuPage?
    let effectiveZoom: Double
    let onSelectPrimaryBody: (PrimaryCelestialBody) -> Void
    let onOpenDownloads: () -> Void
    let onClose: () -> Void

    private var useTwoColumns: Bool {
        sizeClass == .regular && activeSubmenu == nil && controller.primaryBody == .earth
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerBar
                .padding(.horizontal, 14)
                .padding(.top, 11)
                .padding(.bottom, 9)

            Divider().overlay(Color.white.opacity(0.10))

            ScrollView(.vertical, showsIndicators: true) {
                panelBodyContent
            }
            .frame(maxHeight: 540)
        }
        .frame(width: useTwoColumns ? 572 : 356)
        .fixedSize(horizontal: false, vertical: true)
        .padGlassPanelSurface(cornerRadius: 18)
    }

    @ViewBuilder
    private var panelBodyContent: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let submenu = activeSubmenu {
                submenuContent(for: submenu)
            } else if controller.primaryBody == .earth {
                if useTwoColumns {
                    HStack(alignment: .top, spacing: 14) {
                        leftChartsColumn
                            .frame(maxWidth: .infinity)
                        rightOverlaysColumn
                            .frame(maxWidth: .infinity)
                    }
                } else {
                    leftChartsColumn
                    Divider().overlay(Color.white.opacity(0.10))
                    rightOverlaysColumn
                }
            } else {
                nonEarthNoticeSection
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
    }

    // MARK: - Header Bar

    private var headerBar: some View {
        HStack(spacing: 8) {
            if let submenu = activeSubmenu {
                Button {
                    withAnimation(.easeInOut(duration: 0.18)) {
                        activeSubmenu = nil
                    }
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "chevron.left")
                            .font(.caption.weight(.bold))
                        Text("Layers")
                            .font(.caption.weight(.semibold))
                    }
                    .foregroundStyle(PadTheme.accent)
                }
                .buttonStyle(.plain)

                Spacer(minLength: 4)

                Text(submenu.title)
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(PadTheme.value)
                    .lineLimit(1)

                Spacer(minLength: 4)
            } else {
                Text("Layers")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(PadTheme.value)

                Spacer()

                if controller.primaryBody == .earth {
                    downloadsHeaderButton
                }

                planetMenuButton
            }

            if #available(iOS 26.0, *) {
                Button(role: .close, action: onClose) {
                    Image(systemName: "xmark")
                        .font(.system(size: 16, weight: .regular))
                        .frame(width: 28, height: 28)
                }
                .padGlassCloseButtonStyle()
                .accessibilityLabel("Close Layers Panel")
            } else {
                Button(action: onClose) {
                    Image(systemName: "xmark")
                        .font(.system(size: 16, weight: .regular))
                        .frame(width: 28, height: 28)
                }
                .padGlassCloseButtonStyle()
                .accessibilityLabel("Close Layers Panel")
            }
        }
    }

    private var downloadsHeaderButton: some View {
        let store = controller.dataPackStore
        let health = store.overallHealthSummary()
        let isBusy = store.activity.isBusy
        let pct = Int(store.activity.overallFraction * 100)
        let tint: Color = health.hasExpired ? PadTheme.warning : (isBusy ? PadTheme.accent : PadTheme.active)
        let iconName = health.hasExpired ? "exclamationmark.arrow.triangle.2.circlepath" : "arrow.down.circle.fill"
        let titleText = health.hasExpired ? "EXPIRED" : (isBusy ? "DL \(pct)%" : "Downloads")
        return Button(action: onOpenDownloads) {
            HStack(spacing: 4) {
                Image(systemName: iconName)
                    .font(.system(size: 11, weight: .semibold))
                Text(titleText)
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .monospacedDigit()
            }
            .foregroundStyle(tint)
            .padding(.horizontal, 8)
            .frame(minHeight: 26)
            .background(tint.opacity(0.16), in: Capsule())
            .overlay(Capsule().strokeBorder(tint.opacity(0.45), lineWidth: 0.7))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Offline Downloads and AIRAC Cycles")
    }

    private var planetMenuButton: some View {
        Menu {
            Section("Reference Celestial Body") {
                ForEach(PrimaryCelestialBody.allCases) { option in
                    Button {
                        onSelectPrimaryBody(option)
                    } label: {
                        HStack {
                            Label("\(option.rawValue) · \(option.figureSummary)", systemImage: option.symbolName)
                            if controller.primaryBody == option {
                                Image(systemName: "checkmark")
                            }
                        }
                    }
                }
            }
            if controller.primaryBody == .earth {
                Section("Earth Vertical Datum") {
                    ForEach(EarthVerticalDatum.allCases) { datum in
                        Button {
                            controller.setEarthVerticalDatum(datum)
                        } label: {
                            HStack {
                                Text(datum.title)
                                if controller.earthVerticalDatum == datum {
                                    Image(systemName: "checkmark")
                                }
                            }
                        }
                    }
                }
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: controller.primaryBody.symbolName)
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundStyle(controller.primaryBody == .earth ? PadTheme.value : PadTheme.caution)
                if controller.primaryBody != .earth {
                    Text(controller.primaryBody.rawValue.uppercased())
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .foregroundStyle(PadTheme.caution)
                }
            }
            .padding(.horizontal, controller.primaryBody == .earth ? 0 : 8)
            .frame(minWidth: 28, minHeight: 28)
            .background(Color.white.opacity(0.08), in: Capsule())
            .overlay(
                Capsule()
                    .strokeBorder(
                        controller.primaryBody == .earth ? Color.white.opacity(0.14) : PadTheme.caution.opacity(0.65),
                        lineWidth: 0.7
                    )
            )
        }
        .accessibilityLabel("Select Celestial Reference Body")
    }

    // MARK: - Left Column: Base & Charts

    private var leftChartsColumn: some View {
        VStack(alignment: .leading, spacing: 11) {
            aeronauticalToggleRow
            aeroChartSection
            surfaceSection
            if controller.pinnedMapPlate != nil {
                plateOverlayRow
            }
        }
    }

    private var aeronauticalToggleRow: some View {
        let navValidity = controller.dataPackStore.validity(for: .faaNasrWaypoints)
        let sub = navValidity.isValidForUse
            ? "Airports · NAVAIDs · Airways · Fixes"
            : "\(navValidity.badgeText) — Suppressed"
        return HStack(spacing: 8) {
            Button {
                withAnimation(.easeInOut(duration: 0.18)) {
                    activeSubmenu = .trafficRunways
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "airplane.circle.fill")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(layers.aeroNavOverlay ? PadTheme.accent : PadTheme.label)
                        .frame(width: 18)
                    VStack(alignment: .leading, spacing: 1) {
                        Text("Aeronautical")
                            .font(.caption.weight(.bold))
                            .foregroundStyle(PadTheme.value)
                        Text(sub)
                            .font(.system(size: 9.5))
                            .foregroundStyle(PadTheme.label)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(PadTheme.label)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Toggle("", isOn: $layers.aeroNavOverlay)
                .labelsHidden()
                .toggleStyle(.switch)
                .controlSize(.mini)
                .tint(PadTheme.accent)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .padGlassGroupedSurface(cornerRadius: 11)
    }

    private var aeroChartSection: some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text("CHART OVERLAY")
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(PadTheme.label)
                Spacer()
                Text(activeScaleDescription.text)
                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(activeScaleDescription.tint)
            }

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 6) {
                ForEach(EarthAeroChart.allCases) { chart in
                    let selected = (layers.aeroChart == chart)
                    let packTag = chartPackPill(for: chart)
                    Button {
                        layers.aeroChart = chart
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 5) {
                                Image(systemName: chart.symbolName)
                                    .font(.caption.weight(.semibold))
                                    .foregroundStyle(selected ? PadTheme.accent : PadTheme.label)
                                Text(chart.rawValue)
                                    .font(.caption.weight(.bold))
                                    .foregroundStyle(selected ? PadTheme.value : PadTheme.value.opacity(0.88))
                                    .lineLimit(1)
                                Spacer(minLength: 0)
                                if let packTag {
                                    Text(packTag.text)
                                        .font(.system(size: 7.5, weight: .heavy, design: .monospaced))
                                        .padding(.horizontal, 4)
                                        .padding(.vertical, 1)
                                        .background(packTag.tint.opacity(0.20), in: Capsule())
                                        .foregroundStyle(packTag.tint)
                                }
                            }
                            Text(chart.subtitle)
                                .font(.system(size: 9))
                                .foregroundStyle(PadTheme.label)
                                .lineLimit(1)
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 6.5)
                        .padGlassGroupedSurface(cornerRadius: 10, selected: selected, tint: PadTheme.accent)
                    }
                    .buttonStyle(.plain)
                }
            }

            if layers.hasActiveAeroChart {
                HStack(spacing: 8) {
                    Text("Opacity")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(PadTheme.label)
                    Slider(value: $layers.chartOpacity, in: 0.35...1.0, step: 0.05)
                        .tint(PadTheme.accent)
                    Text(String(format: "%.0f%%", layers.chartOpacity * 100.0))
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(PadTheme.value)
                        .frame(width: 34, alignment: .trailing)
                }
            }
        }
    }

    private var surfaceSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("BASE SURFACE")
                .font(.system(size: 10, weight: .bold, design: .monospaced))
                .foregroundStyle(PadTheme.label)

            HStack(spacing: 6) {
                ForEach(EarthBaseSurface.allCases) { surf in
                    let selected = (layers.baseSurface == surf)
                    Button {
                        layers.baseSurface = surf
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: surf.symbolName)
                                .font(.caption2.weight(.semibold))
                                .foregroundStyle(selected ? PadTheme.accent : PadTheme.label)
                            Text(surf.rawValue)
                                .font(.caption2.weight(.bold))
                                .foregroundStyle(selected ? PadTheme.value : PadTheme.value.opacity(0.86))
                                .lineLimit(1)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 7)
                        .padGlassGroupedSurface(cornerRadius: 10, selected: selected, tint: PadTheme.accent)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private var plateOverlayRow: some View {
        Toggle(isOn: Binding(
            get: { controller.pinnedPlateVisible },
            set: {
                controller.pinnedPlateVisible = $0
                layers.georeferencedPlateVisible = $0
            }
        )) {
            Label("Georeferenced Plate", systemImage: "doc.viewfinder.fill")
                .font(.caption.weight(.semibold))
                .foregroundStyle(PadTheme.value)
        }
        .toggleStyle(.switch)
        .controlSize(.mini)
        .tint(PadTheme.accent)
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .padGlassGroupedSurface(cornerRadius: 11)
    }

    // MARK: - Right Column: Operational Overlays

    private var rightOverlaysColumn: some View {
        VStack(alignment: .leading, spacing: 7) {
            trafficCardSection
            weatherAirmassRow
            airspaceCardSection
            noticesTfrRow
            simpleToggleRow(
                title: "Airport Surface & Runways",
                icon: "road.lanes",
                isOn: $layers.airportSurface
            )
            simpleToggleRow(
                title: "Flight Plan Route",
                icon: "point.topleft.down.to.point.bottomright.curvepath.fill",
                isOn: $layers.flightPlanRoute
            )
            terrainSafetyRow
        }
    }

    private var trafficCardSection: some View {
        let st = controller.panelStatus
        let total = max(st.totalTracks - st.omittedOwnshipTracks, 0)
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "airplane.radar")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(layers.adsbTraffic ? PadTheme.accent : PadTheme.label)
                    .frame(width: 18)
                Text("Traffic")
                    .font(.caption.weight(.bold))
                    .foregroundStyle(PadTheme.value)
                Text("\(st.visibleTracks)/\(total) · \(st.ownshipPhase)")
                    .font(.system(size: 9, weight: .bold, design: .monospaced))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1.5)
                    .background(Color.white.opacity(0.09), in: Capsule())
                    .foregroundStyle(PadTheme.value.opacity(0.88))
                Spacer(minLength: 4)
                Toggle("", isOn: $layers.adsbTraffic)
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .controlSize(.mini)
                    .tint(PadTheme.accent)
            }

            if layers.adsbTraffic {
                Picker("Traffic Filter", selection: $layers.trafficFilterMode) {
                    ForEach(TrafficFilterMode.allCases) { mode in
                        Text(mode.label).tag(mode)
                    }
                }
                .pickerStyle(.segmented)

                HStack(spacing: 8) {
                    Text("Internet Traffic")
                        .font(.system(size: 10.5, weight: .medium))
                        .foregroundStyle(PadTheme.label)
                    Spacer()
                    Toggle("", isOn: Binding(
                        get: { controller.internetAdsbEnabled },
                        set: { controller.setInternetAdsbEnabled($0, persist: true) }
                    ))
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .controlSize(.mini)
                    .tint(PadTheme.accent)
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .padGlassGroupedSurface(cornerRadius: 11)
    }

    private var weatherAirmassRow: some View {
        let src = controller.airmassSummary.primarySource
        let isLive = src == "FIS-B" || src == "AWC" || src == "Briefing"
        return HStack(spacing: 8) {
            Button {
                withAnimation(.easeInOut(duration: 0.18)) {
                    activeSubmenu = .weather
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "cloud.sun.rain.fill")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(layers.weatherMasterStub ? PadTheme.accent : PadTheme.label)
                        .frame(width: 18)
                    VStack(alignment: .leading, spacing: 1) {
                        HStack(spacing: 5) {
                            Text("Weather (Airmass)")
                                .font(.caption.weight(.bold))
                                .foregroundStyle(PadTheme.value)
                            badgePill(text: src, tint: isLive ? PadTheme.active : PadTheme.caution)
                        }
                        Text("Radar · METAR · AIRMET/SIGMET")
                            .font(.system(size: 9.5))
                            .foregroundStyle(PadTheme.label)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(PadTheme.label)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Toggle("", isOn: $layers.weatherMasterStub)
                .labelsHidden()
                .toggleStyle(.switch)
                .controlSize(.mini)
                .tint(PadTheme.accent)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .padGlassGroupedSurface(cornerRadius: 11)
    }

    private var airspaceCardSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Button {
                    withAnimation(.easeInOut(duration: 0.18)) {
                        activeSubmenu = .airspace
                    }
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "cube.transparent.fill")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(layers.airspace3D ? PadTheme.accent : PadTheme.label)
                            .frame(width: 18)
                        VStack(alignment: .leading, spacing: 1) {
                            Text("Airspace")
                                .font(.caption.weight(.bold))
                                .foregroundStyle(PadTheme.value)
                            Text(layers.airspaceSummaryBadge)
                                .font(.system(size: 9.5))
                                .foregroundStyle(PadTheme.label)
                                .lineLimit(1)
                        }
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(PadTheme.label)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Toggle("", isOn: $layers.airspace3D)
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .controlSize(.mini)
                    .tint(PadTheme.accent)
            }

            if layers.airspace3D {
                HStack(spacing: 6) {
                    Text("Altitude Cap")
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundStyle(PadTheme.label)
                    if layers.airspaceAltitudeCapEnabled {
                        ForEach([2_000, 3_000, 5_000], id: \.self) { stepFt in
                            let sel = layers.airspaceAltitudeCapAboveFt == stepFt
                            Button("+\(stepFt / 1_000)k'") {
                                layers.airspaceAltitudeCapAboveFt = stepFt
                            }
                            .buttonStyle(.plain)
                            .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(sel ? PadTheme.accent.opacity(0.24) : Color.white.opacity(0.06), in: Capsule())
                            .foregroundStyle(sel ? PadTheme.value : PadTheme.label)
                        }
                    } else {
                        Text("P/R/W/TFR always shown")
                            .font(.system(size: 9))
                            .foregroundStyle(PadTheme.label)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 2)
                    Toggle("", isOn: $layers.airspaceAltitudeCapEnabled)
                        .labelsHidden()
                        .toggleStyle(.switch)
                        .controlSize(.mini)
                        .tint(PadTheme.accent)
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .padGlassGroupedSurface(cornerRadius: 11)
    }

    private var noticesTfrRow: some View {
        VStack(spacing: 6) {
            HStack(spacing: 8) {
                Image(systemName: "exclamationmark.shield.fill")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(layers.noticesTfrVisible ? PadTheme.accent : PadTheme.label)
                    .frame(width: 18)
                VStack(alignment: .leading, spacing: 1) {
                    Text("TFRs & Security Airspace")
                        .font(.caption.weight(.bold))
                        .foregroundStyle(PadTheme.value)
                    Text("Temporary flight restrictions & DC SFRA/FRZ (stays active)")
                        .font(.system(size: 9))
                        .foregroundStyle(PadTheme.label)
                        .lineLimit(1)
                }
                Spacer(minLength: 4)
                Toggle("", isOn: $layers.noticesTfrVisible)
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .controlSize(.mini)
                    .tint(PadTheme.accent)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .padGlassGroupedSurface(cornerRadius: 11)

            HStack(spacing: 8) {
                Image(systemName: "doc.text.magnifyingglass")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(layers.briefingOverlayVisible ? PadTheme.accent : PadTheme.label)
                    .frame(width: 18)
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 5) {
                        Text("Route Briefing Overlay")
                            .font(.caption.weight(.bold))
                            .foregroundStyle(PadTheme.value)
                        if controller.activeBriefing != nil {
                            badgePill(text: "BRIEFED", tint: PadTheme.active)
                        }
                    }
                    Text("Airport NOTAM badges, UAS zones, closures & tour highlights")
                        .font(.system(size: 9))
                        .foregroundStyle(PadTheme.label)
                        .lineLimit(1)
                }
                Spacer(minLength: 4)
                Toggle("", isOn: $layers.briefingOverlayVisible)
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .controlSize(.mini)
                    .tint(PadTheme.accent)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .padGlassGroupedSurface(cornerRadius: 11)
        }
    }

    private func simpleToggleRow(title: String, icon: String, isOn: Binding<Bool>) -> some View {
        HStack(spacing: 8) {
            Image(systemName: icon)
                .font(.caption.weight(.semibold))
                .foregroundStyle(isOn.wrappedValue ? PadTheme.accent : PadTheme.label)
                .frame(width: 18)
            Text(title)
                .font(.caption.weight(.bold))
                .foregroundStyle(PadTheme.value)
                .lineLimit(1)
            Spacer(minLength: 4)
            Toggle("", isOn: isOn)
                .labelsHidden()
                .toggleStyle(.switch)
                .controlSize(.mini)
                .tint(PadTheme.accent)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .padGlassGroupedSurface(cornerRadius: 11)
    }

    private var terrainSafetyRow: some View {
        HStack(spacing: 8) {
            Button {
                withAnimation(.easeInOut(duration: 0.18)) {
                    activeSubmenu = .terrainSafety
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "mountain.2.circle.fill")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(layers.terrain3D ? PadTheme.accent : PadTheme.label)
                        .frame(width: 18)
                    VStack(alignment: .leading, spacing: 1) {
                        Text("Terrain, DOF, Glide & SVS")
                            .font(.caption.weight(.bold))
                            .foregroundStyle(PadTheme.value)
                            .lineLimit(1)
                        Text(layers.terrain3D ? "3D DEM · Obstacles · SVS Display" : "Flat Ellipsoid · Safety · SVS")
                            .font(.system(size: 9))
                            .foregroundStyle(PadTheme.label)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(PadTheme.label)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Toggle("", isOn: $layers.terrain3D)
                .labelsHidden()
                .toggleStyle(.switch)
                .controlSize(.mini)
                .tint(PadTheme.accent)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .padGlassGroupedSurface(cornerRadius: 11)
    }

    // MARK: - Secondary Submenu Pages

    @ViewBuilder
    private func submenuContent(for page: LayersSubmenuPage) -> some View {
        switch page {
        case .airspace:
            airspaceSubmenu
        case .weather:
            weatherSubmenu
        case .terrainSafety:
            terrainSafetySubmenu
        case .trafficRunways:
            aeronauticalSubmenu
        }
    }

    private var airspaceSubmenu: some View {
        let resolvedAir = FlightDeckAeroStyleLayers.resolveStyleConfig(
            preset: layers.resolvedStylePreset(briefingReportActive: false),
            overrides: layers.styleOverrides
        ).airspace
        return VStack(alignment: .leading, spacing: 10) {
            detailToggleRow(title: "3D NASR Airspace Volumes", subtitle: "Extruded shelves, floors & ceilings", isOn: $layers.airspace3D)
            detailToggleRow(title: "Dynamic Altitude Cap", subtitle: "Hide controlled floors > +\(layers.airspaceAltitudeCapAboveFt) ft above ownship", isOn: $layers.airspaceAltitudeCapEnabled)
            detailToggleRow(
                title: "Class B/C/D Altitude Labels",
                subtitle: "VFR charts show B/C fraction & D corner boxes; IFR hides by default",
                isOn: Binding(
                    get: { layers.styleOverrides.showControlledAirspaceLabels ?? resolvedAir.showControlledAltitudeLabels },
                    set: { layers.styleOverrides.showControlledAirspaceLabels = $0 }
                )
            )
            Picker("Policy", selection: $layers.airspacePolicy) {
                ForEach(AirspacePortrayalPolicy.allCases) { pol in
                    Text(pol.rawValue).tag(pol)
                }
            }
            .pickerStyle(.segmented)
            Divider().overlay(Color.white.opacity(0.10))
            detailToggleRow(title: "Prohibited / Restricted / Warning", subtitle: "Exempt from Altitude Cap", isOn: $layers.prohibitedRestrictedWarning)
            detailToggleRow(title: "MOA & Alert Areas", subtitle: "Military training volumes", isOn: $layers.moaAndAlert)
            detailToggleRow(title: "700 ft Class E5 Transition", subtitle: "Magenta vignette shelves", isOn: $layers.classE5Transition)
            detailToggleRow(title: "Class G Uncontrolled", subtitle: "Surface uncontrolled airspace", isOn: $layers.classG)
        }
    }

    private var weatherSubmenu: some View {
        let src = controller.airmassSummary.primarySource
        let liveBadge = (src == "FIS-B" || src == "Briefing") ? src : "AWC"
        return VStack(alignment: .leading, spacing: 10) {
            Text("Unified Airmass store (`\(src)` · \(controller.airmassSummary.productCount) products):")
                .font(.caption2)
                .foregroundStyle(PadTheme.label)
            badgeToggleRow(title: "NEXRAD Composite Radar", detail: "Regional reflectivity mosaic", badge: "Planned", tint: PadTheme.caution, isOn: $layers.nexradRadarStub)
            badgeToggleRow(title: "Flight Categories (METAR / TAF)", detail: "Station VFR/MVFR/IFR/LIFR rings", badge: controller.airmassSummary.stationReportCount > 0 ? liveBadge : "Planned", tint: controller.airmassSummary.stationReportCount > 0 ? PadTheme.active : PadTheme.caution, isOn: $layers.flightCategoryMetarStub)
            badgeToggleRow(title: "AIRMET / SIGMET Advisories", detail: "Active icing, turbulence & convective areas", badge: controller.airmassSummary.advisoryCount > 0 ? liveBadge : "Planned", tint: controller.airmassSummary.advisoryCount > 0 ? PadTheme.active : PadTheme.caution, isOn: $layers.airmetSigmetStub)
            badgeToggleRow(title: "IR Satellite Clouds", detail: "GOES cloud-top overlay", badge: "Planned", tint: PadTheme.caution, isOn: $layers.irCloudsStub)
            badgeToggleRow(title: "Winds & Temps Aloft", detail: "Wind barbs at cruise altitude", badge: "Planned", tint: PadTheme.caution, isOn: $layers.windsAloftStub)
        }
    }

    private var terrainSafetySubmenu: some View {
        VStack(alignment: .leading, spacing: 10) {
            detailToggleRow(title: "3D DEM Terrain Relief", subtitle: "Global Terrarium elevation mesh", isOn: $layers.terrain3D)
            Picker("SVS Terrain", selection: $layers.svsTerrainMode) {
                ForEach(SvsTerrainColorMode.allCases) { mode in
                    Text(mode.rawValue).tag(mode)
                }
            }
            .pickerStyle(.segmented)
            detailToggleRow(title: "3D SVS Extruded Buildings", subtitle: "Skyline & airport structures", isOn: $layers.svsBuildings3D)
            detailToggleRow(title: "Day / Night Solar Terminator", subtitle: "Dim night hemisphere on charts", isOn: $layers.solarTerminator)
            Divider().overlay(Color.white.opacity(0.10))
            badgeToggleRow(title: "DOF Obstacles (>200 ft AGL)", detail: "FAA Digital Obstacle File towers", badge: "Planned", tint: PadTheme.caution, isOn: $layers.dofObstaclesStub)
            badgeToggleRow(title: "Terrain-Aware Glide Advisor", detail: "Best-glide reach footprint ring", badge: "Planned", tint: PadTheme.caution, isOn: $layers.glideAdvisorStub)
        }
    }

    private var aeronauticalSubmenu: some View {
        let resolvedCfg = FlightDeckAeroStyleLayers.resolveStyleConfig(
            preset: layers.resolvedStylePreset(briefingReportActive: false),
            overrides: layers.styleOverrides
        )
        return VStack(alignment: .leading, spacing: 10) {
            detailToggleRow(title: "Aeronautical Points", subtitle: "Airports · NAVAIDs · Fixes", isOn: $layers.aeroNavOverlay)
            if layers.aeroNavOverlay {
                detailToggleRow(title: "Airport Vector Icons", subtitle: "Towered / Non-Twr runway axis", isOn: $layers.showAirportSymbols)
                detailToggleRow(title: "VORTAC / VOR / NDB", subtitle: "Navaid roses & beacons", isOn: $layers.showNavaidSymbols)
                detailToggleRow(title: "RNAV & Reporting Fixes", subtitle: "Dynamic at z >= 9", isOn: $layers.showWaypointSymbols)
                Picker("Enroute Airways", selection: $layers.airwaysMode) {
                    ForEach(PadAirwaysMode.allCases) { mode in
                        Text(mode.rawValue).tag(mode)
                    }
                }
                .pickerStyle(.segmented)
                Picker("Symbol & Text Size", selection: $layers.symbolScalePreset) {
                    ForEach(PadSymbolScalePreset.allCases) { preset in
                        Text(preset.rawValue).tag(preset)
                    }
                }
                .pickerStyle(.segmented)

                Divider().overlay(Color.white.opacity(0.10))
                Text("CHART PRESET & OVERRIDES")
                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(PadTheme.label)
                Picker("Chart Style Preset", selection: $layers.stylePresetOverride) {
                    Text("Auto").tag(Optional<MapStylePreset>.none)
                    ForEach(MapStylePreset.allCases, id: \.self) { preset in
                        Text(preset.shortLabel).tag(Optional(preset))
                    }
                }
                .pickerStyle(.segmented)

                Picker("Min Runway", selection: Binding<Int>(
                    get: {
                        if let ov = layers.styleOverrides.minAirportRunwayFt {
                            return Int(ov)
                        }
                        return -1
                    },
                    set: { val in
                        layers.styleOverrides.minAirportRunwayFt = (val < 0) ? nil : UInt32(val)
                    }
                )) {
                    Text("Auto").tag(-1)
                    Text("All").tag(0)
                    Text("3k'").tag(3_000)
                    Text("5k'").tag(5_000)
                }
                .pickerStyle(.segmented)

                detailToggleRow(
                    title: "VFR Waypoints & Checkpoints",
                    subtitle: "Hidden on IFR Low/High presets by default",
                    isOn: Binding(
                        get: { layers.styleOverrides.showVfrWaypoints ?? resolvedCfg.navdata.showVfrWaypoints },
                        set: { layers.styleOverrides.showVfrWaypoints = $0 }
                    )
                )
                detailToggleRow(
                    title: "Hide Private Strips & Heliports",
                    subtitle: "Enabled on IFR Low/High presets by default",
                    isOn: Binding(
                        get: { layers.styleOverrides.hidePrivateAndHeliports ?? resolvedCfg.navdata.hidePrivateAndHeliports },
                        set: { layers.styleOverrides.hidePrivateAndHeliports = $0 }
                    )
                )
                if layers.stylePresetOverride != nil || !layers.styleOverrides.isEmpty {
                    Button {
                        layers.stylePresetOverride = nil
                        layers.styleOverrides = MapStyleOverridesModel()
                    } label: {
                        Label("Reset to Preset Defaults", systemImage: "arrow.counterclockwise")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(PadTheme.accent)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                            .padGlassGroupedSurface(cornerRadius: 9)
                    }
                    .buttonStyle(.plain)
                }
            }
            Divider().overlay(Color.white.opacity(0.10))
            detailToggleRow(
                title: "Omit Ownship ADS-B Shadow",
                subtitle: controller.panelStatus.ownshipBadgeText,
                isOn: Binding(
                    get: { controller.omitOwnshipAdsb },
                    set: { controller.setOwnshipAdsbFilter(omit: $0) }
                )
            )
        }
    }

    private var nonEarthNoticeSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("\(controller.primaryBody.rawValue) Reference Active", systemImage: controller.primaryBody.symbolName)
                .font(.caption.weight(.bold))
                .foregroundStyle(PadTheme.caution)
            Text("Earth-specific FAA charts, NASR airspace, WMM2025 geomagnetic variation, and 1090ES ADS-B layers are suppressed on \(controller.primaryBody.rawValue).")
                .font(.caption2)
                .foregroundStyle(PadTheme.label)
        }
    }

    // MARK: - Helpers

    private var activeScaleDescription: (text: String, tint: Color) {
        let store = controller.dataPackStore
        switch layers.aeroChart {
        case .none:
            return (String(format: "z%.1f · %@", effectiveZoom, layers.baseSurface.rawValue.uppercased()), PadTheme.label)
        case .usVfr:
            switch store.usVfrChartStatus() {
            case .valid:
                let tacReady = store.validity(for: .faaVfrTerminal).isValidForUse
                let scaleTag = (effectiveZoom >= 9.6 && tacReady) ? "TAC" : "SEC"
                return (String(format: "z%.1f · %@", effectiveZoom, scaleTag), PadTheme.label)
            case .expired:
                return (String(format: "z%.1f · EXPIRED", effectiveZoom), PadTheme.warning)
            case .notYetEffective:
                return (String(format: "z%.1f · PENDING", effectiveZoom), PadTheme.caution)
            case .notDownloaded:
                return (String(format: "z%.1f · DL REQ", effectiveZoom), PadTheme.caution)
            }
        case .ifrLow, .ifrHigh:
            let authority: AeroDataAuthority = (layers.aeroChart == .ifrLow) ? .faaIfrLow : .faaIfrHigh
            switch store.validity(for: authority) {
            case .valid:
                let label = (layers.aeroChart == .ifrLow) ? "IFR LOW" : "IFR HIGH"
                return (String(format: "z%.1f · %@", effectiveZoom, label), PadTheme.label)
            case .expiredInvalid:
                return (String(format: "z%.1f · EXPIRED", effectiveZoom), PadTheme.warning)
            case .notYetEffective:
                return (String(format: "z%.1f · PENDING", effectiveZoom), PadTheme.caution)
            case .notDownloaded:
                return (String(format: "z%.1f · DL REQ", effectiveZoom), PadTheme.caution)
            }
        }
    }

    private func chartPackPill(for chart: EarthAeroChart) -> (text: String, tint: Color)? {
        let store = controller.dataPackStore
        switch chart {
        case .none:
            return nil
        case .usVfr:
            switch store.usVfrChartStatus() {
            case .valid(let badge, _, _): return (badge, PadTheme.active)
            case .expired: return ("INVALID", PadTheme.warning)
            case .notYetEffective: return ("PENDING", PadTheme.caution)
            case .notDownloaded: return ("DL", PadTheme.caution)
            }
        case .ifrLow, .ifrHigh:
            let authority: AeroDataAuthority = (chart == .ifrLow) ? .faaIfrLow : .faaIfrHigh
            switch store.validity(for: authority) {
            case .valid(let pack, _, _): return (pack.airacCode, PadTheme.active)
            case .expiredInvalid: return ("INVALID", PadTheme.warning)
            case .notYetEffective: return ("PENDING", PadTheme.caution)
            case .notDownloaded: return ("DL", PadTheme.caution)
            }
        }
    }

    private func badgePill(text: String, tint: Color) -> some View {
        Text(text)
            .font(.system(size: 8, weight: .heavy, design: .monospaced))
            .padding(.horizontal, 4.5)
            .padding(.vertical, 1)
            .background(tint.opacity(0.18), in: Capsule())
            .foregroundStyle(tint)
    }

    private func detailToggleRow(title: String, subtitle: String, isOn: Binding<Bool>) -> some View {
        Toggle(isOn: isOn) {
            VStack(alignment: .leading, spacing: 1) {
                Text(title)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(PadTheme.value)
                Text(subtitle)
                    .font(.system(size: 9.5))
                    .foregroundStyle(PadTheme.label)
            }
        }
        .toggleStyle(.switch)
        .tint(PadTheme.accent)
        .controlSize(.mini)
    }

    private func badgeToggleRow(title: String, detail: String, badge: String, tint: Color, isOn: Binding<Bool>) -> some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 5) {
                    Text(title)
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(PadTheme.value)
                    badgePill(text: badge, tint: tint)
                }
                Text(detail)
                    .font(.system(size: 9.5))
                    .foregroundStyle(PadTheme.label)
            }
            Spacer()
            Toggle("", isOn: isOn)
                .labelsHidden()
                .toggleStyle(.switch)
                .controlSize(.mini)
                .tint(tint)
        }
    }
}
