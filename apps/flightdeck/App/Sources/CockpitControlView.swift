import IndicateAppleDisplay
import QuartzCore
import SwiftUI
import FlightDeckKit

/// Primary cockpit control & instrument flight-deck window for Apple Vision Pro (`visionOS`).
struct CockpitControlView: View {
    @Bindable var controller: FlightDeckController
    @Binding var isImmersiveOpen: Bool
    @Binding var useProgressiveCrownStyle: Bool

    @Environment(\.openImmersiveSpace) private var openImmersiveSpace
    @Environment(\.dismissImmersiveSpace) private var dismissImmersiveSpace
    @Environment(\.openWindow) private var openWindow

    @State private var crownScalar: Double = 0.16
    @State private var show3dXrPreview: Bool = true
    @State private var isCompactGlareShield: Bool = false
    @State private var didApplyLaunchArgs: Bool = false

    var body: some View {
        VStack(spacing: isCompactGlareShield ? 6 : 14) {
            if isCompactGlareShield {
                compactGlareShieldPill
            } else {
                headerBar
                alertBannerIfActive
                HStack(alignment: .top, spacing: 14) {
                    leftControlsColumn
                        .frame(width: 390)
                    instrumentsCenterColumn
                    rightSituationalColumn
                        .frame(width: 365)
                }
            }
        }
        .padding(isCompactGlareShield ? 10 : 20)
        .glassBackgroundEffect(in: RoundedRectangle(cornerRadius: isCompactGlareShield ? 22 : 24), displayMode: isCompactGlareShield ? .implicit : .always)
        .onChange(of: isImmersiveOpen) { _, opened in
            if opened, !ProcessInfo.processInfo.arguments.contains("--expand-deck") {
                isCompactGlareShield = true
            }
        }
        .onChange(of: crownScalar) { _, newValue in
            controller.crownTurn = Float(newValue)
        }
        .onChange(of: controller.crownTurn) { _, newTurn in
            let asDouble = Double(newTurn)
            if abs(crownScalar - asDouble) > 0.005 {
                crownScalar = asDouble
            }
        }
        .task {
            crownScalar = Double(controller.crownTurn)
            await applyLaunchArgumentsIfNeeded()
            while !Task.isCancelled {
                if !isImmersiveOpen {
                    _ = controller.stepFrame(
                        nowMs: UInt64(max(CACurrentMediaTime() * 1000.0, 0))
                    )
                }
                try? await Task.sleep(nanoseconds: 33_333_333)
            }
        }
    }

    @MainActor
    private func applyLaunchArgumentsIfNeeded() async {
        guard !didApplyLaunchArgs else { return }
        didApplyLaunchArgs = true
        let args = ProcessInfo.processInfo.arguments
        if args.contains("--xr-hud") {
            show3dXrPreview = false
        }
        if args.contains("--immersive-minimal") {
            isCompactGlareShield = true
        }
        if args.contains("--traffic-cpa") {
            controller.sourceMode = .highDensityTrafficCpa
        }
        if args.contains("--imc-svs") {
            controller.crownTurn = 0.72
            crownScalar = 0.72
        }
        if args.contains("--demo-multisource-traffic") {
            controller.seedMultiSourceSurveillanceDemo(continuous: true)
        }
        if args.contains("--demo-gnss-imu-bank") {
            controller.seedGarminGnssPlusOwnImuDemo(
                rollDeg: 18.0,
                pitchDeg: 5.0,
                headingDeg: 218.0,
                continuous: true
            )
        }
        if let yawIdx = args.firstIndex(of: "--head-yaw-deg"),
           yawIdx + 1 < args.count,
           let yawDeg = Float(args[yawIdx + 1]) {
            controller.updateHeadPose(yawRad: yawDeg * (.pi / 180.0), pitchRad: 0, rollRad: 0)
        }
        if args.contains("--open-immersive"), !isImmersiveOpen {
            let res = await openImmersiveSpace(id: "svs-mixed")
            if case .opened = res {
                isImmersiveOpen = true
            }
        }
    }

