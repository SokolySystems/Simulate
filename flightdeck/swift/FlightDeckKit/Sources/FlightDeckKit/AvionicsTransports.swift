import Darwin
import Foundation
import Network
#if os(iOS)
@preconcurrency import ExternalAccessory
#endif

/// TCP client connecting to an `avionics-link` Connext bridge or cockpit Wi-Fi relay.
public final class ConnextTcpClient: @unchecked Sendable {
    private let queue = DispatchQueue(label: "sim.flightdeck.connext.tcp", qos: .userInteractive)
    private let stateLock = NSLock()
    private var connection: NWConnection?
    private var activeHost: String?
    private var activePort: UInt16 = 0
    private var isConnectingOrReady: Bool = false
    private let onStateChange: @Sendable (Bool, String) -> Void
    private let onResetSession: @Sendable () -> Void
    private let onBytes: @Sendable (Data) -> Void

    public init(
        onStateChange: @escaping @Sendable (Bool, String) -> Void,
        onResetSession: @escaping @Sendable () -> Void = {},
        onBytes: @escaping @Sendable (Data) -> Void
    ) {
        self.onStateChange = onStateChange
        self.onResetSession = onResetSession
        self.onBytes = onBytes
    }

    public func connect(host: String, port: UInt16) {
        let alreadyActive = stateLock.withLock {
            isConnectingOrReady && activeHost == host && activePort == port && connection != nil
        }
        if alreadyActive { return }

        let oldConn: NWConnection? = stateLock.withLock {
            let prev = connection
            connection = nil
            activeHost = nil
            activePort = 0
            isConnectingOrReady = false
            return prev
        }
        oldConn?.stateUpdateHandler = nil
        oldConn?.cancel()

        onResetSession()
        guard let nwPort = NWEndpoint.Port(rawValue: port) else {
            onStateChange(false, "Invalid TCP port \(port)")
            return
        }
        let tcpOptions = NWProtocolTCP.Options()
        tcpOptions.noDelay = true
        tcpOptions.enableKeepalive = true
        tcpOptions.keepaliveIdle = 5
        let params = NWParameters(tls: nil, tcp: tcpOptions)
        params.serviceClass = .interactiveVideo
        let conn = NWConnection(host: NWEndpoint.Host(host), port: nwPort, using: params)
        stateLock.withLock {
            self.connection = conn
            self.activeHost = host
            self.activePort = port
            self.isConnectingOrReady = true
        }
        conn.stateUpdateHandler = { [weak self, weak conn] state in
            guard let self, let conn else { return }
            let isCurrent = self.stateLock.withLock { self.connection === conn }
            guard isCurrent else { return }
            switch state {
            case .ready:
                self.onStateChange(true, "Connext TCP connected (\(host):\(port))")
                self.receiveLoop(on: conn)
            case let .failed(err):
                self.stateLock.withLock {
                    if self.connection === conn {
                        self.connection = nil
                        self.activeHost = nil
                        self.activePort = 0
                        self.isConnectingOrReady = false
                    }
                }
                self.onStateChange(false, "Connext TCP failed: \(err.localizedDescription)")
            case .cancelled:
                self.stateLock.withLock {
                    if self.connection === conn {
                        self.connection = nil
                        self.activeHost = nil
                        self.activePort = 0
                        self.isConnectingOrReady = false
                    }
                }
                self.onStateChange(false, "Connext TCP disconnected")
            default:
                break
            }
        }
        conn.start(queue: queue)
    }

    public func send(_ packets: [[UInt8]]) {
        guard !packets.isEmpty, let conn = stateLock.withLock({ connection }) else { return }
        for pkt in packets where !pkt.isEmpty {
            conn.send(content: Data(pkt), completion: .contentProcessed { _ in })
        }
    }

    public func disconnect() {
        let oldConn: NWConnection? = stateLock.withLock {
            let prev = connection
            connection = nil
            activeHost = nil
            activePort = 0
            isConnectingOrReady = false
            return prev
        }
        oldConn?.stateUpdateHandler = nil
        oldConn?.cancel()
        if oldConn != nil {
            onResetSession()
        }
    }

    private func receiveLoop(on conn: NWConnection) {
        conn.receive(minimumIncompleteLength: 1, maximumLength: 8192) { [weak self] data, _, isEOF, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.onBytes(data)
            }
            if isEOF || error != nil {
                self.onStateChange(false, "Connext TCP stream closed")
                return
            }
            self.receiveLoop(on: conn)
        }
    }
}

/// UDP listener receiving GDL-90 ownship GNSS, AHRS (`0x65`), and ADS-B traffic (`0x14`) on port `4000`.
public final class Gdl90UdpListener: @unchecked Sendable {
    private let queue = DispatchQueue(label: "sim.flightdeck.gdl90.udp", qos: .userInteractive)
    private var listener: NWListener?
    private let onStateChange: @Sendable (Bool, String) -> Void
    private let onDatagram: @Sendable (Data) -> Void

