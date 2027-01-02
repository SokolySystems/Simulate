import Foundation

/// Whether the simulator on the panel link takes flight plans from this device.
public enum SimulatorPairing: Equatable, Sendable {
    /// No simulator is connected, it asks for no code, or it has not said yet.
    case notAsked
    /// It shows a code that has to be given to it, and says why the last one was not taken.
    case needsCode(SimulatorCodeProblem?)
    /// A code is on its way to it.
    case givingCode
    /// It takes flight plans from this device until it ends.
    case paired
}

/// Why a code was not taken.
public enum SimulatorCodeProblem: Equatable, Sendable {
    case wrongCode
    case tooManyWrongCodes
    case noAnswer
}

/// Asks a simulator whether this device is paired, and gives it the code.
struct SimulatorPairingClient: Sendable {
    typealias Http = @Sendable (URLRequest) async throws -> (Data, URLResponse)

    var http: Http = { request in try await Self.session.data(for: request) }

    private static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 5
        configuration.waitsForConnectivity = false
        return URLSession(configuration: configuration)
    }()

    private struct Answer: Decodable {
        let paired: Bool
    }

    /// Whether `simulator` has paired this device, or nil if it did not answer. One that has not
    /// shows its code when it is asked this.
    func isPaired(with simulator: DiscoveredSimulatorPanel) async -> Bool? {
        guard let request = Self.request(to: simulator),
              let (data, response) = try? await http(request),
              (response as? HTTPURLResponse)?.statusCode == 200 else {
            return nil
        }
        return (try? JSONDecoder().decode(Answer.self, from: data))?.paired
    }

    /// Gives `code` to `simulator`. Returns nil once it has paired this device.
    func give(_ code: String, to simulator: DiscoveredSimulatorPanel) async -> SimulatorCodeProblem? {
        guard var request = Self.request(to: simulator) else { return .noAnswer }
        request.httpMethod = "POST"
        request.setValue(code, forHTTPHeaderField: "X-Pairing-Code")
        guard let (_, response) = try? await http(request) else { return .noAnswer }
        return switch (response as? HTTPURLResponse)?.statusCode {
        case 200: nil
        case 401, 403: .wrongCode
        case 429: .tooManyWrongCodes
        default: .noAnswer
        }
    }

    static func request(to simulator: DiscoveredSimulatorPanel) -> URLRequest? {
        guard simulator.pairingPort > 0 else { return nil }
        var parts = URLComponents()
        parts.scheme = "http"
        parts.host = simulator.address.contains(":") ? "[\(simulator.address)]" : simulator.address
        parts.port = Int(simulator.pairingPort)
        parts.path = "/api/pair"
        return parts.url.map { URLRequest(url: $0, cachePolicy: .reloadIgnoringLocalCacheData) }
    }
}

extension FlightDeckController {
    /// Whether a route sent now would be refused because the simulator still waits for its code.
    public var isSimulatorWaitingForCode: Bool {
        guard isConnextConnected, !isGarminAccessoryConnected else { return false }
        return switch simulatorPairing {
        case .needsCode, .givingCode: true
        case .notAsked, .paired: false
        }
    }

    /// Whether `text` can be a code at all: six figures.
    public static func isSimulatorCode(_ text: String) -> Bool {
        let code = text.trimmingCharacters(in: .whitespaces)
        return code.count == 6 && code.allSatisfy { $0.isASCII && $0.isNumber }
    }

    /// Gives the connected simulator the code that it shows.
    public func pairWithSimulator(code: String) async {
        guard let simulator = simulatorOnPanelLink else {
            simulatorPairing = .needsCode(.noAnswer)
            return
        }
        simulatorPairing = .givingCode
        let problem = await simulatorPairingClient.give(code.trimmingCharacters(in: .whitespaces), to: simulator)
        // The link may have gone to another simulator while this one answered.
        guard simulatorPairingLink == simulator.id, simulatorPairing == .givingCode else { return }
        simulatorPairing = problem.map { .needsCode($0) } ?? .paired
    }

    /// Asks a simulator that has just been connected whether it has paired this device.
    func followSimulatorPairing() {
        let link = isConnextConnected ? "\(connextHost):\(connextPort)" : nil
        if link != simulatorPairingLink {
            simulatorPairingTask?.cancel()
            simulatorPairingTask = nil
            simulatorPairingLink = link
            if simulatorPairing != .notAsked { simulatorPairing = .notAsked }
        }
        guard simulatorPairing == .notAsked, simulatorPairingTask == nil,
              let simulator = simulatorOnPanelLink else {
            return
        }
        let client = simulatorPairingClient
        simulatorPairingTask = Task { @MainActor [weak self] in
            let isPaired = await client.isPaired(with: simulator)
            guard let self, !Task.isCancelled else { return }
            self.simulatorPairingTask = nil
            if let isPaired, self.simulatorPairing == .notAsked {
                self.simulatorPairing = isPaired ? .paired : .needsCode(nil)
            }
        }
    }

    /// The simulator at the other end of the panel link, if it asks for a code.
    private var simulatorOnPanelLink: DiscoveredSimulatorPanel? {
        guard isConnextConnected else { return nil }
        return discoveredSimulators.first {
            $0.pairingPort > 0 && $0.address == connextHost && $0.connextPort == connextPort
        }
    }
}