    private var compactGlareShieldPill: some View {
        HStack(spacing: 10) {
            Circle()
                .fill(xrSwiftColor(AvionicsColorSystem.active))
                .frame(width: 8, height: 8)
            Text("SOKOLY XR · \(controller.panelStatus.svsSensorBadgeText)")
                .font(.caption.monospaced().bold())
            if let frame = controller.latestFrame, frame.airspaceAlertLevel != .clear {
                Text(alertBadge(frame.airspaceAlertLevel))
                    .font(.caption2.monospaced().bold())
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(alertTint(frame.airspaceAlertLevel).opacity(0.28), in: Capsule())
                    .foregroundStyle(alertTint(frame.airspaceAlertLevel))
            }
            Button {
                controller.alignXrBoresightToCurrentHead()
            } label: {
                Label("Align Nose", systemImage: "scope")
                    .font(.caption.bold())
            }
            .buttonStyle(.bordered)
            .tint(xrSwiftColor(AvionicsColorSystem.commanded))
            Button {
                isCompactGlareShield = false
            } label: {
                Label("Deck", systemImage: "rectangle.expand.vertical")
                    .font(.caption.bold())
            }
            .buttonStyle(.bordered)
            Button {
                Task {
                    await dismissImmersiveSpace()
                    isImmersiveOpen = false
                }
            } label: {
                Label("Exit XR", systemImage: "xmark.circle.fill")
                    .font(.caption.bold())
            }
            .buttonStyle(.borderedProminent)
            .tint(xrSwiftColor(AvionicsColorSystem.caution))
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 2)
    }