    public init(
        onStateChange: @escaping @Sendable (Bool, String) -> Void,
        onDatagram: @escaping @Sendable (Data) -> Void
    ) {
        self.onStateChange = onStateChange
        self.onDatagram = onDatagram
    }

    public func start(port: UInt16 = 4000) {
        stop()
        let params = NWParameters.udp
        params.allowLocalEndpointReuse = true
        params.serviceClass = .interactiveVideo
        params.serviceClass = .interactiveVideo
        guard let nwPort = NWEndpoint.Port(rawValue: port),
              let nwListener = try? NWListener(using: params, on: nwPort) else {
            onStateChange(false, "Unable to bind UDP :\(port)")
            return
        }
        self.listener = nwListener
        nwListener.stateUpdateHandler = { [weak self] state in
            guard let self else { return }
            switch state {
            case .ready:
                self.onStateChange(true, "Listening for GDL-90 on UDP :\(port)")
            case let .failed(err):
                self.onStateChange(false, "GDL-90 listener error: \(err.localizedDescription)")
            case .cancelled:
                self.onStateChange(false, "GDL-90 listener stopped")
            default:
                break
            }
        }
        nwListener.newConnectionHandler = { [weak self] conn in
            guard let self else { return }
            conn.start(queue: self.queue)
            self.receiveDatagrams(on: conn)
        }
        nwListener.start(queue: queue)
    }

    public func stop() {
        listener?.cancel()
        listener = nil
    }

    private func receiveDatagrams(on conn: NWConnection) {
        conn.receiveMessage { [weak self] data, _, _, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.onDatagram(data)
            }
            if error == nil {
                self.receiveDatagrams(on: conn)
            }
        }
    }
}

/// UDP listener receiving X-Plane 11/12 & MSFS bridge ForeFlight-protocol datagrams (`XGPS`,
/// `XATT`, `XTRA`, `XTRAFFIC`) on port `49002`.
public final class XPlaneForeFlightUdpListener: @unchecked Sendable {
    private let queue = DispatchQueue(label: "sim.flightdeck.xplane.udp", qos: .userInteractive)
    private var listener: NWListener?
    private let onStateChange: @Sendable (Bool, String) -> Void
    private let onDatagram: @Sendable (Data) -> Void

    public init(
        onStateChange: @escaping @Sendable (Bool, String) -> Void,
        onDatagram: @escaping @Sendable (Data) -> Void
    ) {
        self.onStateChange = onStateChange
        self.onDatagram = onDatagram
    }

    public func start(port: UInt16 = 49_002) {
        stop()
        let params = NWParameters.udp
        params.allowLocalEndpointReuse = true
        params.serviceClass = .interactiveVideo
        guard let nwPort = NWEndpoint.Port(rawValue: port),
              let nwListener = try? NWListener(using: params, on: nwPort) else {
            onStateChange(false, "Unable to bind UDP :\(port)")
            return
        }
        self.listener = nwListener
        nwListener.stateUpdateHandler = { [weak self] state in
            guard let self else { return }
            switch state {
            case .ready:
                self.onStateChange(true, "Listening for X-Plane / MSFS on UDP :\(port)")
            case let .failed(err):
                self.onStateChange(false, "X-Plane UDP listener error: \(err.localizedDescription)")
            case .cancelled:
                self.onStateChange(false, "X-Plane UDP listener stopped")
            default:
                break
            }
        }
        nwListener.newConnectionHandler = { [weak self] conn in
            guard let self else { return }
            conn.start(queue: self.queue)
            self.receiveDatagrams(on: conn)
        }
        nwListener.start(queue: queue)
    }

    public func stop() {
        listener?.cancel()
        listener = nil
    }

    private func receiveDatagrams(on conn: NWConnection) {
        conn.receiveMessage { [weak self] data, _, _, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.onDatagram(data)
            }
            if error == nil {
                self.receiveDatagrams(on: conn)
            }
        }
    }
}

/// Cross-platform DTO decoded directly from Rust's `flightdeck_session_discovered_panels_json`.
public struct DiscoveredSimulatorPanel: Identifiable, Hashable, Sendable, Decodable {
    public let id: String
    public let address: String
    public let app: String
    public let `protocol`: String
    public let host: String
    public let vehicle: String
    public let connextPort: UInt16
    public let gdl90Port: UInt16
    public let clients: Int
    public let lastSeenMs: UInt64

    public init(
        id: String,
        address: String,
        app: String = "Simulate",
        protocol: String = "simulate-panel-v1",
        host: String,
        vehicle: String = "Aircraft",
        connextPort: UInt16,
        gdl90Port: UInt16 = 4000,
        clients: Int = 0,
        lastSeenMs: UInt64 = 0
    ) {
        self.id = id
        self.address = address
        self.app = app
        self.protocol = `protocol`
        self.host = host
        self.vehicle = vehicle
        self.connextPort = connextPort
        self.gdl90Port = gdl90Port
        self.clients = clients
        self.lastSeenMs = lastSeenMs
    }

