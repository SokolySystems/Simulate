import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Build Environment & Staging/Production Gate")
struct BuildEnvironmentGateTests {
    @Test("resolveEnvironment is a fail-closed AND across Rust, plist, and bundle ID")
    func resolveEnvironmentFailClosed() {
        #expect(FlightDeckBuildGate.resolveEnvironment(bundle: nil, rustIsStaging: false) == .production)
        #expect(FlightDeckBuildGate.resolveEnvironment(bundle: nil, rustIsStaging: true) == .production)
    }

    @Test("Production rejects staging hosts, test labels, plaintext HTTP, and loopback")
    func productionRejectsUnsafeEndpoints() {
        #expect(throws: Never.self) {
            try FlightDeckBuildGate.validateRelayURL(URL(string: "https://api.sokoly.systems")!, for: .production)
            try FlightDeckBuildGate.validateOidcIssuer(URL(string: "https://auth.sokoly.systems/auth/v1/")!, for: .production)
            try FlightDeckBuildGate.validateRelyingPartyId("sokoly.systems", for: .production)
        }

        for bad in [
            "https://api-test.sokoly.systems",
            "https://auth-staging.sokoly.systems/auth/v1/",
            "https://ffspelabs.leidos.com/ws",
            "https://api-staging.cgifederal-aim.com/nmsapi",
            "https://staging.sokoly.systems",
            "https://nms.example.test",
        ] {
            let url = URL(string: bad)!
            #expect(throws: EnvironmentPolicyViolation.self) {
                try FlightDeckBuildGate.validateRelayURL(url, for: .production)
            }
            #expect(throws: EnvironmentPolicyViolation.self) {
                try FlightDeckBuildGate.validateOidcIssuer(url, for: .production)
            }
        }

        #expect(throws: EnvironmentPolicyViolation.insecureScheme("http://api.sokoly.systems")) {
            try FlightDeckBuildGate.validateRelayURL(URL(string: "http://api.sokoly.systems")!, for: .production)
        }
        #expect(throws: EnvironmentPolicyViolation.loopbackOrLocalHost("localhost")) {
            try FlightDeckBuildGate.validateRelayURL(URL(string: "https://localhost:8443")!, for: .production)
        }
        #expect(throws: EnvironmentPolicyViolation.stagingHostInProduction("auth-staging.sokoly.systems")) {
            try FlightDeckBuildGate.validateRelyingPartyId("auth-staging.sokoly.systems", for: .production)
        }
    }

    @Test("Staging permits staging HTTPS and loopback HTTP, rejects non-loopback HTTP")
    func stagingPolicy() {
        #expect(throws: Never.self) {
            try FlightDeckBuildGate.validateRelayURL(URL(string: "https://api-test.sokoly.systems")!, for: .staging)
            try FlightDeckBuildGate.validateRelayURL(URL(string: "http://127.0.0.1:8404")!, for: .staging)
        }
        #expect(throws: EnvironmentPolicyViolation.insecureScheme("http://api-test.sokoly.systems")) {
            try FlightDeckBuildGate.validateRelayURL(URL(string: "http://api-test.sokoly.systems")!, for: .staging)
        }
    }

    @Test("Production drops poisoned UserDefaults staging URL and disables device credentials")
    func poisonedUserDefaultsAndDeviceCredentials() throws {
        let suiteName = "sokoly.efb.gate-test.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let key = "briefingSettings"
        let poisoned = BriefingRelaySettings(baseURLString: "https://api-test.sokoly.systems")
        defaults.set(try JSONEncoder().encode(poisoned), forKey: key)

        let prodStore = BriefingSettingsStore(
            defaults: defaults,
            settingsKey: key,
            useKeychain: false,
            bundle: nil,
            environment: .production
        )
        #expect(prodStore.loadSettings().baseURLString.isEmpty)
        #expect(prodStore.oidcSettings() == nil)
        #expect(prodStore.oidcRelyingPartyId() == nil)
    }

    @Test("Production briefing and NMS clients refuse staging URLs before sending HTTP")
    func clientsRefuseStagingInProduction() async {
        let stagingSettings = BriefingRelaySettings(baseURLString: "https://api-test.sokoly.systems")
        let leidos = LeidosBriefingClient(environment: .production)
        let nms = NmsNotamClient(environment: .production)

        await #expect(throws: BriefingClientError.invalidRelayURL("https://api-test.sokoly.systems")) {
            _ = try await leidos.checkHealth(settings: stagingSettings)
        }
        await #expect(throws: NmsClientError.invalidRelayURL("https://api-test.sokoly.systems")) {
            _ = try await nms.checkHealth(settings: stagingSettings)
        }
    }
}