    private var headerBar: some View {
        HStack(spacing: 16) {
            VStack(alignment: .leading, spacing: 2) {
                Text("SOKOLY FLIGHT DECK • \(controller.celestialBody.badgeLabel)")
                    .font(.headline.monospaced())
                Text(controller.transportStatus)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Menu {
                Section("Celestial Body") {
                    ForEach(PrimaryCelestialBody.allCases) { primary in
                        Button {
                            controller.setPrimaryBody(primary)
                        } label: {
                            Label(
                                "\(primary.rawValue) — \(primary.figureSummary)",
                                systemImage: primary == controller.primaryBody ? "checkmark.circle.fill" : primary.symbolName
                            )
                        }
                    }
                }
                if controller.primaryBody == .earth {
                    Section("Earth Vertical Datum") {
                        ForEach(EarthVerticalDatum.allCases) { datum in
                            Button {
                                controller.setEarthVerticalDatum(datum)
                            } label: {
                                Label(
                                    datum.title,
                                    systemImage: datum == controller.earthVerticalDatum ? "checkmark.circle.fill" : "arrow.up.and.down.circle"
                                )
                            }
                        }
                    }
                }
            } label: {
                Label(controller.celestialBody.badgeLabel, systemImage: "globe")
                    .font(.caption.monospaced())
            }
            Button {
                isCompactGlareShield.toggle()
            } label: {
                Label(
                    isCompactGlareShield ? "Expand Deck" : "Glare-Shield Bar",
                    systemImage: isCompactGlareShield ? "rectangle.expand.vertical" : "rectangle.compress.vertical"
                )
            }
            Button {
                openWindow(id: "terrain-volume")
            } label: {
                Label("3D Terrain Volume", systemImage: "cube.transparent")
            }
            Button {
                Task {
                    if isImmersiveOpen {
                        await dismissImmersiveSpace()
                        isImmersiveOpen = false
                    } else {
                        let res = await openImmersiveSpace(id: "svs-mixed")
                        if case .opened = res {
                            isImmersiveOpen = true
                        }
                    }
                }
            } label: {
                Label(
                    isImmersiveOpen ? "Exit XR SVS" : "Enter Mixed-Reality SVS",
                    systemImage: isImmersiveOpen ? "xmark.circle.fill" : "visionpro"
                )
            }
            .buttonStyle(.borderedProminent)
            .tint(isImmersiveOpen ? xrSwiftColor(AvionicsColorSystem.caution) : xrSwiftColor(AvionicsColorSystem.commanded))
        }
    }

    @ViewBuilder
    private var alertBannerIfActive: some View {
        if let frame = controller.latestFrame,
           frame.airspaceAlertLevel != .clear,
           !frame.airspaceAlertMessage.isEmpty {
            HStack {
                Image(systemName: "exclamationmark.triangle.fill")
                Text(frame.airspaceAlertMessage)
                    .font(.subheadline.weight(.bold).monospaced())
                Spacer()
                Text(alertBadge(frame.airspaceAlertLevel))
                    .font(.caption.monospaced().bold())
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
            .background(alertTint(frame.airspaceAlertLevel).opacity(0.28))
            .clipShape(RoundedRectangle(cornerRadius: 10))
        }
    }

    private var leftControlsColumn: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                crownBlendCard
                xrSensorFusionCard
                XrMultiSourceSurveillanceCard(controller: controller)
                ownshipReadoutCard
            }
        }
    }

    private var xrSensorFusionCard: some View {
        let st = controller.panelStatus
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label("Garmin GNSS / AHRS + Own IMU", systemImage: "gyroscope")
                    .font(.subheadline.bold())
                Spacer()
                Text(st.svsSensorBadgeText)
                    .font(.caption2.monospaced().bold())
                    .foregroundStyle(xrSwiftColor(AvionicsColorSystem.active))
            }

            Picker("XR Frame", selection: $controller.xrReferenceFrameMode) {
                ForEach(XrReferenceFrameMode.allCases) { mode in
                    Text(mode.rawValue).tag(mode)
                }
            }
            .pickerStyle(.segmented)

            Picker("Attitude Fusion", selection: $controller.attitudeFusionMode) {
                ForEach(SvsAttitudeFusionMode.allCases) { mode in
                    Text(mode.shortTitle).tag(mode)
                }
            }
            .pickerStyle(.segmented)

            HStack(spacing: 8) {
                Button {
                    controller.alignXrBoresightToCurrentHead()
                } label: {
                    Label("Align Nose", systemImage: "scope")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(xrSwiftColor(AvionicsColorSystem.commanded))
                .controlSize(.small)

                Button {
                    _ = controller.cageAttitudeZero()
                } label: {
                    Label("Cage 0°", systemImage: "level")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            Text(controller.attitudeFusionMode.detailSubtitle)
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
        .padding(14)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
    }

    private var crownBlendCard: some View {
        let blend = controller.latestFrame?.blend ?? SvsBlendWeights(crownTurn: controller.crownTurn)
        let virtPct = Int((blend.virtualTerrainOpacity * 100.0).rounded())
        let realPct = Int((blend.passthroughFraction * 100.0).rounded())

        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Digital Crown SVS / Reality Knob", systemImage: "dial.medium.fill")
                    .font(.subheadline.bold())
                Spacer()
            }
            HStack(spacing: 14) {
                RotaryBlendKnob(value: $crownScalar)
                    .frame(width: 78, height: 78)
                VStack(alignment: .leading, spacing: 6) {
                    Text("Virtual SVS: \(virtPct)% (≤85%)")
                        .font(.callout.monospaced().bold())
                        .foregroundStyle(xrSwiftColor(AvionicsColorSystem.commanded))
                    Text("Outside Real: \(realPct)% (≥15%)")
                        .font(.callout.monospaced().bold())
                        .foregroundStyle(xrSwiftColor(AvionicsColorSystem.active))
                    Slider(value: $crownScalar, in: 0.0...1.0)
                }
            }
            HStack(spacing: 8) {
                Button("HUD Only (0%)") { crownScalar = 0.0 }
                Button("See-Through Grid (14%)") { crownScalar = 0.16 }
                Button("IMC SVS (72%)") { crownScalar = 0.85 }
            }
            .buttonStyle(.bordered)
            .controlSize(.small)
            Toggle("IMC Sky Dimming (Progressive Crown)", isOn: $useProgressiveCrownStyle)
                .font(.caption)
            Text("Natural `.mixed` passthrough keeps 100% undimmed outside sky & cockpit visibility.")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
        .padding(14)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
    }

    private var ownshipReadoutCard: some View {
        let own = controller.latestFrame?.ownship
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Ownship GNSS & AHRS")
                    .font(.subheadline.bold())
                Spacer()
                Text(own?.callsign.isEmpty == false ? (own?.callsign ?? "") : "OWNSHIP")
                    .font(.caption.monospaced().bold())
                    .foregroundStyle(xrSwiftColor(AvionicsColorSystem.commanded))
            }
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 4) {
                GridRow {
                    metricCell("GNSS", own?.gnssValid == true ? formatLatLon(own) : "NO FIX")
                    metricCell("P-ALT", formatOpt(own?.pressureAltitudeFt, suffix: " FT", digits: 0))
                }
                GridRow {
                    metricCell("GS", formatOpt(own?.groundSpeedKt, suffix: " KT", digits: 0))
                    metricCell("IAS", formatOpt(own?.indicatedAirspeedKt, suffix: " KT", digits: 0, missing: "NO SENSOR"))
                }
                GridRow {
                    metricCell("VSI", formatOpt(own?.verticalSpeedFpm, suffix: " FPM", digits: 0, missing: "NO SENSOR"))
                    metricCell("AGL", formatOpt(own?.aglFt, suffix: " FT", digits: 0))
                }
                GridRow {
                    metricCell("HDG/TRK", formatOpt(own?.trueHeadingDeg ?? own?.groundTrackTrueDeg, suffix: "°T", digits: 0))
                    metricCell("ATT", formatAttitude(own))
                }
            }
            if let leg = own?.activeLeg, !leg.isEmpty {
                Text("Active Leg: \(leg)")
                    .font(.caption.monospaced())
                    .foregroundStyle(xrSwiftColor(AvionicsColorSystem.plan))
            }
        }
        .padding(14)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
    }

    private var instrumentsCenterColumn: some View {
        let compact = controller.latestFrame?.instruments.hwdCompactMode ?? false
        return VStack(spacing: 12) {
            HStack {
                Picker("Primary Display", selection: $show3dXrPreview) {
                    Text("3D XR Targets & SVS").tag(true)
                    Text("2D Conformal HUD").tag(false)
                }
                .pickerStyle(.segmented)
                .frame(maxWidth: 320)

                Spacer()
                Text(compact ? "HWD: COMPACT GLANCE (>35°)" : "HWD: FULL CONFORMAL")
                    .font(.caption2.monospaced().bold())
                    .foregroundStyle(xrSwiftColor(compact ? AvionicsColorSystem.caution : AvionicsColorSystem.active))
            }

            if show3dXrPreview && !isImmersiveOpen {
                XrConformalTargetViewport(controller: controller)
            } else {
                TransparentHudOverlay(display: controller.hudDisplay)
                    .frame(minHeight: 260)
            }

            VStack(alignment: .leading, spacing: 4) {
                Text("Vision Pro HWD Peripheral Symbology (`indicate-instrument-hmd`)")
                    .font(.caption.bold())
                TransparentHudOverlay(display: controller.hwdOverlayDisplay)
                    .frame(height: 112)
            }

            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("PFD")
                        .font(.caption.bold())
                    InstrumentPanel(display: controller.pfdDisplay)
                        .aspectRatio(4.0 / 3.0, contentMode: .fit)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text("HSI")
                        .font(.caption.bold())
                    InstrumentPanel(display: controller.hsiDisplay)
                        .aspectRatio(4.0 / 3.0, contentMode: .fit)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                }
            }
        }
    }

    private var rightSituationalColumn: some View {
        let traffic = controller.latestFrame?.traffic ?? []
        let airspaces = controller.latestFrame?.airspaces ?? []
        let st = controller.panelStatus

        return ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("XR Target Symbology & Declutter")
                        .font(.subheadline.bold())
                    Picker("Declutter", selection: $controller.xrDeclutterMode) {
                        ForEach(TrafficXrDeclutterMode.allCases) { mode in
                            Text(mode.rawValue).tag(mode)
                        }
                    }
                    .pickerStyle(.segmented)

                    Toggle("Co-Altitude Reference Stems", isOn: $controller.showCoAltitudeStems)
                        .font(.caption)
                    Toggle("Off-Boresight (>28°) HWD Cues", isOn: $controller.showOffAxisTargetCues)
                        .font(.caption)
                }
                .padding(14)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))

                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("Fused ADS-B Targets (\(traffic.count))")
                            .font(.subheadline.bold())
                        Spacer()
                        if st.dedupedGhostTracks > 0 {
                            Text("-\(st.dedupedGhostTracks) GHOSTS")
                                .font(.caption2.monospaced().bold())
                                .foregroundStyle(xrSwiftColor(AvionicsColorSystem.active))
                        }
                    }
                    if traffic.isEmpty {
                        Text("No active ADS-B targets in range")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        ForEach(traffic.prefix(12)) { t in
                            trafficRow(t)
                        }
                    }
                }
                .padding(14)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))

                VStack(alignment: .leading, spacing: 8) {
                    Text("3D Airspace Volumes (\(airspaces.count))")
                        .font(.subheadline.bold())
                    ForEach(airspaces.prefix(8)) { vol in
                        HStack(spacing: 8) {
                            Circle()
                                .fill(Color(red: Double(vol.rgb.x), green: Double(vol.rgb.y), blue: Double(vol.rgb.z)))
                                .frame(width: 10, height: 10)
                            Text(vol.label)
                                .font(.caption2.monospaced())
                                .lineLimit(1)
                            Spacer()
                            if vol.ownshipInside {
                                Text("INSIDE")
                                    .font(.caption2.monospaced().bold())
                                    .foregroundStyle(xrSwiftColor(AvionicsColorSystem.caution))
                            }
                        }
                    }
                }
                .padding(14)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
            }
        }
    }

    private func trafficRow(_ t: TrafficTarget) -> some View {
        let isDesignated = controller.designatedTrackId == t.trackId
        let relSign = t.relAltitudeHundredsFt >= 0 ? "+" : ""
        let rowColor = threatSwiftColor(t.threat, ownshipShadow: t.ownshipShadow)
        return Button {
            controller.toggleDesignatedTrack(t.trackId)
        } label: {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(t.ownshipShadow ? "OWN" : t.threat.badgeText)
                        .font(.caption2.monospaced().bold())
                        .padding(.horizontal, 5)
                        .padding(.vertical, 2)
                        .background(rowColor.opacity(0.24))
                        .foregroundStyle(rowColor)
                        .clipShape(RoundedRectangle(cornerRadius: 4))
                    Text(t.callsign)
                        .font(.callout.monospaced().bold())
                    Spacer()
                    Text(t.combinedSourceBadge)
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1.5)
                        .background(xrSwiftColor(t.isMultiSourceCorroborated ? AvionicsColorSystem.commanded : AvionicsColorSystem.control).opacity(0.28))
                        .foregroundStyle(xrSwiftColor(t.isMultiSourceCorroborated ? AvionicsColorSystem.commanded : AvionicsColorSystem.label))
                        .clipShape(RoundedRectangle(cornerRadius: 4))
                }
                HStack(spacing: 8) {
                    Text("\(relSign)\(String(format: "%02d", t.relAltitudeHundredsFt))\(t.verticalTrend.arrow)")
                        .font(.caption.monospaced())
                    Text(String(format: "%.1fNM", t.slantRangeNm))
                        .font(.caption.monospaced())
                    Text("\(Int(t.groundSpeedKt.rounded()))KT")
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                    Spacer()
                    if t.threat >= .trafficAdvisory, t.timeToCpaS > 1.0 {
                        Text("CPA \(Int(t.timeToCpaS.rounded()))s")
                            .font(.caption2.monospaced().bold())
                            .foregroundStyle(rowColor)
                    }
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(isDesignated ? xrSwiftColor(AvionicsColorSystem.active).opacity(0.24) : Color.clear)
            .clipShape(RoundedRectangle(cornerRadius: 8))
        }
        .buttonStyle(.plain)
    }

    private func metricCell(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(title)
                .font(.caption2)
                .foregroundStyle(.secondary)
            Text(value)
                .font(.caption.monospaced().bold())
        }
    }

    private func formatOpt(_ val: Double?, suffix: String, digits: Int, missing: String = "---") -> String {
        guard let val, val.isFinite else { return missing }
        return String(format: "%.\(digits)f%@", val, suffix)
    }

    private func formatLatLon(_ own: OwnshipSnapshot?) -> String {
        guard let lat = own?.latitudeDeg, let lon = own?.longitudeDeg else { return "NO FIX" }
        return String(format: "%.3f, %.3f", lat, lon)
    }

    private func formatAttitude(_ own: OwnshipSnapshot?) -> String {
        guard let p = own?.pitchDeg, let r = own?.rollDeg else { return "---" }
        return String(format: "P%+.1f° R%+.1f°", p, r)
    }

    private func alertBadge(_ level: AirspaceAlertLevel) -> String {
        switch level {
        case .clear: "CLEAR"
        case .proximity: "PROXIMITY"
        case .insideControlled: "CONTROLLED"
        case .restrictedOrTfrPenetration: "RESTRICTED / TFR"
        }
    }

    private func alertTint(_ level: AirspaceAlertLevel) -> Color {
        switch level {
        case .clear: xrSwiftColor(AvionicsColorSystem.active)
        case .proximity: xrSwiftColor(AvionicsColorSystem.caution)
        case .insideControlled: xrSwiftColor(AvionicsColorSystem.commanded)
        case .restrictedOrTfrPenetration: xrSwiftColor(AvionicsColorSystem.warning)
        }
    }

    private func threatSwiftColor(_ threat: TrafficThreatLevel, ownshipShadow: Bool) -> Color {
        if ownshipShadow { return xrSwiftColor(AvionicsColorSystem.disabled) }
        switch threat {
        case .other: return xrSwiftColor(AvionicsColorSystem.value)
        case .proximate: return xrSwiftColor(AvionicsColorSystem.commanded)
        case .trafficAdvisory: return xrSwiftColor(AvionicsColorSystem.caution)
        case .resolutionAdvisory: return xrSwiftColor(AvionicsColorSystem.warning)
        }
    }
}

