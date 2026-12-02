import SwiftUI
import FlightDeckKit

/// Identifiable selection wrapper for opening `PadWaypointRouteEditSheet` from NavLog rows or route chips.
struct EditedRouteWaypointItem: Identifiable {
    let id = UUID()
    let index: Int
}

/// Liquid Glass inspector/editor for a flight-plan waypoint's **Altitude Constraint**,
/// **Turn Type (`Fly-By` vs. `Fly-Over ◎`)**, **Turn Direction (`Auto` / `Left` / `Right`)**,
/// and custom identifier / type.
struct PadWaypointRouteEditSheet: View {
    private enum AltMode: String, CaseIterable, Identifiable {
        case none = "None"
        case at = "At (@)"
        case atOrAbove = "Above (≥)"
        case atOrBelow = "Below (≤)"
        case between = "Between"

        var id: String { rawValue }
    }

    @Bindable var controller: FlightDeckController
    let waypointIndex: Int
    @Environment(\.dismiss) private var dismiss

    @State private var altMode: AltMode = .none
    @State private var primaryFeet: Int = 5_000
    @State private var upperFeet: Int = 7_000
    @State private var turnType: WaypointTurnType = .flyBy
    @State private var turnDirection: WaypointTurnDirection = .auto
    @State private var customIdentDraft: String = ""
    @State private var selectedKind: WaypointKind = .coordinate

    private var currentWaypoint: FlightPlanWaypoint? {
        guard waypointIndex >= 0, waypointIndex < controller.flightPlanWaypoints.count else {
            return nil
        }
        return controller.flightPlanWaypoints[waypointIndex]
    }

