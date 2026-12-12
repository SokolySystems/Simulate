import AppIntents
import FlightDeckKit
import UIKit

// Device registration for briefings, through Shortcuts (the iPad app has no
// briefing settings screen yet):
//   1. "Show Briefing Device Key"  -> copies this device's public key; send it to the operator.
//   2. "Install Briefing Credential" with the credential the operator sends back.
//   3. "Briefing Credential Status" to check.

/// Copies this device's public key (JWK) to the clipboard and shows it.
struct ShowBriefingDeviceKeyIntent: AppIntent {
    static let title: LocalizedStringResource = "Show Briefing Device Key"
    static let description = IntentDescription(
        "Copies this iPad's briefing device key (a public key) so the operator can issue a credential for it."
    )
    static let openAppWhenRun: Bool = false

    func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        let jwk = try DeviceCredentialManager().deviceKeyJwk()
        await MainActor.run { UIPasteboard.general.string = jwk }
        return .result(value: jwk, dialog: "Device key copied. Send it to the operator; it is a public key.")
    }
}

/// Stores the credential the operator issued for this device after checking it.
struct InstallBriefingCredentialIntent: AppIntent {
    static let title: LocalizedStringResource = "Install Briefing Credential"
    static let description = IntentDescription(
        "Checks that a briefing credential belongs to this iPad and stores it in the Keychain."
    )
    static let openAppWhenRun: Bool = false

    @Parameter(title: "Credential", requestValueDialog: IntentDialog("Paste the credential from the operator."))
    var credential: String

    func perform() async throws -> some IntentResult & ProvidesDialog {
        let info = try DeviceCredentialManager().install(credential)
        let until = info.expiresAt.map { $0.formatted(date: .abbreviated, time: .omitted) } ?? "no expiry"
        return .result(dialog: IntentDialog(stringLiteral: "Credential installed (issuer \(info.issuer), valid until \(until))."))
    }
}

/// Reports whether a credential is installed and until when it is valid.
struct BriefingCredentialStatusIntent: AppIntent {
    static let title: LocalizedStringResource = "Briefing Credential Status"
    static let openAppWhenRun: Bool = false

    func perform() async throws -> some IntentResult & ProvidesDialog {
        guard let info = DeviceCredentialManager().status() else {
            return .result(dialog: "No briefing credential on this iPad. Run Show Briefing Device Key first.")
        }
        let until = info.expiresAt.map { $0.formatted(date: .abbreviated, time: .omitted) } ?? "no expiry"
        let bound = info.boundToDevice == true ? "bound to this iPad" : "NOT bound to this iPad's key"
        return .result(dialog: IntentDialog(stringLiteral: "Credential from \(info.issuer), valid until \(until), \(bound)."))
    }
}
