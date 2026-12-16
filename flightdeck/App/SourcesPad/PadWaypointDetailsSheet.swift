import SwiftUI
import FlightDeckKit

/// ForeFlight-style Slide-Over / Sheet **Airport & Waypoint Details Inspector** (`Maps Sidebar / Airport View` parity).
///
/// Supports:
/// - **Airports**: Towered/Non-Towered status, Field Elevation, Longest Runway, Live `METAR / TAF` (`VFR/MVFR/IFR/LIFR`),
///   Surveyed Runways with live Headwind / Crosswind components & 1-tap Arrival Runway selection, Terminal Procedures
///   (`Approach`, `Arrival`, `Departure`, `Airport Diagram`) with 1-tap `Load in FPL` / `Pin GeoPlate` / `View Plate`,
///   and `3D Preview`.
/// - **Navaids, Fixes, Planetary Sites & Custom User Waypoints**: Coordinates (`DD°MM.MM'` + decimal), Elevation,
///   Ownship Bearing/Distance/ETE, Nearest Airport reference, Sunrise/Sunset UTC, and inline Save / Edit / Delete
///   for custom User Waypoints.
struct PadWaypointDetailsSheet: View {
    @Bindable var controller: FlightDeckController
    let initialPoint: NavigationPoint
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var orbit: OrbitCameraState
    let onInspectPlate: (PresentedPlateRequest) -> Void
    let onPinnedPlateToMap: (PinnedMapPlate) -> Void
    let onBanner: (String) -> Void
    let embeddedInParentStack: Bool

    @Environment(\.dismiss) private var dismiss

    enum AirportTab: String, CaseIterable, Identifiable {
        case overview = "Overview & Wx"
        case comms = "Comms"
        case runways = "Runways"
        case procedures = "Procedures & Plates"
        var id: String { rawValue }
    }

    @State private var point: NavigationPoint
    @State private var selectedTab: AirportTab = .overview
    @State private var weather: AirportWeatherSnapshot?
    @State private var isLoadingWeather: Bool = false
    @State private var didAttemptWeather: Bool = false
    @State private var userIdentDraft: String = ""
    @State private var userNameDraft: String = ""
    @State private var userSaveStatus: String?

    init(
        controller: FlightDeckController,
        point: NavigationPoint,
        primaryMode: Binding<PadPrimaryViewMode>,
        orbit: Binding<OrbitCameraState>,
        onInspectPlate: @escaping (PresentedPlateRequest) -> Void,
        onPinnedPlateToMap: @escaping (PinnedMapPlate) -> Void,
        onBanner: @escaping (String) -> Void,
        embeddedInParentStack: Bool = false
    ) {
        self.controller = controller
        self.initialPoint = point
        self._point = State(initialValue: point)
        self._primaryMode = primaryMode
        self._orbit = orbit
        self.onInspectPlate = onInspectPlate
        self.onPinnedPlateToMap = onPinnedPlateToMap
        self.onBanner = onBanner
        self.embeddedInParentStack = embeddedInParentStack
    }

    private var resolvedAirport: ResolvedAirport? {
        guard point.kind == .airport, controller.primaryBody == .earth else { return nil }
        return controller.lookupAirport(point.identifier)
    }

    private var isUserWaypoint: Bool {
        point.key.hasPrefix("usr:") || point.region == "USER"
    }

    var body: some View {
        Group {
            if embeddedInParentStack {
                detailsScrollContent
                    .navigationTitle("\(point.identifier) Details")
                    .navigationBarTitleDisplayMode(.inline)
            } else {
                NavigationStack {
                    detailsScrollContent
                        .navigationTitle("\(point.identifier) Details")
                        .navigationBarTitleDisplayMode(.inline)
                        .toolbar {
                            ToolbarItem(placement: .confirmationAction) {
                                Button("Done") { dismiss() }
                            }
                        }
                }
            }
        }
        .preferredColorScheme(.dark)
        .task {
            seedUserWaypointDrafts()
            if point.kind == .airport && controller.primaryBody == .earth {
                await refreshAirportWeather()
            }
        }
    }

    private var detailsScrollContent: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                summaryHeaderCard
                quickRoutingActionStrip