    enum CodingKeys: String, CodingKey {
        case id
        case address
        case app
        case `protocol` = "protocol"
        case host
        case vehicle
        case connextPort = "connext_port"
        case gdl90Port = "gdl90_port"
        case clients
        case lastSeenMs = "last_seen_ms"
    }
}

/// Thin Apple Local-Network UDP receiver forwarding raw `:63093` discovery datagrams to Rust FFI.
public final class SimulatorBeaconReceiver: @unchecked Sendable {
    private let queue = DispatchQueue(label: "sim.flightdeck.discovery.udp")
    private var listener: NWListener?
    private let onBeacon: @Sendable (Data, String) -> Void

    public init(onBeacon: @escaping @Sendable (Data, String) -> Void) {
        self.onBeacon = onBeacon
    }

    public func start(port: UInt16) {
        stop()
        guard let nwPort = NWEndpoint.Port(rawValue: port) else { return }
        let params = NWParameters.udp
        params.allowLocalEndpointReuse = true
        params.serviceClass = .interactiveVideo
        guard let nwListener = try? NWListener(using: params, on: nwPort) else { return }
        self.listener = nwListener
        nwListener.newConnectionHandler = { [weak self] conn in
            guard let self else { return }
            conn.start(queue: self.queue)
            self.receiveDatagrams(on: conn)
        }
        nwListener.start(queue: queue)
    }

    public func stop() {
        listener?.cancel()
        listener = nil
    }

    private func receiveDatagrams(on conn: NWConnection) {
        conn.receiveMessage { [weak self] data, _, _, error in
            guard let self else { return }
            if let data, !data.isEmpty,
               case let .hostPort(host, _) = conn.endpoint {
                self.onBeacon(data, String(describing: host))
            }
            if error == nil {
                self.receiveDatagrams(on: conn)
            }
        }
    }
}

/// Community `readsb` v2 JSON ADS-B endpoints supported by ``InternetAdsbPoller``.
public enum InternetAdsbProvider: String, CaseIterable, Sendable {
    case adsbLol = "adsb.lol"
    case adsbFi = "opendata.adsb.fi"

    public var displayName: String {
        switch self {
        case .adsbLol: return "adsb.lol"
        case .adsbFi: return "adsb.fi"
        }
    }

    public func url(latitudeDeg: Double, longitudeDeg: Double, radiusNm: Int) -> URL? {
        let clampedLat = min(max(latitudeDeg, -89.9), 89.9)
        let clampedLon = min(max(longitudeDeg, -180.0), 180.0)
        let clampedRadius = min(max(radiusNm, 15), 250)
        let latStr = String(format: "%.4f", clampedLat)
        let lonStr = String(format: "%.4f", clampedLon)
        switch self {
        case .adsbLol:
            return URL(string: "https://api.adsb.lol/v2/point/\(latStr)/\(lonStr)/\(clampedRadius)")
        case .adsbFi:
            return URL(string: "https://opendata.adsb.fi/api/v2/lat/\(latStr)/lon/\(lonStr)/dist/\(clampedRadius)")
        }
    }
}

/// Configurable network ADS-B feed endpoint supporting public aggregators (`adsb.lol`, `adsb.fi`)
/// or an optional self-hosted Sokoly readsb Relay URL (`UserDefaults`-backed).
public struct NetworkFeedEndpoint: Equatable, Sendable {
    public var relayBaseURL: String?

    public init(relayBaseURL: String? = nil) {
        let trimmed = relayBaseURL?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        self.relayBaseURL = trimmed.isEmpty ? nil : trimmed
    }

    public func url(latitudeDeg: Double, longitudeDeg: Double, radiusNm: Int) -> URL? {
        guard let base = relayBaseURL?.trimmingCharacters(in: CharacterSet(charactersIn: "/")),
              !base.isEmpty else {
            return nil
        }
        let clampedLat = min(max(latitudeDeg, -89.9), 89.9)
        let clampedLon = min(max(longitudeDeg, -180.0), 180.0)
        let clampedRadius = min(max(radiusNm, 15), 250)
        let latStr = String(format: "%.4f", clampedLat)
        let lonStr = String(format: "%.4f", clampedLon)
        return URL(string: "\(base)/v2/lat/\(latStr)/lon/\(lonStr)/dist/\(clampedRadius)")
    }
}

