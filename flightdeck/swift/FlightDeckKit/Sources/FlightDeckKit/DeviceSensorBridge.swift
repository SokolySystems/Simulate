import Foundation
import QuartzCore

#if os(iOS)
import CoreLocation
import CoreMotion
import UIKit
#elseif os(visionOS)
import CoreMotion
#endif

/// Pilot-selectable SVS attitude fusion policy (`Auto Garmin AHRS -> Own IMU`, `Garmin AHRS + Own Gyro`, `Own IMU Primary`).
public enum SvsAttitudeFusionMode: UInt8, CaseIterable, Identifiable, Sendable {
    case autoPanelThenImu = 0
    case panelPlusImuGyro = 1
    case ownImuPrimary = 2

    public var id: UInt8 { rawValue }

    public var shortTitle: String {
        switch self {
        case .autoPanelThenImu: "Auto (Panel → IMU)"
        case .panelPlusImuGyro: "Panel + Gyro"
        case .ownImuPrimary: "Own IMU Primary"
        }
    }

    public var statusCode: String {
        switch self {
        case .autoPanelThenImu: "auto"
        case .panelPlusImuGyro: "panel_plus_gyro"
        case .ownImuPrimary: "own_imu"
        }
    }

    public var detailSubtitle: String {
        switch self {
        case .autoPanelThenImu:
            "Uses Garmin / GDL-90 AHRS when present; automatically engages GNSS-aided Own IMU on GNSS-only panels (e.g. GPS 175) or backup PFD."
        case .panelPlusImuGyro:
            "For rigid panel/glare-shield mounts: fuses 60 Hz Own Gyro angular-rate lead with Garmin AHRS."
        case .ownImuPrimary:
            "Drives SVS horizon from Own IMU + Garmin/Internal GNSS centripetal turn compensation (Use Cage 0° to zero mount)."
        }
    }
}

/// Vision Pro optical see-through reference frame mode (`Cabin Windshield 6-DoF` vs. `Gravity-Aligned VIO`).
public enum XrReferenceFrameMode: String, CaseIterable, Identifiable, Sendable {
    /// Applies full 3-axis `(heading, pitch, roll)` relative to the calibrated cockpit boresight
    /// (intended for aircraft cockpits in `visionOS` Travel Mode and 6-DoF simulation).
    case cabinWindshield = "Cabin Windshield (6-DoF)"
    /// Assumes `ARKit` `WorldTrackingProvider` `+Y` already tracks Earth gravity (bench / ramp testing),
    /// applying only horizontal `(heading + boresightYaw)` to the outside world.
    case gravityHorizon = "Gravity Horizon (VIO Up)"

    public var id: String { rawValue }
}

