import AuthenticationServices
import AuthgateKit
import FlightDeckAuth
import FlightDeckKit
import SwiftUI

/// Account hub presenting OIDC/Passkey sign-in, automatic end-to-end encrypted cloud sync status,
/// pilot profile (Item 19), and aircraft fleet management with zero manual key management UI.
struct PadBriefingCredentialSheet: View {
    var controller: FlightDeckController? = nil
    @Environment(\.dismiss) private var dismiss
    @State private var activeSheet: ActiveSheet?
    @State private var isUnlockingSync = false
    @State private var syncUnlockError: String?
    @State private var unlockCoordinator = PadPasskeyAuthCoordinator()
    private let store = BriefingSettingsStore()

    private enum ActiveSheet: Identifiable {
        case pilot
        case vehicle
        case passkeyOnboarding(OidcSettings, String?, OidcSession, startInCreateAccount: Bool)

        var id: String {
            switch self {
            case .pilot:
                return "pilot"
            case .vehicle:
                return "vehicle"
            case let .passkeyOnboarding(_, _, _, startInCreate):
                return "passkeyOnboarding:\(startInCreate)"
            }
        }
    }

    var body: some View {
        NavigationStack {
            Form {
                #if FLIGHTDECK_STAGING
                Section {
                    PadStagingEnvironmentBanner(subtitle: "Staging Auth & Cloud Sync")
                        .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
                        .listRowBackground(Color.clear)
                }
                #endif
                if let oidcSettings = store.oidcSettings(), let oidc = store.oidcSession {
                    PadOidcAccountSection(
                        settings: oidcSettings,
                        relyingPartyId: store.oidcRelyingPartyId(),
                        oidc: oidc,
                        onOpenCreateAccount: {
                            activeSheet = .passkeyOnboarding(
                                oidcSettings,
                                store.oidcRelyingPartyId(),
                                oidc,
                                startInCreateAccount: true
                            )
                        },
                        onSignedOut: {
                            activeSheet = .passkeyOnboarding(
                                oidcSettings,
                                store.oidcRelyingPartyId(),
                                oidc,
                                startInCreateAccount: false
                            )
                        },
                        onSignInSuccess: { dismiss() }
                    )
                } else {
                    Section("Account") {
                        Label("OIDC Sign-In Not Configured", systemImage: "person.crop.circle.badge.exclamationmark")
                            .foregroundStyle(.secondary)
                        Text("Set FLIGHTDECK_OIDC_ISSUER in Local.xcconfig to enable Passkey / OIDC sign-in for briefings, flight plans, and cloud sync.")
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                }
                if let controller {
                    cloudSyncSection(controller: controller)
                    pilotAndAircraftHubSections(controller: controller)
                }
            }
            .navigationTitle("Account")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .sheet(item: $activeSheet) { sheet in
                switch sheet {
                case .pilot:
                    if let controller {
                        PadPilotProfileSheet(controller: controller)
                            .presentationDetents([.large])
                            .presentationDragIndicator(.visible)
                    }
                case .vehicle:
                    if let controller {
                        PadVehicleEditorSheet(controller: controller)
                            .presentationDetents([.large])
                            .presentationDragIndicator(.visible)
                    }
                case let .passkeyOnboarding(oidcSettings, rpId, oidc, startInCreateAccount):
                    PadPasskeyOnboardingSheet(
                        settings: oidcSettings,
                        relyingPartyId: rpId,
                        oidc: oidc,
                        startInCreateAccount: startInCreateAccount,
                        onSignedIn: {
                            dismiss()
                        }
                    )
                    .presentationDetents([.large])
                    .presentationDragIndicator(.visible)
                }
            }
        }
    }

    @ViewBuilder
    private func cloudSyncSection(controller: FlightDeckController) -> some View {
        Section {
            HStack(spacing: 10) {
                syncStatusIcon(for: controller.docSyncUiState)
                VStack(alignment: .leading, spacing: 2) {
                    Text("End-to-End Encrypted")
                        .foregroundStyle(.primary)
                    Text(syncStatusText(for: controller.docSyncUiState))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                if controller.docSyncUiState == .syncing || isUnlockingSync {
                    ProgressView()
                }
            }
            if controller.docSyncUiState == .needsPasskeyUnlock,
               let oidcSettings = store.oidcSettings(),
               let oidc = store.oidcSession {
                Button {
                    triggerPasskeyUnlock(
                        controller: controller,
                        settings: oidcSettings,
                        relyingPartyId: store.oidcRelyingPartyId(),
                        oidc: oidc
                    )
                } label: {
                    Label("Unlock Sync with Passkey", systemImage: "person.badge.key.fill")
                }
                .disabled(isUnlockingSync)
            }
            if let syncUnlockError, !syncUnlockError.isEmpty {
                Text(syncUnlockError)
                    .font(.footnote)
                    .foregroundStyle(.red)
            }
        } header: {
            Text("Cloud Sync")
        } footer: {
            Text("Pilot profile, aircraft, and flight plan drafts sync automatically across your devices with end-to-end encryption.")
        }
    }

    @ViewBuilder
    private func syncStatusIcon(for state: DocSyncUiState) -> some View {
        switch state {
        case .synced:
            Image(systemName: "checkmark.icloud.fill")
                .foregroundStyle(.green)
        case .syncing:
            Image(systemName: "arrow.triangle.2.circlepath.icloud")
                .foregroundStyle(.blue)
        case .offline:
            Image(systemName: "icloud.slash")
                .foregroundStyle(.orange)
        case .needsPasskeyUnlock:
            Image(systemName: "lock.icloud.fill")
                .foregroundStyle(.orange)
        case .signedOut:
            Image(systemName: "icloud")
                .foregroundStyle(.secondary)
        }
    }

    private func syncStatusText(for state: DocSyncUiState) -> String {
        switch state {
        case let .synced(date):
            return "Up to date · \(date.formatted(date: .omitted, time: .shortened))"
        case .syncing:
            return "Syncing…"
        case .offline:
            return "Offline — pending changes will sync when connected"
        case .needsPasskeyUnlock:
            return "Passkey confirmation required to unlock sync on this device"
        case .signedOut:
            return "Sign in to sync across devices"
        }
    }

    private func triggerPasskeyUnlock(
        controller: FlightDeckController,
        settings: OidcSettings,
        relyingPartyId: String?,
        oidc: OidcSession
    ) {
        Task {
            isUnlockingSync = true
            syncUnlockError = nil
            defer { isUnlockingSync = false }
            do {
                try await unlockCoordinator.unlockSyncWithPasskey(
                    settings: settings,
                    relyingPartyId: relyingPartyId,
                    into: oidc
                )
                await controller.runDocSyncCycle(online: true)
            } catch let e as ASAuthorizationError where e.code == .canceled {
                syncUnlockError = nil
            } catch {
                syncUnlockError = error.localizedDescription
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
                activeSheet = .pilot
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

        Section("My Aircraft") {
            Button {
                activeSheet = .vehicle
            } label: {
                HStack {
                    if controller.userVehicles.isEmpty {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Add Aircraft")
                                .foregroundStyle(.primary)
                            Text("No aircraft saved — tap to add")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    } else {
                        let activeAircraft = controller.selectedUserVehicle
                        VStack(alignment: .leading, spacing: 2) {
                            let typeSuffix = activeAircraft.identity.aircraftType.displayCode.isEmpty
                                ? ""
                                : " · \(activeAircraft.identity.aircraftType.displayCode)"
                            Text("\(activeAircraft.identity.registration)\(typeSuffix)")
                                .font(.body.monospaced().bold())
                                .foregroundStyle(.primary)
                            let subtitle = activeAircraft.displayName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                                ? "\(controller.userVehicles.count) saved"
                                : "\(activeAircraft.displayName) · \(controller.userVehicles.count) saved"
                            Text(subtitle)
                                .font(.caption)
                                .foregroundStyle(.secondary)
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
    }
}

extension Notification.Name {
    /// Opens the account page (launch flag `--open-credential`, for device checks).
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