/// Dual-Zone Internet ADS-B poller (`Zone A`: Ownship 40 NM tactical bubble + `Zone B`: debounced
/// map-viewport bubble at `zoom`-scaled radius) feeding `world-surveillance` (`NetworkProvider`).
public final class InternetAdsbPoller: @unchecked Sendable {
    private let session: URLSession
    private var pollTask: Task<Void, Never>?
    private var viewportDebounceTask: Task<Void, Never>?
    private let lock = NSLock()
    private var centerLatDeg: Double = 40.6925
    private var centerLonDeg: Double = -74.1687
    private var radiusNm: Int = 40
    private var ownshipLatDeg: Double?
    private var ownshipLonDeg: Double?
    private var viewportLatDeg: Double = 40.6925
    private var viewportLonDeg: Double = -74.1687
    private var viewportRadiusNm: Int = 60
    private var lastViewportFetchTime: Date = .distantPast
    private var endpoint: NetworkFeedEndpoint = NetworkFeedEndpoint()
    private var useFallbackProvider: Bool = false
    private var consecutivePrimaryFailures: Int = 0
    private let onStatus: @Sendable (String) -> Void
    private let onJsonPayload: @Sendable (Data) -> Void

    public init(
        onStatus: @escaping @Sendable (String) -> Void,
        onJsonPayload: @escaping @Sendable (Data) -> Void
    ) {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 4.5
        cfg.timeoutIntervalForResource = 6.0
        cfg.waitsForConnectivity = false
        self.session = URLSession(configuration: cfg)
        self.onStatus = onStatus
        self.onJsonPayload = onJsonPayload
    }