/// Thread-safe background dispatch box so `60 Hz` `CMMotionManager` samples bypass `@MainActor`.
private final class ImuDispatchBox: @unchecked Sendable {
    private let lock = NSLock()
    private var callback: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)?
    private var magneticHeadingDeg: Double?
    #if os(iOS)
    private var orientation: UIInterfaceOrientation = .landscapeLeft
    #endif

    let queue: OperationQueue = {
        let q = OperationQueue()
        q.name = "sim.flightdeck.imu"
        q.maxConcurrentOperationCount = 1
        q.qualityOfService = .userInteractive
        return q
    }()

    func setCallback(_ cb: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)?) {
        lock.withLock { callback = cb }
    }

    func setMagneticHeading(_ deg: Double?) {
        lock.withLock { magneticHeadingDeg = deg }
    }

    #if os(iOS)
    func setOrientation(_ orient: UIInterfaceOrientation) {
        lock.withLock { orientation = orient }
    }
    #endif

    func snapshot() -> (
        cb: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)?,
        magDeg: Double?
    ) {
        lock.withLock { (callback, magneticHeadingDeg) }
    }

    #if os(iOS)
    func snapshotIos() -> (
        cb: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)?,
        magDeg: Double?,
        orientation: UIInterfaceOrientation
    ) {
        lock.withLock { (callback, magneticHeadingDeg, orientation) }
    }

    func makeIosMotionHandler() -> CMDeviceMotionHandler {
        return { [weak self] motion, _ in
            guard let self, let motion else { return }
            let (cb, magDeg, orient) = self.snapshotIos()
            guard let cb else { return }
            let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
            // Raw sensor axes (`+X` portrait right, `+Y` portrait top, `+Z` out of screen).
            let rawG = SIMD3<Double>(motion.rotationRate.x, motion.rotationRate.y, motion.rotationRate.z)
            // Specific force `f = a_user - g_gravity` in `g` (`(0, 0, +1)` when resting flat face-up).
            let rawF = SIMD3<Double>(
                motion.userAcceleration.x - motion.gravity.x,
                motion.userAcceleration.y - motion.gravity.y,
                motion.userAcceleration.z - motion.gravity.z
            )
            let gScreen = DeviceSensorBridge.deviceToScreen(rawG, orientation: orient)
            let fScreen = DeviceSensorBridge.deviceToScreen(rawF, orientation: orient)
            cb(
                gScreen.x, gScreen.y, gScreen.z,
                fScreen.x, fScreen.y, fScreen.z,
                magDeg,
                nowMs
            )
        }
    }
    #elseif os(visionOS)
    func makeVisionOsMotionHandler() -> CMDeviceMotionHandler {
        return { [weak self] motion, _ in
            guard let self, let motion else { return }
            let (cb, _) = self.snapshot()
            guard let cb else { return }
            let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
            let fx = motion.userAcceleration.x - motion.gravity.x
            let fy = motion.userAcceleration.y - motion.gravity.y
            let fz = motion.userAcceleration.z - motion.gravity.z
            cb(
                motion.rotationRate.x,
                motion.rotationRate.y,
                motion.rotationRate.z,
                fx, fy, fz,
                nil,
                nowMs
            )
        }
    }
    #endif
}

