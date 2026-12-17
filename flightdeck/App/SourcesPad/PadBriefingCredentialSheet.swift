import FlightDeckAuth
import FlightDeckKit
import SwiftUI
import UIKit

/// Briefing credential page (sokoly-cloud design-aerocred-client §7.1):
/// 1. "Request credential" writes `<label>.fdreq` (this iPad's public key + a label) and opens the
///    share sheet to AirDrop it to the operator.
/// 2. The operator runs `flightdeck-issuer issue --request <file> --out <label>.fdcred` and sends
///    the file back; opening it installs it (`FlightDeckPadApp.handleIncomingUrl`). Pasting the
///    credential text here works too.
struct PadBriefingCredentialSheet: View {
    var controller: FlightDeckController? = nil
    @Environment(\.dismiss) private var dismiss
    @State private var label: String = UIDevice.current.name
    @State private var status: CredentialInfo? = DeviceCredentialManager().status()
    @State private var shareItem: ShareFile?
    @State private var message: String?
    @State private var isError = false
    @State private var pasted = ""
    @State private var isPilotSheetPresented = false
    @State private var isVehicleSheetPresented = false
    private let store = BriefingSettingsStore()

    var body: some View {
        NavigationStack {
            Form {
                if let oidcSettings = store.oidcSettings(), let oidc = store.oidcSession {
                    PadOidcAccountSection(
                        settings: oidcSettings,
                        oidc: oidc,
                        showsDeviceCredentialNote: store.deviceCredentialsEnabled,
                        onSignInSuccess: { dismiss() }
                    )
                } else {
                    Section("Account") {
                        Label("OIDC Sign-In Not Configured", systemImage: "person.crop.circle.badge.exclamationmark")
                            .foregroundStyle(.secondary)
                        Text("Set FLIGHTDECK_OIDC_ISSUER in Local.xcconfig to enable Passkey / OIDC sign-in for ICAO flight plan filing.")
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                }
                if store.deviceCredentialsEnabled {
                    deviceCredentialSections
                }
                if let controller {
                    pilotAndAircraftHubSections(controller: controller)
                }
            }
            .navigationTitle(store.deviceCredentialsEnabled ? "Briefing credential" : "Account")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .sheet(item: $shareItem) { item in
                ShareSheet(url: item.url)
            }
            .onReceive(NotificationCenter.default.publisher(for: .briefingCredentialInstalled)) { _ in
                refresh()
            }
            .onReceive(NotificationCenter.default.publisher(for: .oidcSessionDidChange)) { _ in
                controller?.reloadUserFilingStore()
            }
            .sheet(isPresented: $isPilotSheetPresented) {
                if let controller {
                    PadPilotProfileSheet(controller: controller)
                        .presentationDetents([.large])
                        .presentationDragIndicator(.visible)
                }
            }
            .sheet(isPresented: $isVehicleSheetPresented) {
                if let controller {
                    PadVehicleEditorSheet(controller: controller)
                        .presentationDetents([.large])
                        .presentationDragIndicator(.visible)
                }
            }
        }
    }

    @ViewBuilder
    private func pilotAndAircraftHubSections(controller: FlightDeckController) -> some View {
        let pic = controller.pilotProfile.contact
        let picConfigured = !pic.fullName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && !pic.phone.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        Section("Pilot in Command (Item 19)") {
            Button {
                isPilotSheetPresented = true
            } label: {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(pic.fullName.isEmpty ? "Pilot Profile" : pic.fullName)
                            .foregroundStyle(.primary)
                        if picConfigured {
                            let base = pic.homeBase.isEmpty ? "" : " · \(pic.homeBase)"
                            Text("\(pic.phone)\(base)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        } else {
                            Text("Not set — required for ICAO flight plan filing")
                                .font(.caption)
                                .foregroundStyle(.orange)
                        }
                    }
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.tertiary)
                }
            }
            .buttonStyle(.plain)
        }