    private var isCustomEditable: Bool {
        guard let wp = currentWaypoint else { return false }
        return wp.kind == .coordinate || wp.pointKey.hasPrefix("usr:") || wp.pointKey.hasPrefix("panel:")
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                if let wp = currentWaypoint {
                    VStack(alignment: .leading, spacing: 14) {
                        headerSummaryCard(wp)
                        altitudeConstraintCard
                        turnGeometryCard
                        if isCustomEditable {
                            customWaypointIdentityCard
                        }
                        panelSpecDisclaimerBanner
                    }
                    .padding(16)
                } else {
                    ContentUnavailableView("Waypoint Removed", systemImage: "point.topleft.down.curvedto.point.bottomright.up")
                }
            }
            .navigationTitle(currentWaypoint.map { "Edit \($0.ident)" } ?? "Edit Waypoint")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        commitChanges()
                        dismiss()
                    }
                    .fontWeight(.bold)
                }
            }
        }
        .preferredColorScheme(.dark)
        .onAppear {
            seedFromWaypoint()
        }
    }

    private func headerSummaryCard(_ wp: FlightPlanWaypoint) -> some View {
        HStack(spacing: 10) {
            Image(systemName: wp.kind.symbolName)
                .font(.system(size: 18, weight: .bold))
                .foregroundStyle(wp.kind == .airport ? PadFplPalette.plannedRoute : PadFplPalette.waypoint)
                .frame(width: 34, height: 34)
                .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 9, style: .continuous))

            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(wp.ident)
                        .font(.system(size: 16, weight: .heavy, design: .monospaced))
                    Text("\(turnType == .flyOver ? "◎" : "")\(wp.ident)\(builtConstraint.capsuleSuffix)")
                        .font(.system(size: 11, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(PadFplPalette.plannedRoute.opacity(0.18), in: Capsule())
                        .foregroundStyle(PadFplPalette.plannedRoute)
                    Text(wp.kind.title.uppercased())
                        .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(PadFplPalette.surfaceWell, in: Capsule())
                        .foregroundStyle(.secondary)
                    if !wp.airwayOrProcedureTag.isEmpty {
                        Text(wp.airwayOrProcedureTag)
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(PadFplPalette.plannedRoute.opacity(0.16), in: Capsule())
                            .foregroundStyle(PadFplPalette.plannedRoute)
                    }
                }
                Text(wp.name)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private var altitudeConstraintCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Crossing Altitude Constraint", systemImage: "arrow.up.and.down.text.horizontal")
                    .font(.subheadline.weight(.bold))
                Spacer()
                if altMode != .none {
                    Text(builtConstraint.conciseLabel)
                        .font(.system(size: 11, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(PadFplPalette.plannedRoute.opacity(0.18), in: Capsule())
                        .foregroundStyle(PadFplPalette.plannedRoute)
                }
            }

            Picker("Constraint Mode", selection: $altMode) {
                ForEach(AltMode.allCases) { mode in
                    Text(mode.rawValue).tag(mode)
                }
            }
            .pickerStyle(.segmented)

            if altMode != .none {
                HStack(spacing: 12) {
                    Text(altMode == .between ? "FLOOR" : "ALTITUDE")
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(.secondary)
                    Spacer()
                    Stepper(
                        formatAltitude(primaryFeet),
                        value: $primaryFeet,
                        in: 500...45_000,
                        step: 500
                    )
                    .font(.system(size: 13, weight: .heavy, design: .monospaced))
                    .fixedSize()
                }

                if altMode == .between {
                    HStack(spacing: 12) {
                        Text("CEILING")
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .foregroundStyle(.secondary)
                        Spacer()
                        Stepper(
                            formatAltitude(max(upperFeet, primaryFeet)),
                            value: Binding(
                                get: { max(upperFeet, primaryFeet) },
                                set: { upperFeet = max($0, primaryFeet) }
                            ),
                            in: 500...45_000,
                            step: 500
                        )
                        .font(.system(size: 13, weight: .heavy, design: .monospaced))
                        .fixedSize()
                    }
                }

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach([2_000, 3_000, 4_000, 5_000, 7_000, 9_000, 11_000, 18_000], id: \.self) { preset in
                            Button(formatAltitude(preset)) {
                                primaryFeet = preset
                                if upperFeet < preset { upperFeet = preset + 2_000 }
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.mini)
                            .tint(primaryFeet == preset ? PadFplPalette.plannedRoute : .secondary)
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                        }
                    }
                }
            }
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private var turnGeometryCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("Sequencing & Turn Type (ARINC 424)", systemImage: "arrow.triangle.turn.up.right.diamond.fill")
                .font(.subheadline.weight(.bold))

            VStack(alignment: .leading, spacing: 4) {
                Text("WAYPOINT TRANSITION")
                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(.secondary)

                Picker("Turn Type", selection: $turnType) {
                    ForEach(WaypointTurnType.allCases) { tt in
                        Text(tt == .flyOver ? "◎ Fly-Over" : "Fly-By").tag(tt)
                    }
                }
                .pickerStyle(.segmented)

                Text(
                    turnType == .flyOver
                        ? "Aircraft must pass directly over the fix before starting the turn onto the outbound course (marked ◎ on map)."
                        : "Standard anticipated turn inside the fix boundary along the curved tangent transition."
                )
                .font(.caption2)
                .foregroundStyle(.secondary)
            }

            VStack(alignment: .leading, spacing: 4) {
                Text("FORCED TURN DIRECTION")
                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(.secondary)

                Picker("Turn Direction", selection: $turnDirection) {
                    ForEach(WaypointTurnDirection.allCases) { dir in
                        Text(dir.rawValue).tag(dir)
                    }
                }
                .pickerStyle(.segmented)
            }
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private var customWaypointIdentityCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label("Custom Waypoint Label & Category", systemImage: "tag.fill")
                .font(.subheadline.weight(.bold))

            HStack(spacing: 10) {
                TextField("IDENT", text: $customIdentDraft)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .font(.system(size: 13, weight: .bold, design: .monospaced))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .background(PadFplPalette.surfaceWell, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .frame(width: 150)

                Picker("Type", selection: $selectedKind) {
                    ForEach([WaypointKind.coordinate, .vfrWaypoint, .fix, .vor, .ndb], id: \.self) { kind in
                        Text(kind.title).tag(kind)
                    }
                }
                .pickerStyle(.menu)
            }
        }
        .padding(12)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    private var panelSpecDisclaimerBanner: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: "info.circle.fill")
                .foregroundStyle(PadFplPalette.plannedRoute)
                .padding(.top, 1)
            Text("Garmin Connext (`FPN/RI` / `FPN/RP`) only transmits lateral waypoints and GFP procedure tags on wire — assigned crossing altitudes and Fly-Over / turn direction are saved locally in EFB NavLog, map symbology, and `.fpl` export.")
                .font(.system(size: 10.5))
                .foregroundStyle(.secondary)
        }
        .padding(10)
        .background(PadFplPalette.plannedRoute.opacity(0.10), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private var builtConstraint: WaypointAltitudeConstraint {
        switch altMode {
        case .none:
            .none
        case .at:
            .at(feet: primaryFeet)
        case .atOrAbove:
            .atOrAbove(feet: primaryFeet)
        case .atOrBelow:
            .atOrBelow(feet: primaryFeet)
        case .between:
            .between(lowerFeet: min(primaryFeet, upperFeet), upperFeet: max(primaryFeet, upperFeet))
        }
    }

    private func formatAltitude(_ ft: Int) -> String {
        if ft >= 18_000 && ft % 100 == 0 {
            return "FL\(ft / 100)"
        }
        return "\(ft) FT"
    }

    private func seedFromWaypoint() {
        guard let wp = currentWaypoint else { return }
        turnType = wp.turnType
        turnDirection = wp.turnDirection
        customIdentDraft = wp.ident
        selectedKind = wp.kind
        let fallbackFt = max(controller.plannedCruiseAltitudeFt, 1_500)

        switch wp.altitudeConstraint {
        case .none:
            altMode = .none
            primaryFeet = fallbackFt
            upperFeet = fallbackFt + 2_000
        case .at(let ft):
            altMode = .at
            primaryFeet = ft
            upperFeet = ft + 2_000
        case .atOrAbove(let ft):
            altMode = .atOrAbove
            primaryFeet = ft
            upperFeet = ft + 2_000
        case .atOrBelow(let ft):
            altMode = .atOrBelow
            primaryFeet = ft
            upperFeet = ft + 2_000
        case .between(let lo, let hi):
            altMode = .between
            primaryFeet = lo
            upperFeet = max(hi, lo)
        }
    }

    private func commitChanges() {
        controller.updateFlightPlanWaypoint(
            at: waypointIndex,
            altitudeConstraint: builtConstraint,
            turnType: turnType,
            turnDirection: turnDirection,
            customIdent: isCustomEditable ? customIdentDraft : nil,
            customKind: isCustomEditable ? selectedKind : nil
        )
    }
}