/// Live `60 Hz` onboard IMU (`CMMotionManager`), barometer (`CMAltimeter`), and fallback GPS/compass
/// (`CLLocationManager`) bridge feeding `OwnshipSensorFusion`.
@MainActor
public final class DeviceSensorBridge: NSObject {
    public var onImuSample: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)? {
        didSet {
            imuBox.setCallback(onImuSample)
        }
    }
    public var onGnssSample: ((Double, Double, Double?, Double?, Double?, Double?, Double?, UInt64) -> Void)?
    public private(set) var isRunning: Bool = false

    private let imuBox = ImuDispatchBox()

    /// Core Location can supply a horizontal fix without a usable altitude.
    static func mslHeight(_ metres: Double, verticalAccuracy: Double) -> Double? {
        guard verticalAccuracy.isFinite, verticalAccuracy > 0, metres.isFinite else { return nil }
        return metres
    }

    #if os(iOS)
    private let motionManager = CMMotionManager()
    private let altimeter = CMAltimeter()
    private let locationManager = CLLocationManager()
    private var latestMagneticHeadingDeg: Double?
    private var latestTrueHeadingDeg: Double?
    private var latestPressureAltFt: Double?
    private var prevBaroAltM: Double?
    private var prevBaroTimeSec: Double?
    private var latestBaroVsiFpm: Double?
    private var latestValidLocation: CLLocation?
    private var gnssHeartbeatTimer: Timer?
    private var orientationObserver: NSObjectProtocol?
    #elseif os(visionOS)
    private let motionManager = CMMotionManager()
    #endif

    public var latestDeviceHeading: (degrees: Double, isTrue: Bool)? {
        #if os(iOS)
        if let trueDeg = latestTrueHeadingDeg, trueDeg.isFinite {
            return (trueDeg, true)
        }
        if let magDeg = latestMagneticHeadingDeg, magDeg.isFinite {
            return (magDeg, false)
        }
        return nil
        #else
        return nil
        #endif
    }

    public override init() {
        super.init()
        #if os(iOS)
        locationManager.delegate = self
        locationManager.desiredAccuracy = kCLLocationAccuracyBestForNavigation
        locationManager.distanceFilter = kCLDistanceFilterNone
        locationManager.headingFilter = 1.0
        #endif
    }

    #if os(iOS)
    private func ingestBarometer(pressureHpa: Double) {
        guard pressureHpa > 100.0, pressureHpa < 1_200.0 else { return }
        // Standard ICAO atmosphere pressure altitude (`1013.25 hPa` datum).
        let paFt = 145_366.45 * (1.0 - pow(pressureHpa / 1_013.25, 0.190_284))
        self.latestPressureAltFt = paFt
        let altM = paFt * 0.3048
        let tSec = CACurrentMediaTime()
        if let prevM = self.prevBaroAltM, let prevT = self.prevBaroTimeSec {
            let dt = tSec - prevT
            if dt > 4.0 {
                self.latestBaroVsiFpm = nil
                self.prevBaroAltM = altM
                self.prevBaroTimeSec = tSec
            } else if dt >= 0.20 {
                let rawFpm = ((altM - prevM) / dt) * 196.8504
                let clamped = min(max(rawFpm, -6_000.0), 6_000.0)
                self.latestBaroVsiFpm = self.latestBaroVsiFpm.map { $0 * 0.65 + clamped * 0.35 } ?? clamped
                self.prevBaroAltM = altM
                self.prevBaroTimeSec = tSec
            }
        } else {
            self.prevBaroAltM = altM
            self.prevBaroTimeSec = tSec
        }
    }
    #endif

    public func start(enableLocationFallback: Bool = true) {
        guard !isRunning else { return }
        isRunning = true

        #if os(iOS)
        imuBox.setOrientation(Self.activeInterfaceOrientation())
        if orientationObserver == nil {
            orientationObserver = NotificationCenter.default.addObserver(
                forName: UIDevice.orientationDidChangeNotification,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    self.imuBox.setOrientation(Self.activeInterfaceOrientation())
                }
            }
        }
        if motionManager.isDeviceMotionAvailable {
            motionManager.deviceMotionUpdateInterval = 1.0 / 60.0
            motionManager.startDeviceMotionUpdates(
                using: .xArbitraryZVertical,
                to: imuBox.queue,
                withHandler: imuBox.makeIosMotionHandler()
            )
        }

        if CMAltimeter.isRelativeAltitudeAvailable() {
            // CoreMotion may call this off the main thread even with `to: .main` (seen on
            // iOS 18.6: Swift 6 executor check traps). Read the value here, then hop.
            altimeter.startRelativeAltitudeUpdates(to: .main) { @Sendable [weak self] data, _ in
                guard let data else { return }
                let pressureHpa = data.pressure.doubleValue * 10.0
                Task { @MainActor [weak self] in
                    self?.ingestBarometer(pressureHpa: pressureHpa)
                }
            }
        }

        if enableLocationFallback {
            let status = locationManager.authorizationStatus
            if status == .notDetermined {
                locationManager.requestWhenInUseAuthorization()
            }
            if status == .authorizedWhenInUse || status == .authorizedAlways || status == .notDetermined {
                locationManager.startUpdatingLocation()
                if CLLocationManager.headingAvailable() {
                    locationManager.startUpdatingHeading()
                }
            }
            gnssHeartbeatTimer?.invalidate()
            gnssHeartbeatTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.emitLatestLocationSampleIfAvailable()
                }
            }
        }
        #elseif os(visionOS)
        if motionManager.isDeviceMotionAvailable {
            motionManager.deviceMotionUpdateInterval = 1.0 / 60.0
            motionManager.startDeviceMotionUpdates(
                to: imuBox.queue,
                withHandler: imuBox.makeVisionOsMotionHandler()
            )
        }
        #endif
    }

    public func stop() {
        guard isRunning else { return }
        isRunning = false
        #if os(iOS)
        if let observer = orientationObserver {
            NotificationCenter.default.removeObserver(observer)
            orientationObserver = nil
        }
        gnssHeartbeatTimer?.invalidate()
        gnssHeartbeatTimer = nil
        latestValidLocation = nil
        latestPressureAltFt = nil
        latestBaroVsiFpm = nil
        prevBaroAltM = nil
        prevBaroTimeSec = nil
        motionManager.stopDeviceMotionUpdates()
        altimeter.stopRelativeAltitudeUpdates()
        locationManager.stopUpdatingLocation()
        locationManager.stopUpdatingHeading()
        #elseif os(visionOS)
        motionManager.stopDeviceMotionUpdates()
        #endif
    }

    #if os(iOS)
    private static func activeInterfaceOrientation() -> UIInterfaceOrientation {
        for scene in UIApplication.shared.connectedScenes {
            if let ws = scene as? UIWindowScene {
                return ws.interfaceOrientation
            }
        }
        return .portrait
    }

    /// Right-handed (`det = +1`) rotation from iPad hardware portrait axes to active screen axes
    /// (`+X` screen right, `+Y` screen top, `+Z` out of screen).
    nonisolated static func deviceToScreen(_ v: SIMD3<Double>, orientation: UIInterfaceOrientation) -> SIMD3<Double> {
        switch orientation {
        case .landscapeRight:
            // USB-C / Home on right: screen +X = -Y_dev, screen +Y = +X_dev, screen +Z = +Z_dev.
            return SIMD3<Double>(-v.y, v.x, v.z)
        case .landscapeLeft:
            // USB-C / Home on left: screen +X = +Y_dev, screen +Y = -X_dev, screen +Z = +Z_dev.
            return SIMD3<Double>(v.y, -v.x, v.z)
        case .portraitUpsideDown:
            return SIMD3<Double>(-v.x, -v.y, v.z)
        default:
            return v
        }
    }
    #endif
}