                if point.kind == .airport && controller.primaryBody == .earth {
                    Picker("Section", selection: $selectedTab) {
                        ForEach(AirportTab.allCases) { tab in
                            Text(tab.rawValue).tag(tab)
                        }
                    }
                    .pickerStyle(.segmented)

                    switch selectedTab {
                    case .overview:
                        weatherCard
                        coordinatesAndGeodesyCard
                    case .comms:
                        airportCommsCard
                    case .runways:
                        airportRunwaysCard
                    case .procedures:
                        airportProceduresAndPlatesCard
                    }
                } else {
                    coordinatesAndGeodesyCard
                    if point.kind == .coordinate || isUserWaypoint {
                        userWaypointEditorCard
                    }
                    nearestAirportReferenceCard
                }
            }
            .padding(16)
        }
    }

    // MARK: - Top Summary Card

    private var summaryHeaderCard: some View {
        let apt = resolvedAirport
        let categoryText: String = if isUserWaypoint {
            "USER WAYPOINT"
        } else if let apt {
            apt.towered ? "TOWERED AIRPORT" : "NON-TOWERED AIRPORT"
        } else {
            point.kind.title.uppercased()
        }

        let elevM = apt?.elevationDatumM ?? point.elevationDatumM
        let elevText: String = controller.primaryBody == .earth
            ? String(format: "%.0f FT %@", elevM * 3.28084, controller.celestialBody.altitudeDatumTag)
            : String(format: "%.0f M", elevM)

        let ownMetrics: (brg: Double, distNm: Double, ete: String?)? = {
            guard let own = controller.latestFrame?.ownship,
                  let oLat = own.latitudeDeg,
                  let oLon = own.longitudeDeg else {
                return nil
            }
            let leg = RouteLegMetrics.between(
                lat1Deg: oLat,
                lon1Deg: oLon,
                lat2Deg: point.latitudeDeg,
                lon2Deg: point.longitudeDeg,
                radiusMeters: controller.bodyParameters.renderRadiusMeters
            )
            let gsKt = max((own.groundSpeedKt ?? 0) >= 25 ? (own.groundSpeedKt ?? 125) : controller.plannedCruiseKtas, 30)
            let hours = leg.distanceNauticalMiles / gsKt
            let totalMin = Int((hours * 60.0).rounded())
            let ete = totalMin < 600 ? String(format: "%d:%02d", totalMin / 60, totalMin % 60) : nil
            return (leg.initialBearingTrueDeg, leg.distanceNauticalMiles, ete)
        }()

        let sunTimes = controller.primaryBody == .earth
            ? AviationAlmanac.sunriseSunsetUtc(latitudeDeg: point.latitudeDeg, longitudeDeg: point.longitudeDeg)
            : nil

        let iconTint: Color = isUserWaypoint
            ? PadFplPalette.waypoint
            : (point.kind == .airport ? PadFplPalette.plannedRoute : PadFplPalette.waypoint)

        return VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: isUserWaypoint ? "mappin.and.ellipse" : point.kind.symbolName)
                    .font(.system(size: 24, weight: .bold))
                    .foregroundStyle(iconTint)
                    .frame(width: 38, height: 38)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10, style: .continuous))

                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(point.identifier)
                            .font(.system(size: 21, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.primary)

                        Text(categoryText)
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2.5)
                            .background(
                                apt?.towered == true ? PadFplPalette.plannedRoute.opacity(0.18) : PadFplPalette.surfaceWell,
                                in: Capsule()
                            )
                            .foregroundStyle(apt?.towered == true ? PadFplPalette.plannedRoute : .secondary)

                        if let wx = weather {
                            flightCategoryBadge(wx.flightCategory)
                        }
                    }

                    Text(point.name)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(.primary)

                    if !point.region.isEmpty && point.region != "USER" && point.region != "GPS" {
                        Text("Region: \(point.region)")
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 0)
            }

            Divider().opacity(0.35)

            HStack(spacing: 16) {
                statPill(title: "ELEVATION", value: elevText)
                if let apt, apt.longestRunwayM > 50 {
                    statPill(title: "LONGEST RWY", value: String(format: "%.0f FT", apt.longestRunwayM * 3.28084))
                }
                if let m = ownMetrics {
                    statPill(
                        title: "FROM OWNSHIP",
                        value: String(format: "%03.0f° · %.1f NM%@", m.brg, m.distNm, m.ete.map { " · \($0)" } ?? "")
                    )
                }
                if let sunTimes {
                    statPill(title: "SUN (UTC)", value: "↑\(sunTimes.sunriseUtc) ↓\(sunTimes.sunsetUtc)")
                }
                Spacer(minLength: 0)
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private func statPill(title: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
                .font(.system(size: 9, weight: .heavy, design: .monospaced))
                .foregroundStyle(.secondary)
            Text(value)
                .font(.system(size: 12, weight: .bold, design: .monospaced))
                .foregroundStyle(.primary)
        }
    }

    // MARK: - ForeFlight Action Bar (`Direct To`, `+ Insert`, `Origin`, `Dest`, `Map`, `3D Preview`)

    private var quickRoutingActionStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                actionChip(title: "Ð Direct To", icon: nil, tint: PadFplPalette.activeLeg, emphasized: true) {
                    let note = controller.directToNavigationPoint(point)
                    onBanner(note)
                    dismiss()
                }

                let shouldAppendToTail = point.kind == .coordinate || isUserWaypoint
                actionChip(
                    title: shouldAppendToTail ? "+ Append to Route" : "+ Insert in Route",
                    icon: nil,
                    tint: PadFplPalette.plannedRoute,
                    emphasized: true
                ) {
                    if shouldAppendToTail {
                        _ = controller.appendFlightPlanPoint(point)
                        onBanner("Appended \(point.identifier) to route")
                    } else {
                        let res = controller.insertFlightPlanPointOptimally(point)
                        onBanner(res.note)
                    }
                    dismiss()
                }

                actionChip(title: "Set Origin", icon: "airplane.departure", tint: .primary, emphasized: false) {
                    controller.setOriginPoint(point)
                    onBanner("Set departure to \(point.identifier)")
                    dismiss()
                }

                actionChip(title: "Set Dest", icon: "airplane.arrival", tint: .primary, emphasized: false) {
                    controller.setDestinationPoint(point)
                    onBanner("Set destination to \(point.identifier)")
                    dismiss()
                }

                actionChip(title: "Show on Map", icon: "map", tint: .primary, emphasized: false) {
                    orbit = OrbitCameraState(
                        latitude: point.latitudeDeg,
                        longitude: point.longitudeDeg,
                        zoom: point.kind == .airport ? 12.2 : 10.8,
                        pitchDeg: 0.0,
                        bearingDeg: 0.0
                    )
                    primaryMode = .map
                    dismiss()
                }

                actionChip(title: "3D Preview", icon: "cube.transparent", tint: PadFplPalette.confirmed, emphasized: true) {
                    orbit = OrbitCameraState(
                        latitude: point.latitudeDeg,
                        longitude: point.longitudeDeg,
                        zoom: point.kind == .airport ? 13.0 : 11.6,
                        pitchDeg: 58.0,
                        bearingDeg: 35.0
                    )
                    primaryMode = .map
                    dismiss()
                }
            }
        }
    }

    private func actionChip(
        title: String,
        icon: String?,
        tint: Color,
        emphasized: Bool,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                if let icon {
                    Image(systemName: icon)
                        .font(.system(size: 11, weight: .bold))
                }
                Text(title)
                    .font(.system(size: 11.5, weight: .bold, design: .monospaced))
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(
                emphasized ? tint.opacity(0.18) : PadFplPalette.surfaceWell,
                in: Capsule()
            )
            .foregroundStyle(tint)
        }
        .buttonStyle(.plain)
    }

    // MARK: - Aviation Weather (`METAR / TAF`) Card

    private var weatherCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Aviation Weather (METAR / TAF)", systemImage: "cloud.sun.bolt.fill")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(.primary)
                Spacer()
                if isLoadingWeather {
                    ProgressView()
                        .controlSize(.small)
                } else {
                    Button {
                        Task { await refreshAirportWeather() }
                    } label: {
                        Label("Refresh", systemImage: "arrow.clockwise")
                            .font(.system(size: 10.5, weight: .bold))
                            .foregroundStyle(PadFplPalette.plannedRoute)
                    }
                    .buttonStyle(.plain)
                }
            }

            if let wx = weather {
                HStack(spacing: 14) {
                    flightCategoryBadge(wx.flightCategory)
                    if let wDir = wx.windDirDeg, let wSpd = wx.windSpeedKt {
                        let gustTag = wx.windGustKt.map { "G\($0)" } ?? ""
                        statPill(title: "WIND", value: String(format: "%03d° @ %d%@ KT", wDir, wSpd, gustTag))
                    }
                    if let vis = wx.visibilitySm {
                        statPill(title: "VISIBILITY", value: vis)
                    }
                    if let altim = wx.altimeterInHg {
                        statPill(title: "ALTIMETER", value: String(format: "%.2f inHg", altim))
                    }
                    if let t = wx.tempC, let d = wx.dewpointC {
                        statPill(title: "TEMP / DEW", value: String(format: "%.0f°C / %.0f°C", t, d))
                    }
                    Spacer(minLength: 0)
                }

                VStack(alignment: .leading, spacing: 8) {
                    Text("METAR · \(wx.stationId) · DECODED")
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .foregroundStyle(PadFplPalette.plannedRoute)
                    if !wx.decodedMetar.decodedText.isEmpty {
                        Text(wx.decodedMetar.decodedText)
                            .font(.system(size: 12, weight: .medium))
                            .foregroundStyle(.primary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    let metarFields = wx.decodedMetar.fields.filter { $0.label != "Flight Category" }
                    if !metarFields.isEmpty {
                        LazyVGrid(
                            columns: [
                                GridItem(.flexible(), alignment: .topLeading),
                                GridItem(.flexible(), alignment: .topLeading),
                            ],
                            alignment: .leading,
                            spacing: 6
                        ) {
                            ForEach(metarFields, id: \.self) { field in
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(field.label.uppercased())
                                        .font(.system(size: 8.5, weight: .bold, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                    Text(field.value)
                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                        .foregroundStyle(.primary)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            }
                        }
                    }
                    Divider().opacity(0.4)
                    Text("RAW METAR")
                        .font(.system(size: 9, weight: .heavy, design: .monospaced))
                        .foregroundStyle(.secondary)
                    Text(wx.rawMetar)
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10))

                if let taf = wx.rawTaf, !taf.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("TAF · DECODED FORECAST")
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .foregroundStyle(PadFplPalette.plannedRoute)
                        if let tafFields = wx.decodedTaf?.fields, !tafFields.isEmpty {
                            VStack(alignment: .leading, spacing: 5) {
                                ForEach(tafFields, id: \.self) { field in
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(field.label.uppercased())
                                            .font(.system(size: 8.5, weight: .bold, design: .monospaced))
                                            .foregroundStyle(.secondary)
                                        Text(field.value)
                                            .font(.system(size: 11, weight: .medium))
                                            .foregroundStyle(.primary)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                            }
                        }
                        Divider().opacity(0.4)
                        Text("RAW TAF")
                            .font(.system(size: 9, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                        Text(taf)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)
                    }
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10))
                }
            } else if didAttemptWeather && !isLoadingWeather {
                Text("No live METAR returned for \(point.identifier) (station non-reporting or iPad offline — connect Internet or ADS-B FIS-B).")
                    .font(.system(size: 11.5))
                    .foregroundStyle(.secondary)
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private func flightCategoryBadge(_ category: String) -> some View {
        let normalized = category.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let label = (normalized.isEmpty || normalized == "UNKNOWN") ? "UNK" : normalized
        let tint: Color = switch normalized {
        case "VFR": PadFplPalette.confirmed
        case "MVFR": PadFplPalette.plannedRoute
        case "IFR": PadFplPalette.destructive
        case "LIFR": PadFplPalette.activeLeg
        default: .secondary
        }
        return Text(label)
            .font(.system(size: 10, weight: .heavy, design: .monospaced))
            .padding(.horizontal, 7)
            .padding(.vertical, 2.5)
            .background(tint.opacity(0.18), in: Capsule())
            .foregroundStyle(tint)
    }

    // MARK: - Surveyed Runways & Live Crosswind Card

    private var airportRunwaysCard: some View {
        let rwys = resolvedAirport?.runways ?? point.runways
        let diagramPlate = controller.availablePlates(forAirport: point.identifier)
            .first { $0.kind == .airportDiagram }
        let favoredRwy: String? = {
            guard let wx = weather else { return nil }
            return rwys.max { a, b in
                (wx.windComponents(forRunway: a)?.headwindKt ?? -999)
                    < (wx.windComponents(forRunway: b)?.headwindKt ?? -999)
            }
        }()

        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Surveyed Runways (\(rwys.count))", systemImage: "road.lanes")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(.primary)
                Spacer()
                if let diag = diagramPlate {
                    Button {
                        if let pinned = controller.pinPlateToMap(diag) {
                            onPinnedPlateToMap(pinned)
                            dismiss()
                        } else {
                            onBanner(controller.lastPlatePinError ?? "Unable to georeference \(diag.airportIdent) \(diag.title)")
                        }
                    } label: {
                        Label("Pin Airport Diagram", systemImage: "map.fill")
                            .font(.system(size: 11, weight: .bold))
                    }
                    .buttonStyle(.bordered)
                    .tint(PadFplPalette.plannedRoute)
                    .controlSize(.small)
                }
            }

            if rwys.isEmpty {
                Text("No surveyed runway designators stored for \(point.identifier).")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else {
                ForEach(rwys, id: \.self) { rwy in
                    let isSelected = (controller.destinationRunway == rwy)
                    let comps = weather?.windComponents(forRunway: rwy)
                    let isFavored = (favoredRwy == rwy && (comps?.headwindKt ?? 0) >= 2)
                    HStack(spacing: 10) {
                        Text("RWY \(rwy)")
                            .font(.system(size: 14, weight: .heavy, design: .monospaced))
                            .foregroundStyle(isSelected ? PadFplPalette.confirmed : .primary)
                            .frame(width: 78, alignment: .leading)

                        if isFavored {
                            Text("FAVORED")
                                .font(.system(size: 9, weight: .heavy, design: .monospaced))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(PadFplPalette.confirmed.opacity(0.18), in: Capsule())
                                .foregroundStyle(PadFplPalette.confirmed)
                        }

                        if let comps {
                            let hwTag = comps.headwindKt >= 0
                                ? "\(comps.headwindKt) KT HW"
                                : "\(abs(comps.headwindKt)) KT TW"
                            let xwTag = comps.crosswindKt > 0
                                ? " · \(comps.crosswindKt) KT XW\(comps.crossFrom)"
                                : ""
                            Text(hwTag + xwTag)
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .foregroundStyle(comps.headwindKt < -3 ? PadFplPalette.caution : .secondary)
                        }

                        Spacer()

                        Button {
                            if controller.flightPlanWaypoints.last?.ident != point.identifier {
                                controller.setDestinationPoint(point)
                            }
                            controller.selectDestinationRunway(rwy)
                            onBanner("Selected \(point.identifier) Runway \(rwy) for 3D approach guidance")
                        } label: {
                            Text(isSelected ? "SELECTED" : "Select Arrival Rwy")
                                .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(
                                    isSelected ? PadFplPalette.confirmed.opacity(0.18) : PadFplPalette.plannedRoute.opacity(0.14),
                                    in: Capsule()
                                )
                                .foregroundStyle(isSelected ? PadFplPalette.confirmed : PadFplPalette.plannedRoute)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 8)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10))
                }
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    // MARK: - Airport Procedures & GeoPlates Card

    private var airportProceduresAndPlatesCard: some View {
        let plates = controller.availablePlates(forAirport: point.identifier)
        let cifpProcs = controller.availableCifpProcedures(forAirport: point.identifier)

        // Merge downloaded d-TPP plates with coded ARINC 424 CIFP procedures for +FPL loading;
        // procedures without a downloaded d-TPP plate display "No d-TPP" and never synthesize a chart.
        var seenCifpIdents = Set<String>()
        var combinedRows: [(
            id: String,
            kind: ProcedurePlateKind,
            title: String,
            plate: ProcedurePlateDescriptor?,
            matchingCifp: CifpProcedureSummary?
        )] = []
        for plate in plates {
            let targetIdent = plate.cifpIdent
            let matchingCifp: CifpProcedureSummary? = targetIdent.isEmpty
                ? nil
                : cifpProcs.first(where: { $0.procedureIdent == targetIdent })
            if let matchingCifp {
                seenCifpIdents.insert(matchingCifp.procedureIdent)
            }
            combinedRows.append((plate.id, plate.kind, plate.title, plate, matchingCifp))
        }
        for proc in cifpProcs where !seenCifpIdents.contains(proc.procedureIdent) {
            if let plate = controller.resolvePlateDescriptor(for: proc) {
                combinedRows.append((plate.id, plate.kind, plate.title, plate, proc))
            } else {
                let kind: ProcedurePlateKind = switch proc.kind {
                case .approach: .approach
                case .star: .arrival
                case .sid: .departure
                }
                combinedRows.append((
                    "cifp:\(proc.airportIdent):\(proc.procedureIdent)",
                    kind,
                    proc.humanTitle,
                    nil,
                    proc
                ))
            }
        }

        return VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label("Terminal Procedures & GeoPlates", systemImage: "doc.richtext.fill")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(.primary)
                Spacer()
                Text(controller.chartProviders.activeSummaryLabel)
                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(PadFplPalette.plannedRoute)
            }

            if combinedRows.isEmpty {
                Text("No published instrument procedures or d-TPP plates found for \(point.identifier).")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else {
                ForEach(ProcedurePlateKind.allCases) { kind in
                    let sectionRows = combinedRows.filter { $0.kind == kind }
                    if !sectionRows.isEmpty {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(kind.rawValue.uppercased())
                                .font(.system(size: 10, weight: .heavy, design: .monospaced))
                                .foregroundStyle(.secondary)

                            ForEach(sectionRows, id: \.id) { item in
                                procedurePlateRow(
                                    title: item.title,
                                    plate: item.plate,
                                    matchingCifp: item.matchingCifp
                                )
                            }
                        }
                    }
                }
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private func procedurePlateRow(
        title: String,
        plate: ProcedurePlateDescriptor?,
        matchingCifp: CifpProcedureSummary?
    ) -> some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 1) {
                Text(title)
                    .font(.system(size: 12, weight: .bold, design: .monospaced))
                    .foregroundStyle(.primary)
                if let pdf = plate?.pdfName {
                    Text(pdf)
                        .font(.system(size: 9.5, design: .monospaced))
                        .foregroundStyle(.secondary)
                } else if let proc = matchingCifp {
                    let rwyIdents = proc.runwayTransitions.map(\.ident).filter { !$0.isEmpty }
                    let rwyNote = rwyIdents.isEmpty ? "" : " · Rwy \(rwyIdents.joined(separator: "/"))"
                    Text("ARINC 424 CIFP\(rwyNote)")
                        .font(.system(size: 9.5, design: .monospaced))
                        .foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: 4)

            if let proc = matchingCifp {
                Button {
                    let legs = controller.applyCifpProcedure(proc)
                    onBanner("Loaded \(title) (\(legs) legs) at \(point.identifier)")
                    dismiss()
                } label: {
                    Text("+ FPL")
                        .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 5)
                        .background(PadFplPalette.activeLeg.opacity(0.18), in: Capsule())
                        .foregroundStyle(PadFplPalette.activeLeg)
                }
                .buttonStyle(.plain)
            }

            if let plate, plate.supportsMapOverlay {
                Button {
                    if let pinned = controller.pinPlateToMap(plate, procedure: matchingCifp) {
                        onPinnedPlateToMap(pinned)
                        dismiss()
                    } else {
                        onBanner(controller.lastPlatePinError ?? "Unable to georeference \(plate.airportIdent) \(plate.title)")
                    }
                } label: {
                    Text("Pin Map")
                        .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 5)
                        .background(PadFplPalette.plannedRoute.opacity(0.16), in: Capsule())
                        .foregroundStyle(PadFplPalette.plannedRoute)
                }
                .buttonStyle(.plain)
            }

            if let plate {
                Button {
                    let req = PresentedPlateRequest(
                        descriptor: plate,
                        procedure: matchingCifp,
                        runwayTransitionIdent: nil,
                        enrouteOrFeederTransitionIdent: nil
                    )
                    dismiss()
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) {
                        onInspectPlate(req)
                    }
                } label: {
                    Image(systemName: "doc.text.magnifyingglass")
                        .font(.system(size: 12.5, weight: .bold))
                        .foregroundStyle(.primary)
                        .frame(width: 28, height: 28)
                        .background(PadFplPalette.surfaceWell, in: Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Open \(plate.title) Plate")
            } else {
                Text("No d-TPP")
                    .font(.system(size: 9.5, weight: .semibold, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 4)
                    .background(PadFplPalette.surfaceWell, in: Capsule())
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10))
    }

    // MARK: - Coordinates, User Waypoint Editor & Nearest Airport Reference

    private var coordinatesAndGeodesyCard: some View {
        let dms = AviationAlmanac.formatDmsMinutes(
            latitudeDeg: point.latitudeDeg,
            longitudeDeg: point.longitudeDeg
        )
        return VStack(alignment: .leading, spacing: 8) {
            Label("Geodesy & Coordinates (\(controller.celestialBody.badgeLabel))", systemImage: "globe.americas.fill")
                .font(.subheadline.weight(.bold))
                .foregroundStyle(.primary)

            HStack {
                Text("Aviation DMS")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Spacer()
                Text(dms)
                    .font(.system(size: 12, weight: .bold, design: .monospaced))
                    .foregroundStyle(.primary)
                    .textSelection(.enabled)
            }
            HStack {
                Text("Decimal Degrees")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Spacer()
                Text(String(format: "%.5f°, %.5f°", point.latitudeDeg, point.longitudeDeg))
                    .font(.system(size: 12, weight: .bold, design: .monospaced))
                    .foregroundStyle(.primary)
                    .textSelection(.enabled)
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private var airportCommsCard: some View {
        let freqs = resolvedAirport?.frequencies ?? []
        let vhfFreqs = freqs.filter { !$0.isUhf }
        let uhfFreqs = freqs.filter(\.isUhf)
        return VStack(alignment: .leading, spacing: 10) {
            Label("Communication Frequencies", systemImage: "antenna.radiowaves.left.and.right")
                .font(.subheadline.weight(.bold))
                .foregroundStyle(PadFplPalette.plannedRoute)

            if freqs.isEmpty {
                Text("No published VHF/UHF communication frequencies loaded for \(point.identifier). Ensure the current 28-day NASR pack is staged.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .padding(.vertical, 6)
            } else {
                ForEach(CommFrequencyBucket.allCases) { bucket in
                    let group = vhfFreqs.filter { $0.bucket == bucket }
                    if !group.isEmpty {
                        Text(bucket.rawValue.uppercased())
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.top, 4)

                        ForEach(group) { freq in
                            PadCommFrequencyRow(frequency: freq)
                        }
                    }
                }

                if !uhfFreqs.isEmpty {
                    DisclosureGroup("MILITARY UHF (\(uhfFreqs.count))") {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(uhfFreqs) { freq in
                                PadCommFrequencyRow(frequency: freq)
                            }
                        }
                        .padding(.top, 6)
                    }
                    .font(.system(size: 10, weight: .heavy, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .padding(.top, 4)
                }
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private var userWaypointEditorCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label(
                isUserWaypoint ? "Edit User Waypoint" : "Save as Custom User Waypoint",
                systemImage: "mappin.and.ellipse"
            )
            .font(.subheadline.weight(.bold))
            .foregroundStyle(PadFplPalette.waypoint)

            HStack(spacing: 8) {
                TextField("IDENT (e.g. VP001)", text: $userIdentDraft)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .font(.system(size: 13, weight: .bold, design: .monospaced))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 8)
                    .frame(width: 140)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10))

                TextField("Waypoint description / remarks", text: $userNameDraft)
                    .autocorrectionDisabled()
                    .font(.system(size: 13))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 8)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10))
            }

            if let msg = userSaveStatus {
                Text(msg)
                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                    .foregroundStyle(PadFplPalette.confirmed)
            }

            HStack(spacing: 10) {
                Button {
                    if let saved = controller.saveUserWaypoint(
                        identifier: userIdentDraft,
                        name: userNameDraft.isEmpty ? "User Waypoint" : userNameDraft,
                        latitudeDeg: point.latitudeDeg,
                        longitudeDeg: point.longitudeDeg,
                        elevationDatumM: point.elevationDatumM
                    ) {
                        point = saved.asNavigationPoint
                        userSaveStatus = "Saved User Waypoint \(saved.identifier)"
                        onBanner("Saved User Waypoint \(saved.identifier)")
                    } else {
                        userSaveStatus = "Enter 2–12 ASCII letters or digits (e.g. VP001)."
                    }
                } label: {
                    Label("Save User Waypoint", systemImage: "checkmark.circle.fill")
                        .font(.system(size: 12, weight: .bold))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(PadFplPalette.confirmed.opacity(0.18), in: Capsule())
                        .foregroundStyle(PadFplPalette.confirmed)
                }
                .buttonStyle(.plain)

                if isUserWaypoint {
                    Button {
                        let oldIdent = point.identifier
                        _ = controller.deleteUserWaypoint(identifier: oldIdent)
                        onBanner("Deleted User Waypoint \(oldIdent)")
                        dismiss()
                    } label: {
                        Label("Delete", systemImage: "trash")
                            .font(.system(size: 12, weight: .bold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                            .background(PadFplPalette.destructive.opacity(0.18), in: Capsule())
                            .foregroundStyle(PadFplPalette.destructive)
                    }
                    .buttonStyle(.plain)
                }
                Spacer()
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    @ViewBuilder
    private var nearestAirportReferenceCard: some View {
        let nearAirports = controller.nearbyNavigationCandidates(
            latitudeDeg: point.latitudeDeg,
            longitudeDeg: point.longitudeDeg,
            maxRadiusNm: 35.0,
            limit: 12
        ).filter { $0.point.kind == .airport && $0.point.identifier != point.identifier }

        if let closest = nearAirports.first {
            VStack(alignment: .leading, spacing: 6) {
                Label("Nearest Airport Reference", systemImage: "airplane.circle")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(PadFplPalette.plannedRoute)
                HStack {
                    Text("\(closest.point.identifier) · \(closest.point.name)")
                        .font(.system(size: 12, weight: .bold, design: .monospaced))
                        .foregroundStyle(.primary)
                    Spacer()
                    Text(String(format: "%.1f NM · %03.0f°", closest.distanceNm, closest.bearingFromTouchDeg))
                        .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                        .foregroundStyle(PadFplPalette.plannedRoute)
                    Button {
                        point = closest.point
                        Task { await refreshAirportWeather() }
                    } label: {
                        Text("Inspect")
                            .font(.system(size: 10.5, weight: .bold))
                            .padding(.horizontal, 9)
                            .padding(.vertical, 4)
                            .background(PadFplPalette.plannedRoute.opacity(0.16), in: Capsule())
                            .foregroundStyle(PadFplPalette.plannedRoute)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(14)
            .padSheetSectionSurface(cornerRadius: 16)
        }
    }

    private func seedUserWaypointDrafts() {
        if isUserWaypoint {
            userIdentDraft = point.identifier
            userNameDraft = point.name == "User Waypoint" ? "" : point.name
        } else if userIdentDraft.isEmpty {
            let nextIdx = UserWaypointStore.shared.waypoints(for: controller.primaryBody).count + 1
            userIdentDraft = String(format: "VP%03d", nextIdx)
        }
    }

    @MainActor
    private func refreshAirportWeather() async {
        guard point.kind == .airport, controller.primaryBody == .earth else { return }
        isLoadingWeather = true
        let fetched = await AirportWeatherSnapshot.fetch(stationCode: point.identifier)
        weather = fetched
        didAttemptWeather = true
        isLoadingWeather = false
    }
}