    /// Returns `true` when `data` is a `readsb` v2 JSON payload containing an `"ac"` or `"aircraft"` array
    /// (including valid empty traffic arrays), rejecting API-key error messages or HTML pages.
    public static func isValidReadsbPayload(_ data: Data) -> Bool {
        guard !data.isEmpty,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return false
        }
        return (obj["ac"] is [Any]) || (obj["aircraft"] is [Any])
    }

    /// Computes a zoom-scaled Internet ADS-B query radius in nautical miles.
    public static func radiusNm(forZoom zoom: Double) -> Int {
        if zoom <= 7.0 { return 120 }
        if zoom <= 9.0 { return 60 }
        if zoom <= 11.0 { return 30 }
        return 15
    }

    public func setRelayBaseURL(_ urlString: String?) {
        lock.lock()
        endpoint = NetworkFeedEndpoint(relayBaseURL: urlString)
        lock.unlock()
    }

    public func updateQueryCenter(latitudeDeg: Double, longitudeDeg: Double, radiusNm: Int) {
        guard latitudeDeg.isFinite, longitudeDeg.isFinite else { return }
        lock.lock()
        self.centerLatDeg = min(max(latitudeDeg, -89.9), 89.9)
        self.centerLonDeg = min(max(longitudeDeg, -180.0), 180.0)
        self.radiusNm = min(max(radiusNm, 15), 250)
        lock.unlock()
    }

    /// Updates Zone A (ownship tactical bubble, `40 NM` when GNSS is live).
    public func updateOwnshipCenter(latitudeDeg: Double?, longitudeDeg: Double?, radiusNm: Int = 40) {
        lock.lock()
        if let lat = latitudeDeg, let lon = longitudeDeg, lat.isFinite, lon.isFinite {
            ownshipLatDeg = min(max(lat, -89.9), 89.9)
            ownshipLonDeg = min(max(lon, -180.0), 180.0)
            self.centerLatDeg = ownshipLatDeg ?? self.centerLatDeg
            self.centerLonDeg = ownshipLonDeg ?? self.centerLonDeg
            self.radiusNm = min(max(radiusNm, 15), 250)
        } else {
            ownshipLatDeg = nil
            ownshipLonDeg = nil
        }
        lock.unlock()
    }

    /// Updates Zone B (map viewport bubble), debounced ~600 ms on pan/zoom settle when panning >20 NM
    /// away from ownship or when awaiting a GNSS fix.
    public func updateViewport(latitudeDeg: Double, longitudeDeg: Double, zoom: Double, isActive: Bool) {
        guard latitudeDeg.isFinite, longitudeDeg.isFinite else { return }
        let clampedLat = min(max(latitudeDeg, -89.9), 89.9)
        let clampedLon = min(max(longitudeDeg, -180.0), 180.0)
        let rNm = Self.radiusNm(forZoom: zoom)
        lock.lock()
        viewportLatDeg = clampedLat
        viewportLonDeg = clampedLon
        viewportRadiusNm = rNm
        let hasOwn = (ownshipLatDeg != nil && ownshipLonDeg != nil)
        let distFromOwnNm = hasOwn
            ? Self.approxDistanceNm(lat1: ownshipLatDeg ?? clampedLat, lon1: ownshipLonDeg ?? clampedLon, lat2: clampedLat, lon2: clampedLon)
            : Double.infinity
        if !hasOwn {
            centerLatDeg = clampedLat
            centerLonDeg = clampedLon
            radiusNm = rNm
        }
        viewportDebounceTask?.cancel()
        if isActive && (!hasOwn || distFromOwnNm > 20.0) {
            viewportDebounceTask = Task.detached(priority: .utility) { [weak self] in
                try? await Task.sleep(nanoseconds: 600_000_000)
                guard let self, !Task.isCancelled else { return }
                await self.fetchViewportOnceIfRateAllows()
            }
        }
        lock.unlock()
    }

    public func start() {
        stop()
        pollTask = Task.detached(priority: .utility) { [weak self] in
            while !Task.isCancelled {
                guard let self else { return }
                await self.fetchOnce()
                try? await Task.sleep(nanoseconds: 4_000_000_000)
            }
        }
    }

    public func stop() {
        pollTask?.cancel()
        pollTask = nil
        viewportDebounceTask?.cancel()
        viewportDebounceTask = nil
    }

    private static func approxDistanceNm(lat1: Double, lon1: Double, lat2: Double, lon2: Double) -> Double {
        let p1 = lat1 * .pi / 180.0
        let p2 = lat2 * .pi / 180.0
        let dp = p2 - p1
        let dl = (lon2 - lon1) * .pi / 180.0
        let a = sin(dp * 0.5) * sin(dp * 0.5) + cos(p1) * cos(p2) * sin(dl * 0.5) * sin(dl * 0.5)
        return 3440.065 * 2.0 * asin(min(1.0, sqrt(a)))
    }

    private func snapshotQuery() -> (lat: Double, lon: Double, radius: Int, fallback: Bool, endpoint: NetworkFeedEndpoint, viewportDifferent: Bool, vpLat: Double, vpLon: Double, vpRadius: Int) {
        lock.lock()
        defer { lock.unlock() }
        let vpDiff: Bool = if let oLat = ownshipLatDeg, let oLon = ownshipLonDeg {
            Self.approxDistanceNm(lat1: oLat, lon1: oLon, lat2: viewportLatDeg, lon2: viewportLonDeg) > 20.0
        } else {
            false
        }
        return (centerLatDeg, centerLonDeg, radiusNm, useFallbackProvider, endpoint, vpDiff, viewportLatDeg, viewportLonDeg, viewportRadiusNm)
    }

    private func recordPrimaryOutcome(succeeded: Bool, switchedToFallback: Bool) {
        lock.lock()
        if succeeded && !switchedToFallback {
            consecutivePrimaryFailures = 0
        } else if switchedToFallback {
            consecutivePrimaryFailures += 1
            if consecutivePrimaryFailures >= 2 {
                useFallbackProvider.toggle()
                consecutivePrimaryFailures = 0
            }
        }
        lock.unlock()
    }

    private func fetchViewportOnceIfRateAllows() async {
        let now = Date()
        let vp: (lat: Double, lon: Double, radius: Int, endpoint: NetworkFeedEndpoint, fallback: Bool)? = lock.withLock {
            guard now.timeIntervalSince(lastViewportFetchTime) >= 3.0 else { return nil }
            lastViewportFetchTime = now
            return (viewportLatDeg, viewportLonDeg, viewportRadiusNm, endpoint, useFallbackProvider)
        }
        guard let vp else { return }
        _ = await performFetch(lat: vp.lat, lon: vp.lon, radius: vp.radius, endpoint: vp.endpoint, fallback: vp.fallback, tag: "Viewport")
    }

    private func fetchOnce() async {
        let q = snapshotQuery()
        await performFetch(lat: q.lat, lon: q.lon, radius: q.radius, endpoint: q.endpoint, fallback: q.fallback, tag: nil)
        if q.viewportDifferent {
            await fetchViewportOnceIfRateAllows()
        }
    }

    @discardableResult
    private func performFetch(
        lat: Double,
        lon: Double,
        radius: Int,
        endpoint: NetworkFeedEndpoint,
        fallback: Bool,
        tag: String?
    ) async -> Bool {
        if let customUrl = endpoint.url(latitudeDeg: lat, longitudeDeg: lon, radiusNm: radius),
           await fetchUrl(customUrl, label: "Relay", radius: radius, tag: tag, isPrimaryAttempt: true, isFallbackAttempt: false) {
            return true
        }
        let providers: [InternetAdsbProvider] = fallback ? [.adsbFi, .adsbLol] : [.adsbLol, .adsbFi]
        for (attemptIdx, provider) in providers.enumerated() {
            guard let url = provider.url(latitudeDeg: lat, longitudeDeg: lon, radiusNm: radius) else { continue }
            if await fetchUrl(url, label: provider.displayName, radius: radius, tag: tag, isPrimaryAttempt: attemptIdx == 0, isFallbackAttempt: attemptIdx == 1) {
                return true
            }
        }
        onStatus("Internet ADS-B offline / unreachable")
        return false
    }

    private func fetchUrl(
        _ url: URL,
        label: String,
        radius: Int,
        tag: String?,
        isPrimaryAttempt: Bool,
        isFallbackAttempt: Bool
    ) async -> Bool {
        var req = URLRequest(url: url)
        req.setValue("SokolyEFB/0.3", forHTTPHeaderField: "User-Agent")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        do {
            let (data, resp) = try await session.data(for: req)
            if let http = resp as? HTTPURLResponse,
               (200...299).contains(http.statusCode),
               Self.isValidReadsbPayload(data) {
                if isPrimaryAttempt || isFallbackAttempt {
                    recordPrimaryOutcome(succeeded: isPrimaryAttempt, switchedToFallback: isFallbackAttempt)
                }
                let suffix = tag.map { " · \($0)" } ?? ""
                onStatus("Internet ADS-B (\(label) · \(radius) NM\(suffix))")
                onJsonPayload(data)
                return true
            }
        } catch {
            return false
        }
        return false
    }
}

