import SwiftUI
import FlightDeckKit

/// Thin SwiftUI view strictly driven by Rust `FlightPlanFormState` & `FlightPlanFormAction` (Groups A-H).
struct PadFlightPlanFilingSheet: View {
    @Bindable var controller: FlightDeckController
    var initialRecord: FlightPlanRecord
    @Environment(\.dismiss) private var dismiss

    @State private var vm: FlightPlanFormState?
    @State private var arrivalCloseLocation: String = ""
    @State private var isSubmitting: Bool = false
    @State private var errorMessage: String?
    @State private var isAccountSheetPresented: Bool = false

    var body: some View {
        NavigationStack {
            Form {
                if let vm {
                    if let blocked = vm.authBlockedReason {
                        let statusMessage: String = switch controller.filingAuthStatus {
                        case let .emailUnverified(_, _, _, reason), let .signInRequired(reason), let .oidcNotConfigured(reason):
                            reason
                        case .authenticated:
                            blocked
                        }
                        Section {
                            VStack(alignment: .leading, spacing: 10) {
                                Label(statusMessage, systemImage: "lock.shield")
                                    .font(.callout)
                                    .foregroundStyle(.red)
                                Button {
                                    isAccountSheetPresented = true
                                } label: {
                                    Label(
                                        controller.isOidcFilingConfigured
                                            ? "Sign in with Passkey / OIDC"
                                            : "Account & OIDC Settings…",
                                        systemImage: controller.isOidcFilingConfigured
                                            ? "person.badge.key"
                                            : "person.crop.circle"
                                    )
                                }
                                .buttonStyle(.borderedProminent)
                            }
                            .padding(.vertical, 4)
                        }
                    }

                    Section("Aircraft & Flight Rules (Items 7-9)") {
                        Picker("Flight Rules", selection: Binding(
                            get: { vm.record.plan.flightRules },
                            set: { dispatch(.setFlightRules($0)) }
                        )) {
                            ForEach(FlightRules.allCases, id: \.self) { r in
                                Text(r.rawValue).tag(r)
                            }
                        }
                        .pickerStyle(.segmented)
                        .disabled(!vm.canEditFlightRules)

                        TextField("Item 7 Aircraft ID", text: Binding(
                            get: { vm.record.plan.aircraftId.item7Code },
                            set: { dispatch(.setAircraftId(.registration($0))) }
                        ))
                        .textInputAutocapitalization(.characters)

                        LabeledContent("Encoded 10a / 10b") {
                            Text("\(vm.encoded10a) / \(vm.encoded10b)")
                                .font(.caption.monospaced())
                        }
                        if vm.requiresTypField18 {
                            TextField("TYP/ Aircraft Description (ZZZZ)", text: field18Binding("TYP/", vm.record.plan.field18.typ))
                        }
                        if vm.requiresRegField18 {
                            TextField("REG/ Aircraft Registration", text: field18Binding("REG/", vm.record.plan.field18.reg))
                                .textInputAutocapitalization(.characters)
                        }
                    }

                    Section("Route & Schedule (Items 13-16)") {
                        TextField("Departure (ICAO / ZZZZ / AFIL)", text: Binding(
                            get: { vm.record.plan.departure?.icaoString ?? "" },
                            set: { dispatch(.setDeparture($0)) }
                        ))
                        .textInputAutocapitalization(.characters)
                        if vm.requiresDepField18 {
                            TextField("DEP/ Non-standard Departure Detail", text: field18Binding("DEP/", vm.record.plan.field18.dep))
                        }

                        TextField("Destination (ICAO / ZZZZ)", text: Binding(
                            get: { vm.record.plan.destination?.icaoString ?? "" },
                            set: { dispatch(.setDestination($0)) }
                        ))
                        .textInputAutocapitalization(.characters)
                        if vm.requiresDestField18 {
                            TextField("DEST/ Non-standard Destination Detail", text: field18Binding("DEST/", vm.record.plan.field18.dest))
                        }

                        HStack {
                            Text("Departure")
                            Spacer()
                            Button("+30m") {
                                let p = controller.pilotProfile
                                dispatch(.applyMinutesFromNow(minutes: 30, tzOffsetMinutes: p.preferredTzOffsetMinutes, tzLabel: p.preferredTzLabel))
                            }
                            Button("+60m") {
                                let p = controller.pilotProfile
                                dispatch(.applyMinutesFromNow(minutes: 60, tzOffsetMinutes: p.preferredTzOffsetMinutes, tzLabel: p.preferredTzLabel))
                            }
                        }
                        if let zulu = vm.zuluDeparturePreview {
                            LabeledContent("Zulu / Local ETD") {
                                Text("\(zulu) (\(vm.localDeparturePreview ?? "—"))")
                                    .font(.caption.monospaced())
                            }
                        }

                        TextField("Speed (e.g. N0115 or M084)", text: Binding(
                            get: { vm.record.plan.cruisingSpeed.icaoString },
                            set: { dispatch(.setCruisingSpeed($0)) }
                        ))
                        .textInputAutocapitalization(.characters)
                        TextField(
                            vm.allowVfrNnnLevel ? "Level (A055, F240, or VFR/nnn)" : "Level (A055, F180, VFR)",
                            text: Binding(
                                get: { vm.record.plan.cruisingLevel.icaoString },
                                set: { dispatch(.setCruisingLevel($0)) }
                            )
                        )
                        .textInputAutocapitalization(.characters)

                        TextField("Route (e.g. DCT or V3 MXE)", text: Binding(
                            get: { vm.record.plan.routeRaw },
                            set: { dispatch(.setRoute($0)) }
                        ))
                        .textInputAutocapitalization(.characters)

                        TextField("Total EET (HHMM, e.g. 0115)", text: Binding(
                            get: { vm.record.plan.totalEet?.hhmmString ?? "" },
                            set: { dispatch(.setTotalEet($0)) }
                        ))
                        .textInputAutocapitalization(.characters)

                        TextField("Alternate 1 (Optional)", text: Binding(
                            get: { vm.record.plan.alternate1?.icaoString ?? "" },
                            set: { dispatch(.setAlternate1($0)) }
                        ))
                        .textInputAutocapitalization(.characters)
                        if vm.requiresAltnField18 {
                            TextField("ALTN/ Alternate Detail", text: field18Binding("ALTN/", vm.record.plan.field18.altn))
                        }
                    }

                    Section("Other & Supplementary (Items 18-19 / G-01)") {
                        TextField("Field 18 RMK/ (Sent to ATC)", text: field18Binding("RMK/", vm.record.plan.field18.rmk))
                        Text(vm.field18RmkHint).font(.caption2).foregroundStyle(.secondary)
                        LabeledContent("Canonical Field 18") {
                            Text(vm.encodedField18).font(.caption.monospaced()).foregroundStyle(.secondary)
                        }
                        TextField("Fuel Endurance (HHMM)", text: Binding(
                            get: { vm.record.plan.supplementary.fuelEndurance?.hhmmString ?? "" },
                            set: { dispatch(.setFuelEndurance($0)) }
                        ))
                        TextField("Persons on Board (POB)", text: Binding(
                            get: { vm.record.plan.supplementary.personsOnBoard },
                            set: { dispatch(.setPersonsOnBoard($0)) }
                        ))
                        TextField("Aircraft Color & Marking (H-04)", text: Binding(
                            get: { vm.record.plan.supplementary.colorAndMarkings },
                            set: { dispatch(.setAircraftColor($0)) }
                        ))
                        .textInputAutocapitalization(.characters)
                        TextField("Supplemental Remarks (Flight Service Only)", text: Binding(
                            get: { vm.record.plan.supplementary.supplementalRemarks ?? "" },
                            set: { dispatch(.setSupplementalRemarks($0)) }
                        ))
                        Text(vm.supplementalRmkHint).font(.caption2).foregroundStyle(.secondary)
                    }

                    if case let .filed(meta) = vm.record.filing, meta.status == .overdue {
                        Section("Overdue Arrival Report (C-14A / F-02)") {
                            TextField("Landing Location Description (Required)", text: $arrivalCloseLocation)
                        }
                    }

                    if !vm.issues.isEmpty {
                        Section("Validation Issues") {
                            ForEach(vm.issues) { issue in
                                Label(issue.message, systemImage: "exclamationmark.triangle.fill")
                                    .font(.caption)
                                    .foregroundStyle(issue.severity == .error ? .red : .orange)
                            }
                        }
                    }

                    Section("Lifecycle Actions") {
                        let hasValidationErrors = vm.issues.contains { $0.severity == .error }
                        ForEach(vm.capabilities) { cap in
                            let promptSignInOnTap = !cap.enabled
                                && vm.authBlockedReason != nil
                                && cap.disabledReason == vm.authBlockedReason
                                && (!hasValidationErrors || cap.action == "brief")
                            VStack(alignment: .leading, spacing: 2) {
                                Button {
                                    if promptSignInOnTap {
                                        isAccountSheetPresented = true
                                    } else {
                                        executeCapability(cap.action)
                                    }
                                } label: {
                                    HStack {
                                        Text(promptSignInOnTap ? "\(cap.label) (Sign In Required)" : cap.label)
                                        Spacer()
                                        if promptSignInOnTap {
                                            Image(systemName: "person.badge.key")
                                                .foregroundStyle(.secondary)
                                        }
                                    }
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                }
                                .disabled((!cap.enabled && !promptSignInOnTap) || isSubmitting)
                                if let reason = cap.disabledReason, !cap.enabled {
                                    Text(reason).font(.caption2).foregroundStyle(.secondary)
                                }
                            }
                        }
                    }

                    if let errorMessage {
                        Section {
                            Text(errorMessage).font(.caption).foregroundStyle(.red)
                        }
                    }
                }
            }
            .navigationTitle("ICAO Flight Plan")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save Draft") {
                        guard let rec = vm?.record else { return }
                        do {
                            try controller.saveFlightPlanRecord(rec)
                            dismiss()
                        } catch {
                            errorMessage = error.localizedDescription
                        }
                    }
                }
            }
            .onAppear {
                vm = try? FplBridge.planFormInit(
                    record: initialRecord,
                    authGate: controller.authSessionGate
                )
            }
            .onReceive(NotificationCenter.default.publisher(for: .oidcSessionDidChange)) { _ in
                refreshAuthAndForm()
            }
            .onChange(of: isAccountSheetPresented) { _, presented in
                if !presented {
                    refreshAuthAndForm()
                }
            }
            .sheet(isPresented: $isAccountSheetPresented) {
                PadBriefingCredentialSheet(controller: controller)
                    .presentationDetents([.large])
                    .presentationDragIndicator(.visible)
            }
        }
    }

    private func refreshAuthAndForm() {
        controller.reloadUserFilingStore()
        let currentRecord = vm?.record ?? initialRecord
        vm = try? FplBridge.planFormInit(
            record: currentRecord,
            authGate: controller.authSessionGate
        )
    }

    private func field18Binding(_ tag: String, _ current: String?) -> Binding<String> {
        Binding(
            get: { current ?? "" },
            set: { dispatch(.setField18Subfield(tag: tag, value: $0)) }
        )
    }

    private func dispatch(_ action: FlightPlanFormAction) {
        guard let current = vm else { return }
        do {
            vm = try FplBridge.planFormReduce(current, action: action)
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func executeCapability(_ capAction: String) {
        guard let rec = vm?.record else { return }
        if capAction == "brief" {
            Task { @MainActor in
                _ = await controller.requestCurrentRouteBriefing()
            }
            return
        }
        let now = Int64(Date().timeIntervalSince1970)
        let action: FilingAction? = switch capAction {
        case "file": .file(providerPlanId: "", beaconCode: nil)
        case "amend": .amend(proposedPlan: rec.plan)
        case "activate": .activate(departureUtcUnix: rec.plan.departureSchedule.departureUtcUnix ?? now)
        case "cancel": .cancel
        case "close": .close(arrivalLocation: arrivalCloseLocation.isEmpty ? nil : arrivalCloseLocation)
        default: nil
        }
        guard let action else { return }
        isSubmitting = true
        errorMessage = nil
        Task { @MainActor in
            defer { isSubmitting = false }
            do {
                let updated = try await controller.applyFlightPlanLifecycle(record: rec, action: action, nowUnix: now)
                vm = try FplBridge.planFormInit(
                    record: updated,
                    authGate: controller.authSessionGate,
                    nowUnix: now
                )
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }
}
