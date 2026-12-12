import AppIntents
import Foundation
import FlightDeckKit

/// Siri / Shortcuts intent: "Area brief November five one" -> normalizes spoken fix (`N51`),
/// uses the pilot's Default aircraft tail number, fetches Leidos briefing, and updates the EFB map + PDF panel.
struct AreaBriefingIntent: AppIntent {
    static let title: LocalizedStringResource = "Get Area Weather Briefing"
    static let description = IntentDescription(
        "Requests a Leidos 1800wxbrief area briefing for a spoken or coded airport/fix using your default aircraft."
    )
    static let openAppWhenRun: Bool = false

    @Parameter(
        title: "Airport or Fix",
        requestValueDialog: IntentDialog("Which airport or fix? For example, November five one.")
    )
    var locationSpoken: String

    @Parameter(title: "Radius (NM)")
    var radiusNm: Int?

    func perform() async throws -> some IntentResult & ProvidesDialog {
        let fix = AviationPhoneticParser.normalizeIdentifier(locationSpoken)
        guard !fix.isEmpty else {
            return .result(dialog: "Please say an airport or fix identifier, such as November five one.")
        }

        let fleetStore = AircraftFleetStore()
        let settingsStore = BriefingSettingsStore()
        let aircraft = fleetStore.defaultAircraft()
        let settings = settingsStore.loadSettings()

        do {
            let bundle = try await LeidosBriefingClient().fetchAreaBriefing(
                fixName: fix,
                radiusNm: radiusNm,
                aircraft: aircraft,
                settings: settings,
                authorizer: try settingsStore.makeAuthorizer(for: settings)
            )
            await MainActor.run {
                BriefingIntentCoordinator.shared.publish(bundle)
            }
            return .result(dialog: IntentDialog(stringLiteral: bundle.digest.spokenSummary))
        } catch {
            return .result(
                dialog: IntentDialog(
                    stringLiteral: "Unable to get Leidos briefing for \(fix): \(error.localizedDescription)"
                )
            )
        }
    }
}

/// Siri / Shortcuts intent for briefing the currently persisted active route in Sokoly EFB.
struct CurrentRouteBriefingIntent: AppIntent {
    static let title: LocalizedStringResource = "Get Current Route Briefing"
    static let description = IntentDescription(
        "Requests a Leidos 1800wxbrief route briefing for your active flight plan using your default aircraft."
    )
    static let openAppWhenRun: Bool = false

    func perform() async throws -> some IntentResult & ProvidesDialog {
        guard let route = RouteSnapshotStore().load() else {
            return .result(dialog: "No active route is saved yet. Open Sokoly EFB and set a departure and destination first.")
        }

        let fleetStore = AircraftFleetStore()
        let settingsStore = BriefingSettingsStore()
        let aircraft = fleetStore.defaultAircraft()
        let settings = settingsStore.loadSettings()

        let draft = CurrentRouteBriefingDraft(
            departure: route.departure,
            destination: route.destination,
            routeString: route.routeString,
            flightDurationIso: "PT1H00M",
            altitudeFt: aircraft.defaultCruiseAltitudeFt,
            speedKt: max(Int(aircraft.cruiseKtas.rounded()), 45),
            aircraftTailNumber: aircraft.tailNumber,
            aircraftType: aircraft.icaoType,
            flightRules: aircraft.defaultFlightRules
        )

        do {
            let bundle = try await LeidosBriefingClient().fetchRouteBriefing(
                draft: draft,
                settings: settings,
                authorizer: try settingsStore.makeAuthorizer(for: settings)
            )
            await MainActor.run {
                BriefingIntentCoordinator.shared.publish(bundle)
            }
            return .result(dialog: IntentDialog(stringLiteral: bundle.digest.spokenSummary))
        } catch {
            return .result(
                dialog: IntentDialog(
                    stringLiteral: "Unable to get route briefing for \(route.displayTitle): \(error.localizedDescription)"
                )
            )
        }
    }
}

/// Registers natural-language Siri App Shortcuts for Sokoly EFB briefings.
struct SokolyBriefingShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: AreaBriefingIntent(),
            phrases: [
                "Area brief in \(.applicationName)",
                "Get area weather briefing in \(.applicationName)",
            ],
            shortTitle: "Area Brief",
            systemImageName: "cloud.sun.rain.fill"
        )
        AppShortcut(
            intent: CurrentRouteBriefingIntent(),
            phrases: [
                "Get route briefing in \(.applicationName)",
                "Brief my flight plan in \(.applicationName)",
            ],
            shortTitle: "Route Brief",
            systemImageName: "doc.text.magnifyingglass"
        )
        AppShortcut(
            intent: ShowBriefingDeviceKeyIntent(),
            phrases: [
                "Show briefing device key in \(.applicationName)",
                "Copy device key in \(.applicationName)",
            ],
            shortTitle: "Device Key",
            systemImageName: "key.horizontal"
        )
        AppShortcut(
            intent: InstallBriefingCredentialIntent(),
            phrases: [
                "Install briefing credential in \(.applicationName)",
            ],
            shortTitle: "Install Credential",
            systemImageName: "checkmark.seal"
        )
        AppShortcut(
            intent: BriefingCredentialStatusIntent(),
            phrases: [
                "Briefing credential status in \(.applicationName)",
            ],
            shortTitle: "Credential Status",
            systemImageName: "person.badge.shield.checkmark"
        )
    }
}