/// Direct iPadOS `ExternalAccessory` (`EASession`) transport for installed Garmin panels
/// (`Flight Stream 210`, `GPS 175`, `GNX 375`, `GTN Xi`, `GTX 345`) over `com.garmin.connext`.
@MainActor
public final class GarminAccessoryClient: NSObject {
    public private(set) var protocolIdentifier: String
    public private(set) var isConnected: Bool = false
    public private(set) var accessoryName: String = ""
    private let onStateChange: (Bool, String) -> Void
    private let onResetSession: () -> Void
    private let onBytes: (Data) -> Void

    #if os(iOS)
    private let manager = EAAccessoryManager.shared()
    private var accessory: EAAccessory?
    private var session: EASession?
    private var pendingWrites: [(data: Data, offset: Int)] = []
    private var inputOpen: Bool = false
    private var outputOpen: Bool = false
    private var isRunning: Bool = false
    private var observersRegistered: Bool = false
    private var reconnectTimer: Timer?
    #endif

    public init(
        protocolIdentifier: String = "com.garmin.connext",
        onStateChange: @escaping (Bool, String) -> Void,
        onResetSession: @escaping () -> Void = {},
        onBytes: @escaping (Data) -> Void
    ) {
        self.protocolIdentifier = protocolIdentifier
        self.onStateChange = onStateChange
        self.onResetSession = onResetSession
        self.onBytes = onBytes
        super.init()
    }

    /// Names and advertised protocol identifiers of currently attached/paired iOS accessories.
    public var visibleAccessories: [String] {
        #if os(iOS)
        manager.connectedAccessories.map { acc in
            "\(acc.name) [\(acc.protocolStrings.joined(separator: ", "))]"
        }
        #else
        []
        #endif
    }

    public func setProtocolIdentifier(_ proto: String) {
        let cleaned = proto.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty, cleaned != protocolIdentifier else { return }
        #if os(iOS)
        let restart = isRunning
        stop()
        protocolIdentifier = cleaned
        if restart {
            start()
        }
        #else
        protocolIdentifier = cleaned
        #endif
    }

    public func start() {
        #if os(iOS)
        guard !isRunning else { return }
        isRunning = true
        if !observersRegistered {
            NotificationCenter.default.addObserver(
                self,
                selector: #selector(accessoryConnected(_:)),
                name: .EAAccessoryDidConnect,
                object: nil
            )
            NotificationCenter.default.addObserver(
                self,
                selector: #selector(accessoryDisconnected(_:)),
                name: .EAAccessoryDidDisconnect,
                object: nil
            )
            manager.registerForLocalNotifications()
            observersRegistered = true
        }
        connectAvailableAccessory()
        #else
        onStateChange(false, "ExternalAccessory only available on iPadOS")
        #endif
    }

    public func stop() {
        #if os(iOS)
        isRunning = false
        reconnectTimer?.invalidate()
        reconnectTimer = nil
        closeSession()
        if observersRegistered {
            manager.unregisterForLocalNotifications()
            NotificationCenter.default.removeObserver(self)
            observersRegistered = false
        }
        isConnected = false
        accessoryName = ""
        onStateChange(false, "Garmin ExternalAccessory stopped")
        #endif
    }

    public func send(_ packets: [[UInt8]]) {
        #if os(iOS)
        guard !packets.isEmpty else { return }
        for pkt in packets where !pkt.isEmpty {
            pendingWrites.append((Data(pkt), 0))
        }
        flushWrites()
        #endif
    }

    #if os(iOS)
    @objc private func accessoryConnected(_ notification: Notification) {
        connectAvailableAccessory()
    }

    @objc private func accessoryDisconnected(_ notification: Notification) {
        guard let disconnected = notification.userInfo?[EAAccessoryKey] as? EAAccessory,
              disconnected.connectionID == accessory?.connectionID else {
            return
        }
        closeSession()
        isConnected = false
        accessoryName = ""
        onStateChange(false, "Waiting for Garmin accessory (\(protocolIdentifier))")
        connectAvailableAccessory()
    }

