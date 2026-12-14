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
    @State private var signedIn: Bool
    @State private var working = false
    @State private var message: String?
    @State private var signIn = AuthgateWebSignIn()

    init(settings: OidcSettings, oidc: OidcSession) {
        self.settings = settings
        self.oidc = oidc
        _signedIn = State(initialValue: oidc.isSignedIn)
    }

    var body: some View {
        Section {
            HStack {
                Image(systemName: signedIn ? "person.crop.circle.badge.checkmark" : "person.crop.circle")
                    .foregroundStyle(signedIn ? .green : .secondary)
                Text(signedIn ? "Signed in" : "Not signed in")
                Spacer()
                if working { ProgressView() }
            }
            if signedIn {
                Button("Sign out", role: .destructive) {
                    Task { await oidc.signOut(); signedIn = false }
                }
            } else {
                Button {
                    Task {
                        working = true
                        defer { working = false }
                        do {
                            try await signIn.signIn(settings: settings, into: oidc)
                            signedIn = oidc.isSignedIn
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
            Text("Sign in with your passkey. Your passkey works across both the web and the iPad app with no manual credentials.")
        }
    }
}