/// Interactive cockpit rotary knob for dialing virtual SVS vs. real-world passthrough (`>= 15%` outside floor).
private struct RotaryBlendKnob: View {
    @Binding var value: Double
    @State private var dragBase: Double?

    var body: some View {
        let clamped = min(max(value, 0.0), 1.0)
        let angleDeg = -135.0 + clamped * 270.0
        ZStack {
            Circle()
                .trim(from: 0.0, to: 0.75 * 0.85)
                .stroke(Color.white.opacity(0.18), style: StrokeStyle(lineWidth: 6, lineCap: .round))
                .rotationEffect(.degrees(135))
            Circle()
                .trim(from: 0.75 * 0.85, to: 0.75)
                .stroke(xrSwiftColor(AvionicsColorSystem.active).opacity(0.75), style: StrokeStyle(lineWidth: 6, lineCap: .round))
                .rotationEffect(.degrees(135))
            Circle()
                .trim(from: 0.0, to: 0.75 * 0.85 * clamped)
                .stroke(xrSwiftColor(AvionicsColorSystem.commanded), style: StrokeStyle(lineWidth: 6, lineCap: .round))
                .rotationEffect(.degrees(135))
            Circle()
                .fill(.ultraThinMaterial)
                .padding(10)
            Capsule()
                .fill(xrSwiftColor(AvionicsColorSystem.commanded))
                .frame(width: 4, height: 18)
                .offset(y: -14)
                .rotationEffect(.degrees(angleDeg))
        }
        .contentShape(Circle())
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { drag in
                    if dragBase == nil { dragBase = value }
                    let base = dragBase ?? value
                    let delta = (-drag.translation.height + drag.translation.width) / 140.0
                    value = min(max(base + delta, 0.0), 1.0)
                }
                .onEnded { _ in dragBase = nil }
        )
    }
}