        let activeAircraft = controller.selectedUserVehicle
        Section("My Aircraft") {
            Button {
                isVehicleSheetPresented = true
            } label: {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("\(activeAircraft.identity.registration) · \(activeAircraft.identity.aircraftType.displayCode)")
                            .font(.body.monospaced().bold())
                            .foregroundStyle(.primary)
                        let subtitle = activeAircraft.displayName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                            ? "\(controller.userVehicles.count) saved"
                            : "\(activeAircraft.displayName) · \(controller.userVehicles.count) saved"
                        Text(subtitle)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.tertiary)
                }
            }
            .buttonStyle(.plain)
        }
    }

    /// The aerocred device-credential flow (request file, install, remove); hidden when passkey
    /// sign-in is the only way in.
    @ViewBuilder
    private var deviceCredentialSections: some View {
        Section("Status") {
            statusRow
        }

        Section {
            TextField("Label", text: $label)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button {
                requestCredential()
            } label: {
                Label("Request credential", systemImage: "square.and.arrow.up")
            }
        } header: {
            Text("1 · Request")
        } footer: {
            Text("Creates a request file with this iPad's public key and the label, then opens the share sheet. AirDrop it to the operator. Nothing secret is in it.")
        }

        Section {
            TextField("Paste credential", text: $pasted, axis: .vertical)
                .lineLimit(2...4)
                .font(.system(.footnote, design: .monospaced))
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button {
                install(pasted)
            } label: {
                Label("Install pasted credential", systemImage: "checkmark.seal")
            }
            .disabled(pasted.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } header: {
            Text("2 · Install")
        } footer: {
            Text("Usually you just open the .fdcred file the operator sends back; it installs here. Pasting is the fallback.")
        }

        if let message {
            Section {
                Text(message)
                    .foregroundStyle(isError ? PadTheme.warning : PadTheme.active)
            }
        }

        if status != nil {
            Section {
                Button(role: .destructive) {
                    DeviceCredentialManager().removeCredential()
                    refresh()
                    show("Credential removed from this iPad.", error: false)
                } label: {
                    Label("Remove credential", systemImage: "trash")
                }
            }
        }
    }

    @ViewBuilder
    private var statusRow: some View {
        if let status {
            let until = status.expiresAt.map { $0.formatted(date: .abbreviated, time: .omitted) } ?? "no expiry"
            let expired = status.expiresAt.map { $0 <= Date() } ?? false
            let bound = status.boundToDevice == true
            Label {
                VStack(alignment: .leading, spacing: 2) {
                    Text(expired ? "Expired \(until)" : "Valid until \(until)")
                    Text(bound ? "Bound to this iPad" : "Not bound to this iPad's key")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            } icon: {
                Image(systemName: expired || !bound ? "exclamationmark.triangle.fill" : "checkmark.seal.fill")
                    .foregroundStyle(expired || !bound ? PadTheme.warning : PadTheme.active)
            }
            if let exp = status.expiresAt, !expired, exp.timeIntervalSinceNow < 7 * 86_400 {
                Text("Expires within 7 days: request a new one.")
                    .font(.footnote)
                    .foregroundStyle(PadTheme.caution)
            }
        } else {
            Label("No credential on this iPad", systemImage: "xmark.seal")
                .foregroundStyle(.secondary)
        }
    }

    private func requestCredential() {
        do {
            let request = try DeviceCredentialManager().makeRequest(label: label)
            let url = FileManager.default.temporaryDirectory.appendingPathComponent(request.fileName)
            try request.fileData().write(to: url, options: .atomic)
            shareItem = ShareFile(url: url)
            show("Request file created. Send it to the operator.", error: false)
        } catch {
            show("Could not create the request: \(error.localizedDescription)", error: true)
        }
    }

    private func install(_ text: String) {
        do {
            let info = try DeviceCredentialManager().install(text)
            pasted = ""
            refresh()
            let until = info.expiresAt.map { $0.formatted(date: .abbreviated, time: .omitted) } ?? "no expiry"
            show("Credential installed, valid until \(until).", error: false)
        } catch {
            show(error.localizedDescription, error: true)
        }
    }

    private func refresh() {
        status = DeviceCredentialManager().status()
    }

    private func show(_ text: String, error: Bool) {
        message = text
        isError = error
    }
}

extension Notification.Name {
    /// Posted after a `.fdcred` file was installed from outside the credential page.
    static let briefingCredentialInstalled = Notification.Name("briefingCredentialInstalled")
    /// Opens the credential page (launch flag `--open-credential`, for device checks).
    static let openBriefingCredentialPage = Notification.Name("openBriefingCredentialPage")
    /// Opens the briefing panel (launch flag `--open-briefing-panel`, for device checks).
    static let openBriefingPanel = Notification.Name("openBriefingPanel")
    /// Selects the panel's first listed item (launch flag `--select-first-briefing-item`).
    static let selectFirstBriefingItem = Notification.Name("selectFirstBriefingItem")
    /// Opens the briefing PDF at the first listed item (launch flag `--open-briefing-pdf`).
    static let openBriefingPdfFirstItem = Notification.Name("openBriefingPdfFirstItem")
    /// Taps the first SVS briefing badge (launch flag `--tap-first-svs-badge`).
    static let tapFirstSvsBriefingBadge = Notification.Name("tapFirstSvsBriefingBadge")
}

private struct ShareFile: Identifiable {
    let url: URL
    var id: URL { url }
}

private struct ShareSheet: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context _: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }

    func updateUIViewController(_: UIActivityViewController, context _: Context) {}
}
