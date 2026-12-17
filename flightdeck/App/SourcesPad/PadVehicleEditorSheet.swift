import SwiftUI
import FlightDeckKit

/// Thin SwiftUI editor strictly driven by Rust `VehicleEditorState` & `VehicleEditorAction` (A-02, A-03, A-06, B-03, H-04).
struct PadVehicleEditorSheet: View {
    @Bindable var controller: FlightDeckController
    var initialVehicle: UserVehicle?
    @Environment(\.dismiss) private var dismiss

    @State private var selectedId: String = ""
    @State private var vm: VehicleEditorState?
    @State private var errorMessage: String?
    @State private var classification: RegistrationClassification?
    @State private var lookupRecord: AircraftRegistryRecord?
    @State private var isLookingUp: Bool = false
    @State private var lookupError: String?
    @State private var appliedRegistryTail: String?
    @State private var referenceSection: PadIcaoReferenceSection?
    @State private var showExtendedComNav: Bool = false
    @State private var inspectedCodeDoc: IcaoCodeDoc?

    private let catalog = FplBridge.cachedVehicleCodeCatalog

    var body: some View {
        NavigationStack {
            Form {
                Section("Saved Aircraft") {
                    Picker("Aircraft", selection: $selectedId) {
                        ForEach(controller.userVehicles) { v in
                            let tailLabel = v.identity.registration.isEmpty ? "New Aircraft" : v.identity.registration
                            let typeLabel = v.identity.aircraftType.displayCode.isEmpty ? "—" : v.identity.aircraftType.displayCode
                            Text("\(tailLabel) · \(typeLabel)\(v.isDefault ? " ★" : "")")
                                .tag(v.id)
                        }
                    }
                    .onChange(of: selectedId) { _, newId in
                        if let found = controller.userVehicles.first(where: { $0.id == newId }) {
                            vm = try? FplBridge.vehicleEditorInit(found)
                            appliedRegistryTail = nil
                            lookupRecord = nil
                            lookupError = nil
                            refreshClassification()
                        }
                    }
                    HStack {
                        Button("New Aircraft") {
                            let fresh = UserVehicle(
                                id: UUID().uuidString,
                                ownerUserId: controller.activeUserId,
                                displayName: "",
                                isDefault: false,
                                identity: VehicleIdentity(
                                    registration: "",
                                    aircraftType: .icao("")
                                )
                            )
                            selectedId = fresh.id
                            appliedRegistryTail = nil
                            lookupRecord = nil
                            lookupError = nil
                            vm = try? FplBridge.vehicleEditorInit(fresh)
                            refreshClassification()
                        }
                        Spacer()
                        if let v = vm?.vehicle, controller.userVehicles.contains(where: { $0.id == v.id && !$0.isDefault }) {
                            Button("Set Default") {
                                try? controller.setDefaultUserVehicle(id: v.id)
                                vm = try? FplBridge.vehicleEditorInit(controller.selectedUserVehicle)
                            }
                        }
                    }
                }

                if let vm {
                    Section {
                        TextField("Tail Registration (e.g. N172SP, D-EABC, 30+45)", text: textBinding({ vm.vehicle.identity.registration }) { .setRegistration($0) })
                            .textInputAutocapitalization(.characters)
                            .keyboardType(.asciiCapable)
                            .autocorrectionDisabled(true)

                        registryLookupBar(vm: vm)

                        if let rec = lookupRecord {
                            registryConfirmationCard(rec)
                        } else if let lookupError {
                            HStack(spacing: 6) {
                                Image(systemName: "exclamationmark.circle")
                                    .foregroundStyle(.orange)
                                Text(lookupError)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }

                        if lookupRecord == nil,
                           let offlineHex = classification?.modeSHexOffline,
                           (vm.vehicle.identity.icao24Hex ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                            Button {
                                dispatch(.setIcao24Hex(offlineHex))
                            } label: {
                                Label("Use Offline Mode S Hex (\(offlineHex))", systemImage: "cpu")
                                    .font(.caption)
                            }
                        }

                        TextField("ICAO Type (e.g. C172 or ZZZZ)", text: Binding(
                            get: { vm.vehicle.identity.aircraftType.displayCode },
                            set: { code in
                                dispatch(.setAircraftType(code: code, typDescription: vm.vehicle.identity.aircraftType.typDescription, autoWake: true))
                            }
                        ))
                        .textInputAutocapitalization(.characters)
                        .keyboardType(.asciiCapable)
                        .autocorrectionDisabled(true)

                        if vm.requiresTypDescription {
                            TextField("TYP/ Non-standard Aircraft Description", text: Binding(
                                get: { vm.vehicle.identity.aircraftType.typDescription ?? "" },
                                set: { desc in
                                    dispatch(.setAircraftType(code: "ZZZZ", typDescription: desc, autoWake: false))
                                }
                            ))
                        }

                        VStack(alignment: .leading, spacing: 4) {
                            Picker("Wake Turbulence (Item 9)", selection: Binding(
                                get: { vm.vehicle.identity.wakeTurbulence },
                                set: { dispatch(.setWakeTurbulence($0)) }
                            )) {
                                ForEach(WakeTurbulenceCategory.allCases, id: \.self) { w in
                                    Text(wakeOptionLabel(w)).tag(w)
                                }
                            }
                            if let wakeDoc = catalog.wakeDoc(for: vm.vehicle.identity.wakeTurbulence) {
                                Text(wakeDoc.detail)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        TextField("Callsign (Optional — auto-sets REG/)", text: textBinding({ vm.vehicle.identity.defaultCallsign ?? "" }) { .setDefaultCallsign($0) })
                            .textInputAutocapitalization(.characters)
                            .keyboardType(.asciiCapable)
                            .autocorrectionDisabled(true)
                        TextField("ICAO 24-bit Hex (CODE/)", text: textBinding({ vm.vehicle.identity.icao24Hex ?? "" }) { .setIcao24Hex($0) })
                            .textInputAutocapitalization(.characters)
                            .keyboardType(.asciiCapable)
                            .autocorrectionDisabled(true)
                        TextField("Display Name (Optional)", text: textBinding({ vm.vehicle.displayName }) { .setDisplayName($0) })
                    } header: {
                        sectionHeader("Airframe Identity (Items 7, 9, CODE/)", section: .general)
                    } footer: {
                        Text("Item 7 files Tail Registration unless Callsign overrides it (auto-adding REG/). Item 9 uses ICAO Doc 8643 type + wake category (L/M/H), or ZZZZ with Field 18 TYP/.")
                    }

                    Section {
                        let primaryDocs = primaryComNavDocs(vm: vm)
                        let extendedDocs = extendedComNavDocs(vm: vm)
                        ForEach(primaryDocs) { doc in
                            if let code = ComNavCode(rawValue: doc.code) {
                                comNavRow(doc: doc, code: code, vm: vm)
                            }
                        }
                        if !extendedDocs.isEmpty {
                            DisclosureGroup("More Field 10a Codes (\(extendedDocs.count))", isExpanded: $showExtendedComNav) {
                                ForEach(extendedDocs) { doc in
                                    if let code = ComNavCode(rawValue: doc.code) {
                                        comNavRow(doc: doc, code: code, vm: vm)
                                    }
                                }
                            }
                            .font(.subheadline)
                        }
                    } header: {
                        sectionHeader("Field 10a Com/Nav & MEL (\(vm.encoded10aPreview))", section: .comNav)
                    } footer: {
                        Text("Tap a code for full ICAO Doc 4444 / FAA AIM details. Toggle OK / INOP for MEL: inoperative units are omitted from filed plans without changing your saved airframe. N (NIL) is mutually exclusive.")
                    }

                    Section {
                        VStack(alignment: .leading, spacing: 4) {
                            Picker("Transponder", selection: Binding(
                                get: { vm.vehicle.avionics.surveillance.transponder?.code },
                                set: { code in
                                    dispatch(.setTransponder(code.map { EquipmentToggle(code: $0, serviceable: true) }))
                                }
                            )) {
                                Text("None (N — \(catalog.surveillanceNil.title))").tag(TransponderCode?.none)
                                ForEach(orderedTransponders(), id: \.self) { c in
                                    Text(transponderOptionLabel(c)).tag(TransponderCode?.some(c))
                                }
                            }
                            if let xpdr = vm.vehicle.avionics.surveillance.transponder,
                               let xpdrDoc = catalog.transponderDoc(for: xpdr.code) {
                                Text(xpdrDoc.detail)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            } else if !catalog.surveillanceNil.detail.isEmpty {
                                Text(catalog.surveillanceNil.detail)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        if let xpdr = vm.vehicle.avionics.surveillance.transponder {
                            Toggle("Transponder Serviceable", isOn: Binding(
                                get: { xpdr.serviceable },
                                set: { srv in dispatch(.setTransponder(EquipmentToggle(code: xpdr.code, serviceable: srv))) }
                            ))
                        }
                        VStack(alignment: .leading, spacing: 4) {
                            Picker("1090ES ADS-B", selection: Binding(
                                get: { vm.vehicle.avionics.surveillance.adsb1090?.code },
                                set: { code in
                                    dispatch(.setAdsb1090(code.map { EquipmentToggle(code: $0, serviceable: true) }))
                                }
                            )) {
                                Text("None").tag(Adsb1090Code?.none)
                                ForEach(Adsb1090Code.allCases, id: \.self) { c in
                                    Text(adsb1090OptionLabel(c)).tag(Adsb1090Code?.some(c))
                                }
                            }
                            if let b = vm.vehicle.avionics.surveillance.adsb1090,
                               let doc = catalog.adsb1090Doc(for: b.code) {
                                Text(doc.detail)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        VStack(alignment: .leading, spacing: 4) {
                            Picker("UAT ADS-B", selection: Binding(
                                get: { vm.vehicle.avionics.surveillance.adsbUat?.code },
                                set: { code in
                                    dispatch(.setAdsbUat(code.map { EquipmentToggle(code: $0, serviceable: true) }))
                                }
                            )) {
                                Text("None").tag(AdsbUatCode?.none)
                                ForEach(AdsbUatCode.allCases, id: \.self) { c in
                                    Text(adsbUatOptionLabel(c)).tag(AdsbUatCode?.some(c))
                                }
                            }
                            if let u = vm.vehicle.avionics.surveillance.adsbUat,
                               let doc = catalog.adsbUatDoc(for: u.code) {
                                Text(doc.detail)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    } header: {
                        sectionHeader("Field 10b Surveillance & MEL (\(vm.encoded10bPreview))", section: .surveillance)
                    } footer: {
                        Text("Encoded in canonical order: Transponder + ADS-B + ADS-C, or N when none are serviceable. Filing ADS-B or ADS-C requires a transponder letter (FAA AIM TBL 5-1-5).")
                    }

                    Section {
                        TextField(
                            "Aircraft Color & Markings (Required, e.g. WHITE:BLUE)",
                            text: Binding(
                                get: { vm.vehicle.sar.colorAndMarkings },
                                set: { raw in
                                    let sanitized = Self.sanitizeAppearanceInput(raw)
                                    dispatch(.setColorAndMarkings(sanitized))
                                }
                            )
                        )
                        .textInputAutocapitalization(.characters)
                        .keyboardType(.asciiCapable)
                        .autocorrectionDisabled(true)
                        Toggle("ELT / ELBA Emergency Beacon", isOn: Binding(
                            get: { vm.vehicle.sar.emergencyRadios.elba },
                            set: { v in
                                let r = vm.vehicle.sar.emergencyRadios
                                dispatch(.setEmergencyRadios(vhf: r.vhf, uhf: r.uhf, elba: v))
                            }
                        ))
                    } header: {
                        Text("Appearance & Survival Equipment (Item 19 / H-04)")
                    } footer: {
                        Text("A/ exterior color & markings (separate colors with ':', e.g. WHITE:BLUE). ELBA enables R/E in Item 19 when a 406/121.5 MHz beacon is carried.")
                    }

                    if !vm.issues.isEmpty {
                        Section("Validation") {
                            ForEach(vm.issues) { issue in
                                Label(issue.message, systemImage: "exclamationmark.triangle.fill")
                                    .font(.caption)
                                    .foregroundStyle(.orange)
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
            .navigationTitle("Aircraft & Avionics")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        referenceSection = .comNav
                    } label: {
                        Label("ICAO Guide", systemImage: "info.circle")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        guard let v = vm?.vehicle else { return }
                        do {
                            try controller.upsertUserVehicle(v)
                            dismiss()
                        } catch {
                            errorMessage = error.localizedDescription
                        }
                    }
                    .disabled(vm?.canSave != true)
                }
            }
            .sheet(item: $referenceSection) { section in
                PadIcaoCodeReferenceSheet(catalog: catalog, section: section)
            }
            .alert(
                inspectedCodeDoc.map { "\($0.code) — \($0.title)" } ?? "",
                isPresented: Binding(
                    get: { inspectedCodeDoc != nil },
                    set: { if !$0 { inspectedCodeDoc = nil } }
                ),
                presenting: inspectedCodeDoc
            ) { _ in
                Button("OK", role: .cancel) { inspectedCodeDoc = nil }
            } message: { doc in
                Text("\(doc.detail)\n\n\(doc.reference)")
            }
            .onAppear {
                let target = initialVehicle ?? controller.selectedUserVehicle
                selectedId = target.id
                appliedRegistryTail = nil
                vm = try? FplBridge.vehicleEditorInit(target)
                refreshClassification()
            }
            .onChange(of: vm?.vehicle.identity.registration) { oldReg, newReg in
                lookupRecord = nil
                lookupError = nil
                refreshClassification()
                let prev = (oldReg ?? "").trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
                let next = (newReg ?? "").trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
                if let applied = appliedRegistryTail,
                   next != applied.uppercased() || next.count < prev.count {
                    clearAppliedRegistryFields()
                }
            }
        }
    }

    @ViewBuilder
    private func registryLookupBar(vm: VehicleEditorState) -> some View {
        let trimmed = vm.vehicle.identity.registration.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    if let cls = classification {
                        HStack(spacing: 6) {
                            Text(cls.normalized)
                                .font(.caption.monospaced().bold())
                            Text(cls.authorityLabel)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        if let hint = cls.classHint {
                            Text(hint)
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                Spacer()
                if classification?.supportsOnlineLookup == true {
                    Button {
                        runLookup(for: vm.vehicle.identity.registration)
                    } label: {
                        if isLookingUp {
                            ProgressView()
                                .controlSize(.small)
                        } else {
                            Label("Look up FAA", systemImage: "magnifyingglass")
                                .font(.caption.bold())
                        }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(isLookingUp)
                }
            }
        }
    }

    @ViewBuilder
    private func registryConfirmationCard(_ rec: AircraftRegistryRecord) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if rec.status == .reserved {
                Label("Reserved N-Number (no active airframe on file)", systemImage: "bookmark")
                    .font(.caption.bold())
                    .foregroundStyle(.orange)
                HStack {
                    if let hex = rec.modeSHex {
                        Button("Apply Mode S Hex (\(hex))") {
                            dispatch(.setRegistration(rec.registration))
                            dispatch(.setIcao24Hex(hex))
                            appliedRegistryTail = rec.registration
                            lookupRecord = nil
                        }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                    }
                    Button("Dismiss") { lookupRecord = nil }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                }
            } else {
                Text(rec.suggestedDisplayName ?? [rec.mfrYear, rec.manufacturer, rec.model].compactMap { $0 }.joined(separator: " "))
                    .font(.subheadline.bold())
                let detailParts = [rec.aircraftTypeDesc, rec.engineTypeDesc, rec.classification].compactMap { $0 }
                if !detailParts.isEmpty {
                    Text(detailParts.joined(separator: " · "))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                HStack(spacing: 10) {
                    if let hex = rec.modeSHex {
                        Text("Mode S: \(hex)")
                            .font(.caption2.monospaced())
                    }
                    if let icao = rec.suggestedIcaoType {
                        Text("ICAO: \(icao) (\(rec.suggestedWake ?? "L"))")
                            .font(.caption2.monospaced())
                    }
                }
                .foregroundStyle(.secondary)

                Text("Avionics (10a/10b) & color remain unchanged.")
                    .font(.caption2)
                    .foregroundStyle(.secondary)

                HStack {
                    Button("Apply") {
                        applyRegistryRecord(rec)
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                    Button("Dismiss") {
                        lookupRecord = nil
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
            }
        }
        .padding(.vertical, 4)
    }

    private func refreshClassification() {
        let reg = vm?.vehicle.identity.registration ?? ""
        classification = try? AircraftRegistryBridge.classify(reg)
    }

    private func runLookup(for rawTail: String) {
        isLookingUp = true
        lookupError = nil
        lookupRecord = nil
        Task { @MainActor in
            defer { isLookingUp = false }
            do {
                lookupRecord = try await AircraftRegistryBridge.lookup(tail: rawTail)
            } catch {
                lookupError = error.localizedDescription
            }
        }
    }

    private func clearAppliedRegistryFields() {
        dispatch(.setDisplayName(""))
        dispatch(.setAircraftType(code: "", typDescription: nil, autoWake: false))
        dispatch(.setWakeTurbulence(.light))
        dispatch(.setIcao24Hex(""))
        appliedRegistryTail = nil
    }

    private func applyRegistryRecord(_ rec: AircraftRegistryRecord) {
        dispatch(.setRegistration(rec.registration))
        if let name = rec.suggestedDisplayName, !name.isEmpty {
            dispatch(.setDisplayName(name))
        }
        if let icao = rec.suggestedIcaoType, !icao.isEmpty {
            dispatch(.setAircraftType(
                code: icao,
                typDescription: rec.suggestedTypDescription,
                autoWake: true
            ))
        }
        if let wakeRaw = rec.suggestedWake,
           let wake = WakeTurbulenceCategory(rawValue: wakeRaw) {
            dispatch(.setWakeTurbulence(wake))
        }
        if let hex = rec.modeSHex, !hex.isEmpty {
            dispatch(.setIcao24Hex(hex))
        }
        appliedRegistryTail = rec.registration
        lookupRecord = nil
    }

    private func sectionHeader(_ title: String, section: PadIcaoReferenceSection) -> some View {
        HStack {
            Text(title)
            Spacer()
            Button {
                referenceSection = section
            } label: {
                Image(systemName: "info.circle")
                    .font(.caption)
                    .textCase(nil)
            }
            .accessibilityLabel("Explain \(title)")
        }
    }

    @ViewBuilder
    private func comNavRow(doc: IcaoCodeDoc, code: ComNavCode, vm: VehicleEditorState) -> some View {
        let entry = vm.vehicle.avionics.comNav.entries.first { $0.code == code }
        HStack(alignment: .center, spacing: 10) {
            Button {
                inspectedCodeDoc = doc
            } label: {
                HStack(alignment: .top, spacing: 10) {
                    Text(doc.code)
                        .font(.subheadline.monospaced().bold())
                        .frame(minWidth: 28)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(
                            entry != nil ? Color.accentColor.opacity(0.15) : Color.secondary.opacity(0.12),
                            in: RoundedRectangle(cornerRadius: 6)
                        )
                        .foregroundStyle(entry != nil ? Color.accentColor : Color.primary)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(doc.title)
                            .font(.subheadline.weight(.medium))
                            .foregroundStyle(.primary)
                        if !doc.detail.isEmpty {
                            Text(doc.detail)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(2)
                        }
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            Spacer(minLength: 6)
            Toggle("Installed", isOn: Binding(
                get: { entry != nil },
                set: { on in dispatch(.setComNavCode(code: code, installed: on, serviceable: entry?.serviceable ?? true)) }
            ))
            .labelsHidden()
            if let entry {
                Toggle(entry.serviceable ? "OK" : "INOP", isOn: Binding(
                    get: { entry.serviceable },
                    set: { srv in dispatch(.setComNavCode(code: code, installed: true, serviceable: srv)) }
                ))
                .toggleStyle(.button)
                .tint(entry.serviceable ? .green : .orange)
            }
        }
    }

    private func primaryComNavDocs(vm: VehicleEditorState) -> [IcaoCodeDoc] {
        let installed = Set(vm.vehicle.avionics.comNav.entries.map(\.code))
        if catalog.comNav.isEmpty {
            return [ComNavCode.S, .G, .D, .O, .L, .B, .R, .Z, .Y, .W, .H, .I, .N].map {
                IcaoCodeDoc(code: $0.rawValue, title: $0.rawValue, detail: "", reference: "", common: true)
            }
        }
        return catalog.comNav.filter { doc in
            doc.common || (ComNavCode(rawValue: doc.code).map { installed.contains($0) } ?? false)
        }
    }

    private func extendedComNavDocs(vm: VehicleEditorState) -> [IcaoCodeDoc] {
        let installed = Set(vm.vehicle.avionics.comNav.entries.map(\.code))
        return catalog.comNav.filter { doc in
            !doc.common && !(ComNavCode(rawValue: doc.code).map { installed.contains($0) } ?? false)
        }
    }

    private func wakeOptionLabel(_ w: WakeTurbulenceCategory) -> String {
        if let doc = catalog.wakeDoc(for: w) {
            return "\(w.rawValue) — \(doc.title)"
        }
        return w.rawValue
    }

    private func orderedTransponders() -> [TransponderCode] {
        let fromCatalog = catalog.transponder.compactMap { TransponderCode(rawValue: $0.code) }
        return fromCatalog.isEmpty ? TransponderCode.allCases : fromCatalog
    }

    private func transponderOptionLabel(_ c: TransponderCode) -> String {
        if let doc = catalog.transponderDoc(for: c) {
            return "\(c.rawValue) — \(doc.title)"
        }
        return c.rawValue
    }

    private func adsb1090OptionLabel(_ c: Adsb1090Code) -> String {
        if let doc = catalog.adsb1090Doc(for: c) {
            return "\(c.rawValue) — \(doc.title)"
        }
        return c.rawValue
    }

    private func adsbUatOptionLabel(_ c: AdsbUatCode) -> String {
        if let doc = catalog.adsbUatDoc(for: c) {
            return "\(c.rawValue) — \(doc.title)"
        }
        return c.rawValue
    }

    private func textBinding(_ get: @escaping () -> String, _ action: @escaping (String) -> VehicleEditorAction) -> Binding<String> {
        Binding(get: get, set: { dispatch(action($0)) })
    }

    private static func sanitizeAppearanceInput(_ raw: String) -> String {
        var out = ""
        out.reserveCapacity(min(raw.count, 40))
        for ch in raw.replacingOccurrences(of: "：", with: ":") {
            for scalar in String(ch).uppercased().unicodeScalars {
                let v = scalar.value
                let isUpperAscii = (v >= 65 && v <= 90)
                let isDigit = (v >= 48 && v <= 57)
                if isUpperAscii || isDigit || v == 32 || v == 58 {
                    out.unicodeScalars.append(scalar)
                }
            }
            if out.count >= 40 { break }
        }
        return out
    }

    private func dispatch(_ action: VehicleEditorAction) {
        guard let current = vm else { return }
        do {
            vm = try FplBridge.vehicleEditorReduce(current, action: action)
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}