    private func connectAvailableAccessory() {
        guard isRunning, session == nil else { return }
        guard let found = manager.connectedAccessories.first(where: {
            $0.protocolStrings.contains(protocolIdentifier)
        }) else {
            onStateChange(false, "Waiting for Garmin panel (\(protocolIdentifier))")
            return
        }
        onResetSession()
        guard let opened = EASession(accessory: found, forProtocol: protocolIdentifier) else {
            onStateChange(false, "EASession rejected for \(found.name)")
            return
        }
        self.accessory = found
        self.session = opened
        found.delegate = self
        opened.inputStream?.delegate = self
        opened.inputStream?.schedule(in: .main, forMode: .common)
        opened.outputStream?.delegate = self
        opened.outputStream?.schedule(in: .main, forMode: .common)
        opened.inputStream?.open()
        opened.outputStream?.open()
        accessoryName = found.name
        onStateChange(false, "Opening \(found.name)...")
    }

    private func closeSession() {
        let hadSession = (session != nil || accessory != nil)
        session?.inputStream?.close()
        session?.outputStream?.close()
        session?.inputStream?.remove(from: .main, forMode: .common)
        session?.outputStream?.remove(from: .main, forMode: .common)
        session = nil
        accessory = nil
        pendingWrites.removeAll(keepingCapacity: false)
        inputOpen = false
        outputOpen = false
        if hadSession {
            onResetSession()
        }
    }

    private func markConnectedIfReady() {
        if !isConnected, inputOpen, outputOpen {
            isConnected = true
            onStateChange(true, "Connected to \(accessoryName)")
            flushWrites()
        }
    }

    private func readAvailableBytes(_ input: InputStream) {
        var buffer = [UInt8](repeating: 0, count: 4096)
        while input.hasBytesAvailable {
            let n = input.read(&buffer, maxLength: buffer.count)
            guard n > 0 else {
                if n < 0 { handleStreamFailure(input.streamError) }
                return
            }
            onBytes(Data(buffer.prefix(n)))
        }
    }

    private func flushWrites() {
        guard let output = session?.outputStream, output.hasSpaceAvailable else { return }
        while output.hasSpaceAvailable, !pendingWrites.isEmpty {
            var item = pendingWrites.removeFirst()
            let written: Int = item.data.withUnsafeBytes { rawBuf in
                guard let base = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return 0 }
                return output.write(base.advanced(by: item.offset), maxLength: item.data.count - item.offset)
            }
            guard written > 0 else {
                pendingWrites.insert(item, at: 0)
                if written < 0 { handleStreamFailure(output.streamError) }
                return
            }
            item.offset += written
            if item.offset < item.data.count {
                pendingWrites.insert(item, at: 0)
                return
            }
        }
    }

    private func handleStreamFailure(_ error: (any Error)?) {
        let msg = error?.localizedDescription ?? "Garmin stream closed"
        closeSession()
        isConnected = false
        onStateChange(false, msg)
        guard isRunning else { return }
        reconnectTimer?.invalidate()
        reconnectTimer = Timer.scheduledTimer(withTimeInterval: 2.0, repeats: false) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.connectAvailableAccessory()
            }
        }
    }
    #endif
}

#if os(iOS)
extension GarminAccessoryClient: @preconcurrency StreamDelegate {
    public func stream(_ aStream: Stream, handle eventCode: Stream.Event) {
        switch eventCode {
        case .openCompleted:
            if aStream === session?.inputStream { inputOpen = true }
            if aStream === session?.outputStream { outputOpen = true }
            markConnectedIfReady()
        case .hasBytesAvailable:
            if aStream === session?.inputStream {
                inputOpen = true
                markConnectedIfReady()
            }
            if let input = aStream as? InputStream {
                readAvailableBytes(input)
            }
        case .hasSpaceAvailable:
            if aStream === session?.outputStream {
                outputOpen = true
                markConnectedIfReady()
            }
            flushWrites()
        case .errorOccurred, .endEncountered:
            handleStreamFailure(aStream.streamError)
        default:
            break
        }
    }
}

extension GarminAccessoryClient: @preconcurrency EAAccessoryDelegate {
    public func accessoryDidDisconnect(_ accessory: EAAccessory) {
        closeSession()
        isConnected = false
        accessoryName = ""
        onStateChange(false, "Garmin panel disconnected")
    }
}
#endif

/// Broadcasts `{"App":"ForeFlight","GDL90":{"port":4000}}` onto LAN UDP `:63093` every 5 s so
/// external bridges (`fs2ff`, `simulate-app`, `msfs2gdl90`) auto-detect our iPad IP cleanly.
public final class ForeFlightPresenceBroadcaster: @unchecked Sendable {
    private let queue = DispatchQueue(label: "sim.flightdeck.foreflight.presence", qos: .utility)
    private let lock = NSLock()
    private var timer: DispatchSourceTimer?
    private var gdl90Port: UInt16 = 4000
    private var discoveryPort: UInt16 = 63_093
    private var sockFd: Int32 = -1