#if os(iOS)
extension DeviceSensorBridge: CLLocationManagerDelegate {
    nonisolated public func locationManager(_ manager: CLLocationManager, didUpdateHeading newHeading: CLHeading) {
        let mag = newHeading.magneticHeading
        let trueHdg = newHeading.trueHeading
        guard mag >= 0, mag.isFinite else { return }
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.latestMagneticHeadingDeg = mag
            self.latestTrueHeadingDeg = (trueHdg >= 0 && trueHdg.isFinite) ? trueHdg : nil
            self.imuBox.setMagneticHeading(mag)
            if !self.motionManager.isDeviceMotionAvailable {
                let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
                self.onImuSample?(0.0, 0.0, 0.0, 0.0, 0.0, 1.0, mag, nowMs)
            }
            self.emitLatestLocationSampleIfAvailable()
        }
    }

    nonisolated public func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard let loc = locations.last, loc.horizontalAccuracy >= 0, loc.horizontalAccuracy <= 1_500.0 else {
            return
        }
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.latestValidLocation = loc
            self.emitLatestLocationSampleIfAvailable()
        }
    }

    @MainActor
    private func emitLatestLocationSampleIfAvailable() {
        guard isRunning, let loc = latestValidLocation else { return }
        let lat = loc.coordinate.latitude
        let lon = loc.coordinate.longitude
        let altM = Self.mslHeight(loc.altitude, verticalAccuracy: loc.verticalAccuracy)
        let gsKt: Double = loc.speed >= 0 ? (loc.speed * 1.943844) : 0.0
        let trkDeg: Double? = (loc.course >= 0 && loc.speed >= 1.2) ? loc.course : nil
        // Heading and barometer callbacks can replay this location. Preserve the
        // fix time so replay cannot indefinitely renew the GNSS fallback.
        let now = CACurrentMediaTime()
        let baroFresh = prevBaroTimeSec.map { now - $0 <= 4.0 } ?? false
        let fixTime = now + min(0, loc.timestamp.timeIntervalSinceNow)
        let fixMs = UInt64(max(fixTime * 1000.0, 0))
        onGnssSample?(
            lat,
            lon,
            altM,
            baroFresh ? latestPressureAltFt : nil,
            gsKt,
            trkDeg,
            baroFresh ? latestBaroVsiFpm : nil,
            fixMs
        )
    }
}
#endif
