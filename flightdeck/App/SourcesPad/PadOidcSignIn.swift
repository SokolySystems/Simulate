import AuthenticationServices
import AuthgateKit
import FlightDeckAuth
import FlightDeckKit
import SwiftUI
import UIKit

/// "Account" section on the briefing credential page: sign in / out with the identity service.
struct PadOidcAccountSection: View {
    let settings: OidcSettings
    let oidc: OidcSession
    var showsDeviceCredentialNote = true
    var onSignInSuccess: (() -> Void)? = nil
    @State private var signedIn: Bool
    @State private var identityLabel: String?
    @State private var emailUnverified: Bool
    @State private var working = false
    @State private var message: String?
    @State private var signIn = AuthgateWebSignIn()

    init(
        settings: OidcSettings,
        oidc: OidcSession,
        showsDeviceCredentialNote: Bool = true,
        onSignInSuccess: (() -> Void)? = nil
    ) {
        self.settings = settings
        self.oidc = oidc
        self.showsDeviceCredentialNote = showsDeviceCredentialNote
        self.onSignInSuccess = onSignInSuccess
        _signedIn = State(initialValue: oidc.isSignedIn)
        let cached = OidcAccountIdentityStore().load(for: settings)
        _identityLabel = State(initialValue: cached?.displayLabel)
        _emailUnverified = State(initialValue: cached != nil && cached?.email == nil)
    }

    var body: some View {
        Section {
            HStack {
                Image(systemName: signedIn ? "person.crop.circle.badge.checkmark" : "person.crop.circle")
                    .foregroundStyle(signedIn ? .green : .secondary)
                VStack(alignment: .leading, spacing: 2) {
                    Text(signedIn ? "Signed in" : "Not signed in")
                    if signedIn, let identityLabel, !identityLabel.isEmpty {
                        Text(identityLabel)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    if signedIn, emailUnverified {
                        Text("Email not verified — verify your email before filing flight plans.")
                            .font(.caption2)
                            .foregroundStyle(.orange)
                    }
                }
                Spacer()
                if working { ProgressView() }
            }
            if signedIn {
                Button("Sign out", role: .destructive) {
                    Task {
                        await OidcAccountIdentityStore.signOutAndClearIdentity(session: oidc, settings: settings)
                        signedIn = false
                        identityLabel = nil
                        emailUnverified = false
                        NotificationCenter.default.post(name: .oidcSessionDidChange, object: nil)
                    }
                }
            } else {
                Button {
                    Task {
                        working = true
                        defer { working = false }
                        do {
                            try await signIn.signIn(
                                settings: settings,
                                into: oidc,
                                prefersEphemeralWebBrowserSession: true,
                                prompt: "login",
                                extraQueryItems: Self.extraAuthorizeItems(for: settings),
                                preferNativePasskey: true
                            )
                            let claims = try? await OidcAccountIdentityStore.refreshAndCacheIdentity(
                                session: oidc,
                                settings: settings
                            )
                            signedIn = oidc.isSignedIn
                            identityLabel = claims?.displayLabel
                            emailUnverified = (claims != nil && claims?.email == nil)
                            message = nil
                            NotificationCenter.default.post(name: .oidcSessionDidChange, object: nil)
                            if signedIn {
                                onSignInSuccess?()
                            }
                        } catch let e as ASAuthorizationError where e.code == .canceled {
                            message = nil
                        } catch let e as ASWebAuthenticationSessionError where e.code == .canceledLogin {
                            message = nil
                        } catch {
                            message = error.localizedDescription
                        }
                    }
                } label: {
                    Label("Sign in with passkey", systemImage: "person.badge.key")
                }
            }
            if let message {
                Text(message).font(.footnote).foregroundStyle(.red)
            }
        } header: {
            Text("Account")
        } footer: {
            Text(showsDeviceCredentialNote
                ? "Briefings and flight plan filing use your OIDC account once you sign in. The device credential below only covers legacy briefings."
                : "Briefings and flight plan filing use your account. Sign in with the passkey saved in your iCloud Keychain.")
        }
        // The session can end on its own (refresh token expired or revoked): re-read it.
        .onAppear {
            signedIn = oidc.isSignedIn
            let cached = OidcAccountIdentityStore().load(for: settings)
            identityLabel = cached?.displayLabel
            emailUnverified = (cached != nil && cached?.email == nil)
        }
        .onReceive(NotificationCenter.default.publisher(for: .briefingSignInRequired)) { _ in
            syncDisplayedState()
        }
        .onReceive(NotificationCenter.default.publisher(for: .oidcSessionDidChange)) { _ in
            syncDisplayedState()
        }
    }

    private func syncDisplayedState() {
        signedIn = oidc.isSignedIn
        let cached = OidcAccountIdentityStore().load(for: settings)
        identityLabel = cached?.displayLabel
        emailUnverified = (cached != nil && cached?.email == nil)
    }

    private static func extraAuthorizeItems(for settings: OidcSettings) -> [URLQueryItem] {
        if settings.issuer.host?.lowercased().hasSuffix("sokoly.systems") == true {
            return [URLQueryItem(name: "passkey", value: "auto")]
        }
        return []
    }
}