    public init() {}

    deinit {
        stop()
    }

    public func start(gdl90Port: UInt16 = 4000, discoveryPort: UInt16 = 63_093) {
        queue.async { [weak self] in
            guard let self else { return }
            self.lock.withLock {
                self.gdl90Port = gdl90Port
                self.discoveryPort = discoveryPort
            }
            self.ensureSocketAndTimerLockedOnQueue()
            self.sendBeaconOnce()
        }
    }

    public func updateGdl90Port(_ port: UInt16) {
        let changed = lock.withLock { () -> Bool in
            guard gdl90Port != port else { return false }
            gdl90Port = port
            return timer != nil
        }
        if changed {
            queue.async { [weak self] in
                self?.sendBeaconOnce()
            }
        }
    }

    public func stop() {
        let (oldTimer, oldFd) = lock.withLock { () -> (DispatchSourceTimer?, Int32) in
            let t = timer
            timer = nil
            let fd = sockFd
            sockFd = -1
            return (t, fd)
        }
        oldTimer?.cancel()
        if oldFd >= 0 {
            Darwin.close(oldFd)
        }
    }

    private func ensureSocketAndTimerLockedOnQueue() {
        let needsSetup = lock.withLock { timer == nil }
        guard needsSetup else { return }

        let fd = Darwin.socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
        guard fd >= 0 else { return }
        var yes: Int32 = 1
        _ = setsockopt(fd, SOL_SOCKET, SO_BROADCAST, &yes, socklen_t(MemoryLayout<Int32>.size))
        _ = setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, socklen_t(MemoryLayout<Int32>.size))
        let flags = fcntl(fd, F_GETFL, 0)
        if flags >= 0 {
            _ = fcntl(fd, F_SETFL, flags | O_NONBLOCK)
        }

        let newTimer = DispatchSource.makeTimerSource(queue: queue)
        newTimer.schedule(deadline: .now() + 5.0, repeating: 5.0, leeway: .milliseconds(250))
        newTimer.setEventHandler { [weak self] in
            self?.sendBeaconOnce()
        }

        let prevFd = lock.withLock { () -> Int32 in
            let old = sockFd
            sockFd = fd
            timer = newTimer
            return old
        }
        if prevFd >= 0 {
            Darwin.close(prevFd)
        }
        newTimer.resume()
    }

    private func sendBeaconOnce() {
        let (fd, port, targetPort) = lock.withLock { (sockFd, gdl90Port, discoveryPort) }
        guard fd >= 0, port > 0 else { return }
        let payload = "{\"App\":\"ForeFlight\",\"GDL90\":{\"port\":\(port)}}"
        let bytes = Array(payload.utf8)
        let targets = Self.ipv4BroadcastTargets(port: targetPort)
        for var sin in targets {
            bytes.withUnsafeBytes { raw in
                guard let base = raw.baseAddress else { return }
                withUnsafePointer(to: &sin) { sinPtr in
                    sinPtr.withMemoryRebound(to: sockaddr.self, capacity: 1) { saPtr in
                        _ = Darwin.sendto(
                            fd,
                            base,
                            bytes.count,
                            0,
                            saPtr,
                            socklen_t(MemoryLayout<sockaddr_in>.size)
                        )
                    }
                }
            }
        }
    }

    private static func ipv4BroadcastTargets(port: UInt16) -> [sockaddr_in] {
        var rawAddrs: [in_addr_t] = []
        var ifap: UnsafeMutablePointer<ifaddrs>?
        if getifaddrs(&ifap) == 0, let first = ifap {
            defer { freeifaddrs(first) }
            var cursor: UnsafeMutablePointer<ifaddrs>? = first
            while let ptr = cursor {
                let ifa = ptr.pointee
                let flags = Int32(ifa.ifa_flags)
                if (flags & IFF_UP) != 0,
                   (flags & IFF_LOOPBACK) == 0,
                   (flags & IFF_BROADCAST) != 0,
                   let dst = ifa.ifa_dstaddr,
                   dst.pointee.sa_family == sa_family_t(AF_INET) {
                    let addr = dst.withMemoryRebound(to: sockaddr_in.self, capacity: 1) {
                        $0.pointee.sin_addr.s_addr
                    }
                    if addr != 0 && !rawAddrs.contains(addr) {
                        rawAddrs.append(addr)
                    }
                }
                cursor = ifa.ifa_next
            }
        }
        let globalBroadcast = INADDR_BROADCAST
        if !rawAddrs.contains(globalBroadcast) {
            rawAddrs.append(globalBroadcast)
        }
        return rawAddrs.map { raw in
            var sin = sockaddr_in()
            sin.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
            sin.sin_family = sa_family_t(AF_INET)
            sin.sin_port = port.bigEndian
            sin.sin_addr = in_addr(s_addr: raw)
            return sin
        }
    }
}
