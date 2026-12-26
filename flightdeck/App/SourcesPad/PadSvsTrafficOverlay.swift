import FlightDeckKit
import SwiftUI
import UIKit
import simd

/// Exact SVS 6-DoF camera state captured synchronously from `MaplibreMetalView.renderSixDofFrame`.
struct SvsRenderedCamera {
    let chaseMode: Bool
    let eyeRot: simd_float3x3
    let eyeOffsetFromOwnEnu: SIMD3<Float>
    let vFovRad: Double
    let ownLat: Double
    let ownLon: Double
    let ownAltM: Double
    let ownDemM: Double?

    /// A place in metres east, north and up of the eye, lowered by the curvature of the body.
    func enuFromEye(latDeg: Double, lonDeg: Double, altM: Double, bodyRadiusM: Double) -> SIMD3<Float> {
        let radiusM = max(bodyRadiusM, 1_000.0)
        let leg = RouteLegMetrics.between(
            lat1Deg: ownLat, lon1Deg: ownLon, lat2Deg: latDeg, lon2Deg: lonDeg, radiusMeters: radiusM
        )
        let bearing = leg.initialBearingTrueDeg * .pi / 180
        let distM = leg.distanceMeters
        let up = altM - distM * distM / (2 * radiusM) - ownAltM
        return SIMD3<Float>(Float(distM * sin(bearing)), Float(distM * cos(bearing)), Float(up)) - eyeOffsetFromOwnEnu
    }
}

/// Active flight-plan waypoint marker rendered synchronously on map/SVS in the exact Metal frame.
struct PadWaypointOverlayItem {
    let ident: String
    let latDeg: Double
    let lonDeg: Double
    let elevationM: Double?
    let isActive: Bool
    let isPast: Bool
    let isAirport: Bool
    let isFlyOver: Bool
    let hasNavdataSymbol: Bool
    let turnBadge: String
    let altitudeTag: String
    /// Time on target, and how early or late the aircraft will be; empty without one.
    let timeTag: String
}

/// Vectors-to-Final (`VTF`) 5 NM extended final-approach course ray anchored at the FAF.
struct PadVtfApproachRay {
    let fafIdent: String
    let fafLatDeg: Double
    let fafLonDeg: Double
    let inboundCourseTrueDeg: Double
}

/// Live ForeFlight-style leg click-and-drag rubber-band preview (`From → Drag → To`).
struct PadRubberBandPreview: Equatable {
    let legIndex: Int
    let fromWaypointId: UUID
    let toWaypointId: UUID
    let routeRevision: UInt64
    let fromIdent: String
    let fromLatDeg: Double
    let fromLonDeg: Double
    let toIdent: String
    let toLatDeg: Double
    let toLonDeg: Double
    let dragLatDeg: Double
    let dragLonDeg: Double
    let dragElevationM: Double?
    let screenPoint: CGPoint
}

/// Deterministic airport/runway or planetary surface label rendered synchronously without collision flicker.
struct PadMapLabelAnchor: Sendable {
    let text: String
    let groupKey: String
    let latDeg: Double
    let lonDeg: Double
    let isPriority: Bool
}

/// Camera projection mode rendered in the exact Metal frame paired with `PadTrafficOverlayUIView`.
enum PadTrafficRenderMode {
    case orbit(orbit: OrbitCameraState, clampedPitchDeg: Double)
    case svs(SvsRenderedCamera)
}

/// Geographic coordinate pair passed into `PadTrafficRenderSnapshot` for zoom-invariant polyline drawing.
struct PadRouteCoordinate: Equatable {
    let latDeg: Double
    let lonDeg: Double
}

/// Complete immutable snapshot of traffic, labels, and camera parameters rendered in a single Metal + CoreAnimation transaction.
struct PadTrafficRenderSnapshot {
    let frame: FlightDeckFrame
    let mode: PadTrafficRenderMode
    let ownshipCallsign: String
    let isEarthWgs84: Bool
    let bodyRadiusM: Double
    let designatedTrackId: UInt64?
    let showTraffic: Bool
    let hideDistantOrGround: Bool
    let showRouteWaypoints: Bool
    let showAirportLabels: Bool
    let suppressCoalescedAirportLabels: Bool
    let activeWaypointIndex: Int
    let waypoints: [PadWaypointOverlayItem]
    let kmlTrackCoords: [PadRouteCoordinate]
    let airportLabels: [PadMapLabelAnchor]
    let planetaryLabels: [PadMapLabelAnchor]
    let vtfApproachRay: PadVtfApproachRay?
    let rubberBandPreview: PadRubberBandPreview?
    let crossingPreview: CrossBearingLeg?
    let scaleProfile: MapSymbologyScaleProfile
    /// Whether 3D DEM terrain displacement is currently active on the map/SVS surface.
    var terrain3DEnabled: Bool = true
    /// Briefing airport badges drawn in SVS (design-briefing-map §6.2); empty elsewhere.
    var briefingBadges: [BriefingAirportBadge] = []
    /// Airport (badge key) of the item selected in the briefing panel, ringed in the SVS.
    var briefingSelectedAirport: String? = nil
}

/// CoreGraphics traffic & ownship symbology layer hosted directly inside `MTKView`.
///
/// Invalidated inside `MTKViewDelegate.draw(in:)` in lockstep with `presentsWithTransaction`
/// while CoreAnimation rasterizes the backing store off the main thread (`drawsAsynchronously`).
final class PadTrafficOverlayUIView: UIView {
    private var snapshot: PadTrafficRenderSnapshot?
    private var hadDrawnContent = false
    /// Screen rects of the briefing badges drawn in the last SVS frame (tap targets).
    private(set) var briefingBadgeHitRects: [(airport: String, rect: CGRect)] = []

    /// The briefing airport whose SVS badge is under `point`, nearest first.
    func briefingBadge(at point: CGPoint) -> String? {
        briefingBadgeHitRects
            .filter { $0.rect.insetBy(dx: -10, dy: -10).contains(point) }
            .min { hypot($0.rect.midX - point.x, $0.rect.midY - point.y) < hypot($1.rect.midX - point.x, $1.rect.midY - point.y) }?
            .airport
    }

    private static let fgLabelFont = UIFont.monospacedSystemFont(ofSize: 10.0, weight: .bold)
    private static let haloBgColor = UIColor(PadTheme.background).withAlphaComponent(0.95)
    private static let cachedHaloOffsets: [(CGFloat, CGFloat)] = [
        (-1.3, 0.0), (1.3, 0.0), (0.0, -1.3), (0.0, 1.3), (-0.9, -0.9), (0.9, 0.9),
    ]

    private struct LabelSpriteKey: Hashable {
        let text: String
        let symbol: String?
        let sizeTenths: Int
        let rgba: UInt32
        let isOnPlate: Bool
    }

    private struct TextSizeKey: Hashable {
        let text: String
        let sizeTenths: Int
    }

    private struct CachedLabelSprite {
        let image: UIImage
        let logicalSize: CGSize
        let textSize: CGSize
    }

    private var fontCache: [Int: UIFont] = [100: fgLabelFont]
    private var textSizeCache: [TextSizeKey: CGSize] = [:]
    private var labelSpriteCache: [LabelSpriteKey: CachedLabelSprite] = [:]
    private var cachedSpriteScale: CGFloat = 0.0
    private var isLiveResizing = false
    private var lastLayoutBoundsSize: CGSize = .zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        isOpaque = false
        backgroundColor = .clear
        clearsContextBeforeDrawing = false
        layer.drawsAsynchronously = true
        isUserInteractionEnabled = false
        contentMode = .redraw
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        nil
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let size = bounds.size
        if abs(size.width - lastLayoutBoundsSize.width) > 0.25
            || abs(size.height - lastLayoutBoundsSize.height) > 0.25 {
            lastLayoutBoundsSize = size
            setLiveResizing(true)
            if snapshot != nil || hadDrawnContent {
                setNeedsDisplay()
            }
        }
    }

    /// Disables off-thread CoreAnimation backing rasterization during active window/orientation
    /// resizes so vector traffic, labels, and route overlays stay locked to the Metal transaction.
    func setLiveResizing(_ active: Bool) {
        guard isLiveResizing != active else { return }
        isLiveResizing = active
        layer.drawsAsynchronously = !active
    }

    var hasDrawnContent: Bool { hadDrawnContent }

    func renderSynchronously(snapshot: PadTrafficRenderSnapshot?, forceImmediateDisplay: Bool = false) {
        if snapshot == nil, !hadDrawnContent {
            self.snapshot = nil
            return
        }
        self.snapshot = snapshot
        hadDrawnContent = (snapshot != nil)
        setNeedsDisplay()
        if forceImmediateDisplay || isLiveResizing {
            layer.displayIfNeeded()
        }
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else {
            return
        }
        ctx.clear(rect)
        guard let snapshot else {
            return
        }
        let size = bounds.size
        guard size.width > 1.0, size.height > 1.0 else { return }

        switch snapshot.mode {
        case let .orbit(effOrbit, clampedPitch):
            var lockedOrbit = effOrbit
            lockedOrbit.pitchDeg = clampedPitch
            if clampedPitch < 12.0 {
                drawOrbit2DPlanOverlay(in: ctx, size: size, snapshot: snapshot, orbit: lockedOrbit)
            } else {
                drawOrbit3DOverlay(in: ctx, size: size, snapshot: snapshot, orbit: lockedOrbit)
            }

        case let .svs(cam):
            drawSvsSixDofOverlay(in: ctx, size: size, snapshot: snapshot, cam: cam)
        }
    }

    // MARK: - SVS 6-DoF FPV / Chase

    private func drawSvsSixDofOverlay(
        in ctx: CGContext,
        size: CGSize,
        snapshot: PadTrafficRenderSnapshot,
        cam: SvsRenderedCamera
    ) {
        let frame = snapshot.frame
        let own = frame.ownship
        let focalPx = CGFloat((Double(size.height) * 0.5) / tan(cam.vFovRad * 0.5))
        let center = CGPoint(x: size.width * 0.5, y: size.height * 0.5)

        drawSvsLabels(
            in: ctx,
            size: size,
            snapshot: snapshot,
            cam: cam,
            focalPx: focalPx,
            center: center
        )
        drawSvsBriefingBadges(
            in: ctx,
            size: size,
            badges: snapshot.briefingBadges,
            selectedAirport: snapshot.briefingSelectedAirport,
            bodyRadiusM: snapshot.bodyRadiusM,
            cam: cam,
            focalPx: focalPx,
            center: center
        )

        if cam.chaseMode, own.gnssValid,
           let ownScreen = Self.projectEnuToScreen(
               enu: -cam.eyeOffsetFromOwnEnu,
               eyeRot: cam.eyeRot,
               focalPx: focalPx,
               center: center,
               viewport: size,
               minFwdMeters: 15.0
           ) {
            let groundZ = Float((cam.ownDemM ?? 0.0) - cam.ownAltM)
            let groundRelEnu = SIMD3<Float>(-cam.eyeOffsetFromOwnEnu.x, -cam.eyeOffsetFromOwnEnu.y, groundZ)
            let shadowScreen = Self.projectEnuToScreen(
                enu: groundRelEnu,
                eyeRot: cam.eyeRot,
                focalPx: focalPx,
                center: center,
                viewport: size,
                minFwdMeters: 15.0,
                clampMargin: -120.0
            )
            drawOwnship3DMarker(
                in: ctx,
                at: ownScreen,
                groundPt: shadowScreen,
                ownship: own,
                callsign: snapshot.ownshipCallsign
            )
        }

        guard snapshot.showTraffic, snapshot.isEarthWgs84 else { return }

        for target in frame.traffic where !target.ownshipShadow {
            let isDesignated = snapshot.designatedTrackId == target.trackId
            guard target.visibleInFilter || isDesignated else { continue }
            let relEnu = target.offsetEnuM - cam.eyeOffsetFromOwnEnu
            guard let screenPt = Self.projectEnuToScreen(
                enu: relEnu,
                eyeRot: cam.eyeRot,
                focalPx: focalPx,
                center: center,
                viewport: size
            ) else {
                continue
            }
            var leaderTipPt: CGPoint?
            if cam.chaseMode,
               simd_length(SIMD2<Float>(target.velocityEnuMps.x, target.velocityEnuMps.y)) >= 8.0,
               !target.onGround {
                let tipEnu = relEnu + target.velocityEnuMps * 45.0
                leaderTipPt = Self.projectEnuToScreen(
                    enu: tipEnu,
                    eyeRot: cam.eyeRot,
                    focalPx: focalPx,
                    center: center,
                    viewport: size,
                    clampMargin: -80.0
                )
            }
            drawWithTargetAlpha(in: ctx, active: target.active) {
                drawSvsTarget(
                    in: ctx,
                    at: screenPt,
                    groundShadowPt: nil,
                    velocityTipPt: leaderTipPt,
                    target: target,
                    isDesignated: isDesignated,
                    isMapMode: false
                )
            }
        }
    }

    // MARK: - Map 2D (`pitch < 12°` RTCA DO-317B Plan-View CDTI & Ownship)

    private func drawOrbit2DPlanOverlay(
        in ctx: CGContext,
        size: CGSize,
        snapshot: PadTrafficRenderSnapshot,
        orbit effOrbit: OrbitCameraState
    ) {
        let frame = snapshot.frame
        let projector = GlobeOrbitProjector(
            viewport: size,
            centerLatDeg: effOrbit.latitude,
            centerLonDeg: effOrbit.longitude,
            zoom: effOrbit.zoom,
            pitchDeg: effOrbit.pitchDeg,
            bearingDeg: effOrbit.bearingDeg,
            centerElevationM: effOrbit.centerElevationMeters,
            bodyRadiusM: snapshot.bodyRadiusM,
            globePose: effOrbit.globePose
        )
        let groundRefM = snapshot.terrain3DEnabled ? max(effOrbit.centerElevationMeters, 0.0) : 0.0

        drawOrbitLabels(
            in: ctx,
            projector: projector,
            zoom: effOrbit.zoom,
            groundRefM: groundRefM,
            snapshot: snapshot
        )

        var globeOccupiedPts: [CGPoint] = []
        let own = frame.ownship
        if let lat = own.latitudeDeg, let lon = own.longitudeDeg,
           (own.gnssValid || abs(lat) > 1e-4 || abs(lon) > 1e-4) {
            if let ownPt = projector.project(latDeg: lat, lonDeg: lon, elevationM: groundRefM, margin: -24.0) {
                globeOccupiedPts.append(ownPt)
                let gsKt = own.groundSpeedKt ?? 0.0
                let markHeading = OwnshipHeadingPolicy.headingForOwnshipMark(
                    ownship: own,
                    positionSource: .aircraft,
                    deviceHeadingDeg: nil,
                    deviceHeadingIsTrue: true
                )
                if own.gnssValid, gsKt >= 5.0,
                   let trackDeg = own.groundTrackTrueDeg,
                   trackDeg.isFinite {
                    let (tipLat, tipLon) = Self.offsetLatLon(
                        latDeg: lat,
                        lonDeg: lon,
                        bearingDeg: trackDeg,
                        distanceM: gsKt * 0.514444 * 60.0,
                        radiusM: projector.bodyRadiusM
                    )
                    if let tipPt = projector.project(latDeg: tipLat, lonDeg: tipLon, elevationM: groundRefM, margin: -180.0) {
                        let vec = UIBezierPath()
                        vec.move(to: ownPt)
                        vec.addLine(to: tipPt)
                        vec.lineCapStyle = .round
                        strokeWithHalo(
                            path: vec,
                            fgColor: UIColor(PadTheme.plan).withAlphaComponent(0.95),
                            fgWidth: 2.1,
                            haloColor: UIColor(PadTheme.background).withAlphaComponent(0.92),
                            haloWidth: 4.0,
                            dash: [6.0, 4.0]
                        )
                    }
                }
                drawOwnship2DIcon(
                    in: ctx,
                    at: ownPt,
                    headingRelRad: markHeading.map { CGFloat(($0.degrees - effOrbit.bearingDeg) * .pi / 180.0) },
                    gnssValid: own.gnssValid,
                    scaleProfile: snapshot.scaleProfile
                )
            }
        }

        guard snapshot.showTraffic, snapshot.isEarthWgs84 else { return }

        let isGlobeOverview = effOrbit.zoom < 4.5
        let orderedTraffic: [TrafficTarget] = if isGlobeOverview {
            frame.traffic
                .filter { !$0.ownshipShadow }
                .sorted { a, b in
                    let aDes = snapshot.designatedTrackId == a.trackId
                    let bDes = snapshot.designatedTrackId == b.trackId
                    if aDes != bDes { return aDes }
                    if a.threat != b.threat { return a.threat > b.threat }
                    return a.trackId < b.trackId
                }
        } else {
            frame.traffic.filter { !$0.ownshipShadow }
        }

        for target in orderedTraffic {
            let isDesignated = snapshot.designatedTrackId == target.trackId
            guard target.visibleInFilter || isDesignated else { continue }
            guard let pt = projector.project(
                latDeg: target.latitudeDeg,
                lonDeg: target.longitudeDeg,
                elevationM: groundRefM
            ) else {
                continue
            }
            if isGlobeOverview {
                if !isDesignated, target.threat < .resolutionAdvisory,
                   globeOccupiedPts.contains(where: { hypot(pt.x - $0.x, pt.y - $0.y) < 26.0 }) {
                    continue
                }
                globeOccupiedPts.append(pt)
            }
            let ve = Double(target.velocityEnuMps.x)
            let vn = Double(target.velocityEnuMps.y)
            let speedMps = hypot(ve, vn)
            let hasDirection = target.trackTrueDeg != nil || speedMps >= 3.0
            let trkDeg: Double = if let trk = target.trackTrueDeg {
                Double(trk)
            } else if speedMps >= 3.0 {
                (atan2(ve, vn) * 180.0 / .pi + 360.0).truncatingRemainder(dividingBy: 360.0)
            } else {
                0.0
            }
            var tipPt: CGPoint?
            if !isGlobeOverview, speedMps >= 8.0, !target.onGround {
                let (tLat, tLon) = Self.offsetLatLon(
                    latDeg: target.latitudeDeg,
                    lonDeg: target.longitudeDeg,
                    bearingDeg: trkDeg,
                    distanceM: max(speedMps * 60.0, 40.0),
                    radiusM: projector.bodyRadiusM
                )
                tipPt = projector.project(latDeg: tLat, lonDeg: tLon, elevationM: groundRefM, margin: -180.0)
            }
            let relBrgRad = CGFloat((trkDeg - effOrbit.bearingDeg) * .pi / 180.0)
            drawWithTargetAlpha(in: ctx, active: target.active) {
                drawCdti2DTarget(
                    at: pt,
                    velocityTipPt: tipPt,
                    target: target,
                    hasDirection: hasDirection,
                    relBearingRad: relBrgRad,
                    zoom: effOrbit.zoom,
                    isDesignated: isDesignated,
                    suppressLabels: isGlobeOverview && !isDesignated,
                    scaleProfile: snapshot.scaleProfile
                )
            }
        }
    }

    // MARK: - Map 3D (`pitch >= 12°..82°` Vertical-Perspective Globe Camera)

    private func drawOrbit3DOverlay(
        in ctx: CGContext,
        size: CGSize,
        snapshot: PadTrafficRenderSnapshot,
        orbit effOrbit: OrbitCameraState
    ) {
        let frame = snapshot.frame
        let clampedPitch = min(max(effOrbit.pitchDeg, 0.0), 85.0)
        let altBlend = min(max((clampedPitch - 12.0) / 10.0, 0.0), 1.0)
        let projector = GlobeOrbitProjector(
            viewport: size,
            centerLatDeg: effOrbit.latitude,
            centerLonDeg: effOrbit.longitude,
            zoom: effOrbit.zoom,
            pitchDeg: clampedPitch,
            bearingDeg: effOrbit.bearingDeg,
            centerElevationM: effOrbit.centerElevationMeters,
            bodyRadiusM: snapshot.bodyRadiusM,
            globePose: effOrbit.globePose
        )
        let groundRefM = snapshot.terrain3DEnabled ? max(effOrbit.centerElevationMeters, 0.0) : 0.0

        drawOrbitLabels(
            in: ctx,
            projector: projector,
            zoom: effOrbit.zoom,
            groundRefM: groundRefM,
            snapshot: snapshot
        )

        var globeOccupiedPts: [CGPoint] = []
        let own = frame.ownship
        if own.gnssValid, let lat = own.latitudeDeg, let lon = own.longitudeDeg {
            let ownAltM = max(own.cameraHeightM ?? groundRefM, groundRefM + 2.0)
            let ownRenderAltM = groundRefM + (ownAltM - groundRefM) * altBlend
            if let ownPt = projector.project(latDeg: lat, lonDeg: lon, elevationM: ownRenderAltM) {
                globeOccupiedPts.append(ownPt)
                let groundPt = projector.project(latDeg: lat, lonDeg: lon, elevationM: groundRefM, margin: -160.0)
                if let gsKt = own.groundSpeedKt, gsKt >= 5.0,
                   let trkDeg = own.groundTrackTrueDeg ?? own.trueHeadingDeg {
                    let distM = gsKt * 0.514444 * 60.0
                    let (tipLat, tipLon) = Self.offsetLatLon(
                        latDeg: lat,
                        lonDeg: lon,
                        bearingDeg: trkDeg,
                        distanceM: distM,
                        radiusM: projector.bodyRadiusM
                    )
                    if let tipPt = projector.project(latDeg: tipLat, lonDeg: tipLon, elevationM: ownRenderAltM, margin: -160.0) {
                        let vec = UIBezierPath()
                        vec.move(to: ownPt)
                        vec.addLine(to: tipPt)
                        vec.lineCapStyle = .round
                        strokeWithHalo(
                            path: vec,
                            fgColor: UIColor(PadTheme.plan).withAlphaComponent(0.95),
                            fgWidth: 2.1,
                            haloColor: UIColor(PadTheme.background).withAlphaComponent(0.90),
                            haloWidth: 4.0,
                            dash: [6.0, 4.0]
                        )
                    }
                }
                drawOwnship3DMarker(
                    in: ctx,
                    at: ownPt,
                    groundPt: groundPt,
                    ownship: own,
                    callsign: snapshot.ownshipCallsign
                )
            }
        }

        guard snapshot.showTraffic, snapshot.isEarthWgs84 else { return }

        let isGlobeOverview = effOrbit.zoom < 4.5
        let orderedTraffic: [TrafficTarget] = if isGlobeOverview {
            frame.traffic
                .filter { !$0.ownshipShadow }
                .sorted { a, b in
                    let aDes = snapshot.designatedTrackId == a.trackId
                    let bDes = snapshot.designatedTrackId == b.trackId
                    if aDes != bDes { return aDes }
                    if a.threat != b.threat { return a.threat > b.threat }
                    return a.trackId < b.trackId
                }
        } else {
            frame.traffic.filter { !$0.ownshipShadow }
        }

        for target in orderedTraffic {
            let isDesignated = snapshot.designatedTrackId == target.trackId
            guard target.visibleInFilter || isDesignated else { continue }
            let rawAltM = Double(max(target.altitudeMslM, Float(groundRefM + 8.0)))
            let altM = target.onGround ? rawAltM : (groundRefM + (rawAltM - groundRefM) * altBlend)
            guard let pt = projector.project(
                latDeg: target.latitudeDeg,
                lonDeg: target.longitudeDeg,
                elevationM: altM
            ) else {
                continue
            }
            if isGlobeOverview {
                if !isDesignated, target.threat < .resolutionAdvisory,
                   globeOccupiedPts.contains(where: { hypot(pt.x - $0.x, pt.y - $0.y) < 26.0 }) {
                    continue
                }
                globeOccupiedPts.append(pt)
            }
            let shadowPt: CGPoint? = (target.onGround || isGlobeOverview)
                ? nil
                : projector.project(
                    latDeg: target.latitudeDeg,
                    lonDeg: target.longitudeDeg,
                    elevationM: groundRefM,
                    margin: -160.0
                )

            let speedMps = hypot(Double(target.velocityEnuMps.x), Double(target.velocityEnuMps.y))
            var tipPt: CGPoint?
            if !isGlobeOverview, speedMps >= 8.0, !target.onGround {
                let trkDeg: Double = if let trk = target.trackTrueDeg {
                    Double(trk)
                } else {
                    (atan2(Double(target.velocityEnuMps.x), Double(target.velocityEnuMps.y)) * 180.0 / .pi + 360.0)
                        .truncatingRemainder(dividingBy: 360.0)
                }
                let (tLat, tLon) = Self.offsetLatLon(
                    latDeg: target.latitudeDeg,
                    lonDeg: target.longitudeDeg,
                    bearingDeg: trkDeg,
                    distanceM: speedMps * 45.0,
                    radiusM: projector.bodyRadiusM
                )
                tipPt = projector.project(latDeg: tLat, lonDeg: tLon, elevationM: altM, margin: -120.0)
            }

            drawWithTargetAlpha(in: ctx, active: target.active) {
                drawSvsTarget(
                    in: ctx,
                    at: pt,
                    groundShadowPt: shadowPt,
                    velocityTipPt: tipPt,
                    target: target,
                    isDesignated: isDesignated,
                    isMapMode: true,
                    suppressLabels: isGlobeOverview && !isDesignated
                )
            }
        }
    }

    // MARK: - Aviation Symbology Primitives

    private func drawOwnship2DIcon(
        in _: CGContext,
        at pt: CGPoint,
        headingRelRad: CGFloat?,
        gnssValid: Bool,
        scaleProfile: MapSymbologyScaleProfile
    ) {
        let halo = UIColor(PadTheme.background).withAlphaComponent(0.95)
        guard let headingRelRad else {
            // Honest orientation-neutral puck when aircraft position is known but heading is withheld.
            let r: CGFloat = 7.0 * CGFloat(scaleProfile.ownshipIconScale)
            let puck = UIBezierPath(ovalIn: CGRect(x: pt.x - r, y: pt.y - r, width: r * 2, height: r * 2))
            if gnssValid {
                halo.setStroke()
                puck.lineWidth = 3.4
                puck.stroke()
                UIColor(PadTheme.value).setFill()
                puck.fill()
                UIColor(PadTheme.commanded).setStroke()
                puck.lineWidth = 1.6
                puck.stroke()
            } else {
                UIColor(PadTheme.label).withAlphaComponent(0.85).setStroke()
                puck.lineWidth = 1.8
                puck.stroke()
                drawHaloLabel(text: "NO FIX", at: CGPoint(x: pt.x, y: pt.y + 18), size: 9.0, color: UIColor(PadTheme.caution))
            }
            return
        }

        let s: CGFloat = 14.5 * CGFloat(scaleProfile.ownshipIconScale)
        let localPts: [CGPoint] = [
            CGPoint(x: 0, y: -s * 1.12),
            CGPoint(x: s * 0.22, y: -s * 0.35),
            CGPoint(x: s * 1.05, y: s * 0.15),
            CGPoint(x: s * 1.05, y: s * 0.38),
            CGPoint(x: s * 0.22, y: s * 0.20),
            CGPoint(x: s * 0.16, y: s * 0.72),
            CGPoint(x: s * 0.46, y: s * 0.96),
            CGPoint(x: 0, y: s * 0.84),
            CGPoint(x: -s * 0.46, y: s * 0.96),
            CGPoint(x: -s * 0.16, y: s * 0.72),
            CGPoint(x: -s * 0.22, y: s * 0.20),
            CGPoint(x: -s * 1.05, y: s * 0.38),
            CGPoint(x: -s * 1.05, y: s * 0.15),
            CGPoint(x: -s * 0.22, y: -s * 0.35),
        ]
        let path = UIBezierPath()
        for (idx, p) in localPts.enumerated() {
            let rp = Self.rotatePoint(p, around: pt, radians: headingRelRad)
            if idx == 0 { path.move(to: rp) } else { path.addLine(to: rp) }
        }
        path.close()
        path.lineJoinStyle = .round

        if gnssValid {
            halo.setStroke()
            path.lineWidth = 3.6
            path.stroke()

            UIColor(PadTheme.value).setFill()
            path.fill()

            UIColor(PadTheme.commanded).setStroke()
            path.lineWidth = 1.4
            path.stroke()
        } else {
            let dashPattern: [CGFloat] = [3.0, 2.0]
            path.setLineDash(dashPattern, count: dashPattern.count, phase: 0)
            UIColor(PadTheme.label).withAlphaComponent(0.85).setStroke()
            path.lineWidth = 1.8
            path.stroke()
            drawHaloLabel(text: "NO FIX", at: CGPoint(x: pt.x, y: pt.y + 18), size: 9.0, color: UIColor(PadTheme.caution))
        }
    }

    private func drawCdti2DTarget(
        at pt: CGPoint,
        velocityTipPt: CGPoint?,
        target: TrafficTarget,
        hasDirection: Bool,
        relBearingRad: CGFloat,
        zoom: Double,
        isDesignated: Bool,
        suppressLabels: Bool = false,
        scaleProfile: MapSymbologyScaleProfile
    ) {
        let adapt = CGFloat(scaleProfile.adaptiveScale)
        let r: CGFloat = (target.onGround ? 7.4 : 9.6) * adapt
        let fgColor = Self.threatColor(for: target, fadedOwnshipShadow: true)
        let haloColor = UIColor(PadTheme.background).withAlphaComponent(0.95)

        if let vTip = velocityTipPt, hypot(vTip.x - pt.x, vTip.y - pt.y) > r + 4.0 {
            let dx = vTip.x - pt.x
            let dy = vTip.y - pt.y
            let dist = max(hypot(dx, dy), 1.0)
            let start = CGPoint(x: pt.x + (dx / dist) * (r * 1.1), y: pt.y + (dy / dist) * (r * 1.1))
            let vec = UIBezierPath()
            vec.move(to: start)
            vec.addLine(to: vTip)
            strokeWithHalo(
                path: vec,
                fgColor: fgColor.withAlphaComponent(0.92),
                fgWidth: 1.5,
                haloColor: haloColor,
                haloWidth: 3.2
            )
        }

        let symbolPath = hasDirection
            ? Self.chevronPath(at: pt, r: r, radians: relBearingRad)
            : Self.diamondPath(at: pt, r: r * 0.92)
        symbolPath.lineJoinStyle = .miter
        let isFilled = !target.ownshipShadow && (target.threat >= .proximate || target.onGround)
        if isFilled {
            haloColor.setStroke()
            symbolPath.lineWidth = 3.4
            symbolPath.stroke()
            fgColor.setFill()
            symbolPath.fill()
        } else {
            strokeWithHalo(path: symbolPath, fgColor: fgColor, fgWidth: 1.9, haloColor: haloColor, haloWidth: 4.0)
        }

        if !target.ownshipShadow, target.threat == .resolutionAdvisory {
            let sr = r * 1.45
            let box = UIBezierPath(rect: CGRect(x: pt.x - sr, y: pt.y - sr, width: sr * 2.0, height: sr * 2.0))
            strokeWithHalo(path: box, fgColor: UIColor(PadTheme.warning), fgWidth: 1.8, haloColor: haloColor, haloWidth: 3.2)
        } else if !target.ownshipShadow, target.threat == .trafficAdvisory || target.displayTier == .runwayOccupancyCandidate {
            let er = r * 1.48
            let ring = UIBezierPath(ovalIn: CGRect(x: pt.x - er, y: pt.y - er, width: er * 2.0, height: er * 2.0))
            strokeWithHalo(path: ring, fgColor: UIColor(PadTheme.caution), fgWidth: 1.7, haloColor: haloColor, haloWidth: 3.2)
        }

        if isDesignated {
            drawDesignationBrackets(at: pt, bracketRadius: r * 1.75, legLength: r * 0.55, haloColor: haloColor, fgWidth: 1.8, haloWidth: 3.4)
        }

        let arrow: String = switch target.verticalTrend {
        case .climbing: "↑"
        case .descending: "↓"
        case .level: ""
        }
        let fallbackAltStr = target.relAltitudeHundredsFt == 0
            ? "00\(arrow)"
            : String(format: "%+03d%@", target.relAltitudeHundredsFt, arrow)
        let altStr = target.altitudeTag.isEmpty ? fallbackAltStr : target.altitudeTag
        let above = target.relAltitudeHundredsFt >= 0
        let showCs = !target.ownshipShadow
            && (isDesignated || target.threat >= .proximate || target.displayTier == .runwayOccupancyCandidate || zoom >= 9.0)
            && !target.callsign.isEmpty
            && target.callsign != target.addressHex
        let row1Y = above ? (pt.y - r - 10.5 * adapt) : (pt.y + r + 10.5 * adapt)
        let row2Y = above ? (pt.y - r - 22.0 * adapt) : (pt.y + r + 22.0 * adapt)
        if !suppressLabels, (!target.onGround || target.displayTier == .runwayOccupancyCandidate) {
            drawHaloLabel(text: altStr, at: CGPoint(x: pt.x, y: row1Y), size: 11.4 * adapt, color: fgColor)
        }
        if !suppressLabels, showCs {
            let csY = target.onGround ? row1Y : row2Y
            drawHaloLabel(text: target.callsign, at: CGPoint(x: pt.x, y: csY), size: 10.2 * adapt, color: fgColor)
        }
    }

    private func drawOwnship3DMarker(
        in _: CGContext,
        at pt: CGPoint,
        groundPt: CGPoint?,
        ownship: OwnshipSnapshot,
        callsign: String
    ) {
        let halo = UIColor(PadTheme.background).withAlphaComponent(0.94)
        let cmdColor = UIColor(PadTheme.commanded)
        if let gPt = groundPt, hypot(gPt.x - pt.x, gPt.y - pt.y) > 8.0 {
            let stem = UIBezierPath()
            stem.move(to: pt)
            stem.addLine(to: gPt)
            let dashPattern: [CGFloat] = [3.0, 3.0]
            stem.setLineDash(dashPattern, count: dashPattern.count, phase: 0)
            cmdColor.withAlphaComponent(0.38).setStroke()
            stem.lineWidth = 1.5
            stem.stroke()
        }

        let wings = UIBezierPath()
        wings.move(to: CGPoint(x: pt.x - 16, y: pt.y))
        wings.addLine(to: CGPoint(x: pt.x - 5, y: pt.y))
        wings.addLine(to: CGPoint(x: pt.x, y: pt.y + 4.5))
        wings.addLine(to: CGPoint(x: pt.x + 5, y: pt.y))
        wings.addLine(to: CGPoint(x: pt.x + 16, y: pt.y))
        wings.move(to: CGPoint(x: pt.x, y: pt.y - 8))
        wings.addLine(to: CGPoint(x: pt.x, y: pt.y - 1))
        wings.lineCapStyle = .round
        wings.lineJoinStyle = .round
        strokeWithHalo(path: wings, fgColor: cmdColor, fgWidth: 2.4, haloColor: halo, haloWidth: 4.8)

        let tag = [callsign, ownship.mapAltitudeLabel].compactMap { $0 }
            .filter { !$0.isEmpty }.joined(separator: " · ")
        guard !tag.isEmpty else { return }
        drawHaloLabel(text: tag, at: CGPoint(x: pt.x, y: pt.y - 17), size: 10.0, color: cmdColor)
    }

    private func drawSvsTarget(
        in _: CGContext,
        at pt: CGPoint,
        groundShadowPt: CGPoint?,
        velocityTipPt: CGPoint?,
        target: TrafficTarget,
        isDesignated: Bool,
        isMapMode: Bool,
        suppressLabels: Bool = false
    ) {
        let rangeScale = CGFloat(min(max(3.2 / max(target.slantRangeNm, 0.8), 0.78), 1.42))
        let r: CGFloat = 9.0 * rangeScale
        let fgColor = Self.threatColor(for: target, fadedOwnshipShadow: false)
        let haloColor = UIColor(PadTheme.background).withAlphaComponent(0.94)

        if let gPt = groundShadowPt, hypot(gPt.x - pt.x, gPt.y - pt.y) > r + 4.0 {
            let stem = UIBezierPath()
            stem.move(to: CGPoint(x: pt.x, y: pt.y + r * 0.9))
            stem.addLine(to: gPt)
            fgColor.withAlphaComponent(0.28).setStroke()
            stem.lineWidth = 1.3
            stem.stroke()
        }

        if let vTip = velocityTipPt {
            let dx = vTip.x - pt.x
            let dy = vTip.y - pt.y
            let dist = hypot(dx, dy)
            if dist > r + 4.0 {
                let start = CGPoint(x: pt.x + (dx / dist) * (r * 1.15), y: pt.y + (dy / dist) * (r * 1.15))
                let vec = UIBezierPath()
                vec.move(to: start)
                vec.addLine(to: vTip)
                strokeWithHalo(
                    path: vec,
                    fgColor: fgColor.withAlphaComponent(0.90),
                    fgWidth: 1.7,
                    haloColor: haloColor,
                    haloWidth: 3.4
                )
            }
        }

        switch target.threat {
        case .resolutionAdvisory:
            let box = UIBezierPath(rect: CGRect(x: pt.x - r * 0.88, y: pt.y - r * 0.88, width: r * 1.76, height: r * 1.76))
            haloColor.setStroke()
            box.lineWidth = 3.4
            box.stroke()
            fgColor.setFill()
            box.fill()
        case .trafficAdvisory:
            let circle = UIBezierPath(ovalIn: CGRect(x: pt.x - r * 0.94, y: pt.y - r * 0.94, width: r * 1.88, height: r * 1.88))
            haloColor.setStroke()
            circle.lineWidth = 3.4
            circle.stroke()
            fgColor.setFill()
            circle.fill()
        case .proximate:
            let diamond = Self.diamondPath(at: pt, r: r)
            diamond.lineJoinStyle = .miter
            haloColor.setStroke()
            diamond.lineWidth = 3.4
            diamond.stroke()
            fgColor.setFill()
            diamond.fill()
        case .other:
            let diamond = Self.diamondPath(at: pt, r: r * 0.94)
            diamond.lineJoinStyle = .miter
            strokeWithHalo(path: diamond, fgColor: fgColor, fgWidth: 2.0, haloColor: haloColor, haloWidth: 4.2)
        }

        if isDesignated {
            drawDesignationBrackets(at: pt, bracketRadius: r * 1.55, legLength: r * 0.55, haloColor: haloColor, fgWidth: 1.9, haloWidth: 3.6)
        }

        let arrow: String = switch target.verticalTrend {
        case .climbing: "↑"
        case .descending: "↓"
        case .level: ""
        }
        let fallbackAltStr = target.relAltitudeHundredsFt == 0
            ? "00\(arrow)"
            : String(format: "%+03d%@", target.relAltitudeHundredsFt, arrow)
        let altStr = target.altitudeTag.isEmpty ? fallbackAltStr : target.altitudeTag
        let above = target.relAltitudeHundredsFt > 0
        let altY = above ? (pt.y - r - 9.5) : (pt.y + r + 9.5)
        if !suppressLabels, (!target.onGround || target.displayTier == .runwayOccupancyCandidate) {
            drawHaloLabel(text: altStr, at: CGPoint(x: pt.x, y: altY), size: 11.5, color: fgColor)
        }

        if !suppressLabels,
           (isDesignated || target.threat >= .proximate || isMapMode),
           !target.callsign.isEmpty,
           target.callsign != target.addressHex {
            let csY = above ? (pt.y + r + 9.5) : (pt.y - r - 9.5)
            drawHaloLabel(text: target.callsign, at: CGPoint(x: pt.x, y: csY), size: 9.8, color: fgColor)
        }
    }

    // MARK: - CoreGraphics Drawing Helpers

    private func drawWithTargetAlpha(in ctx: CGContext, active: Bool, _ body: () -> Void) {
        if active {
            body()
            return
        }
        ctx.saveGState()
        ctx.setAlpha(0.62)
        ctx.beginTransparencyLayer(auxiliaryInfo: nil)
        body()
        ctx.endTransparencyLayer()
        ctx.restoreGState()
    }

    private func strokeWithHalo(
        path: UIBezierPath,
        fgColor: UIColor,
        fgWidth: CGFloat,
        haloColor: UIColor,
        haloWidth: CGFloat,
        dash: [CGFloat]? = nil
    ) {
        if let dash {
            path.setLineDash(dash, count: dash.count, phase: 0)
        }
        haloColor.setStroke()
        path.lineWidth = haloWidth
        path.stroke()

        fgColor.setStroke()
        path.lineWidth = fgWidth
        path.stroke()
    }

    private func drawDesignationBrackets(
        at pt: CGPoint,
        bracketRadius b: CGFloat,
        legLength leg: CGFloat,
        haloColor: UIColor,
        fgWidth: CGFloat,
        haloWidth: CGFloat
    ) {
        let lock = UIBezierPath()
        for sx: CGFloat in [-1, 1] {
            for sy: CGFloat in [-1, 1] {
                let c = CGPoint(x: pt.x + sx * b, y: pt.y + sy * b)
                lock.move(to: CGPoint(x: pt.x + sx * (b - leg), y: c.y))
                lock.addLine(to: c)
                lock.addLine(to: CGPoint(x: c.x, y: pt.y + sy * (b - leg)))
            }
        }
        strokeWithHalo(
            path: lock,
            fgColor: UIColor(PadTheme.active),
            fgWidth: fgWidth,
            haloColor: haloColor,
            haloWidth: haloWidth
        )
    }

    private func cachedFont(forSize size: CGFloat) -> (font: UIFont, sizeTenths: Int) {
        let sizeTenths = Int((size * 10.0).rounded())
        if let cached = fontCache[sizeTenths] {
            return (cached, sizeTenths)
        }
        let font = UIFont.monospacedSystemFont(ofSize: CGFloat(sizeTenths) / 10.0, weight: .bold)
        if fontCache.count >= 64 {
            fontCache.removeAll(keepingCapacity: true)
            fontCache[100] = Self.fgLabelFont
        }
        fontCache[sizeTenths] = font
        return (font, sizeTenths)
    }

    private func cachedTextSize(text: String, size: CGFloat) -> CGSize {
        let (font, sizeTenths) = cachedFont(forSize: size)
        let key = TextSizeKey(text: text, sizeTenths: sizeTenths)
        if let cached = textSizeCache[key] {
            return cached
        }
        let measured = (text as NSString).size(withAttributes: [.font: font])
        if textSizeCache.count >= 512 {
            textSizeCache.removeAll(keepingCapacity: true)
        }
        textSizeCache[key] = measured
        return measured
    }

    private static func rgbaKey(for color: UIColor) -> UInt32 {
        var r: CGFloat = 0.0
        var g: CGFloat = 0.0
        var b: CGFloat = 0.0
        var a: CGFloat = 0.0
        if color.getRed(&r, green: &g, blue: &b, alpha: &a) {
            let ri = UInt32(min(max((r * 255.0).rounded(), 0.0), 255.0))
            let gi = UInt32(min(max((g * 255.0).rounded(), 0.0), 255.0))
            let bi = UInt32(min(max((b * 255.0).rounded(), 0.0), 255.0))
            let ai = UInt32(min(max((a * 255.0).rounded(), 0.0), 255.0))
            return (ri << 24) | (gi << 16) | (bi << 8) | ai
        }
        return UInt32(truncatingIfNeeded: color.hash)
    }

    /// Text with an SF Symbol in front of it, both in one color.
    private static func labelString(_ text: String, symbol: String?, font: UIFont, color: UIColor) -> NSAttributedString {
        let attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
        guard let symbol,
              let image = UIImage(systemName: symbol, withConfiguration: UIImage.SymbolConfiguration(font: font))
        else {
            return NSAttributedString(string: text, attributes: attributes)
        }
        let attachment = NSTextAttachment(image: image.withTintColor(color, renderingMode: .alwaysOriginal))
        attachment.bounds = CGRect(
            x: 0.0, y: (font.capHeight - image.size.height) * 0.5, width: image.size.width, height: image.size.height
        )
        let string = NSMutableAttributedString(attachment: attachment)
        string.append(NSAttributedString(string: " " + text, attributes: attributes))
        return string
    }

    private func drawHaloLabel(
        text: String,
        symbol: String? = nil,
        at pt: CGPoint,
        size: CGFloat,
        color: UIColor,
        isOnPlate: Bool = false
    ) {
        let scale = max(window?.screen.scale ?? contentScaleFactor, 1.0)
        if abs(cachedSpriteScale - scale) > 0.01 {
            labelSpriteCache.removeAll(keepingCapacity: true)
            cachedSpriteScale = scale
        }
        let (font, sizeTenths) = cachedFont(forSize: size)
        let key = LabelSpriteKey(
            text: text, symbol: symbol, sizeTenths: sizeTenths, rgba: Self.rgbaKey(for: color), isOnPlate: isOnPlate
        )
        let sprite: CachedLabelSprite
        if let cached = labelSpriteCache[key] {
            sprite = cached
        } else {
            let fgStr = Self.labelString(text, symbol: symbol, font: font, color: color)
            let haloStr = Self.labelString(text, symbol: symbol, font: font, color: Self.haloBgColor)
            let textSize = fgStr.size()

            let pad = CGSize(width: isOnPlate ? 6.0 : 2.0, height: 2.0)
            let logicalSize = CGSize(
                width: ceil(textSize.width) + pad.width * 2.0,
                height: ceil(textSize.height) + pad.height * 2.0
            )
            let format = UIGraphicsImageRendererFormat.default()
            format.opaque = false
            format.scale = scale
            let rendered = UIGraphicsImageRenderer(size: logicalSize, format: format).image { _ in
                if isOnPlate {
                    Self.haloBgColor.setFill()
                    UIBezierPath(roundedRect: CGRect(origin: .zero, size: logicalSize), cornerRadius: 5.0).fill()
                }
                for (dx, dy) in Self.cachedHaloOffsets {
                    haloStr.draw(at: CGPoint(x: pad.width + dx, y: pad.height + dy))
                }
                fgStr.draw(at: CGPoint(x: pad.width, y: pad.height))
            }
            sprite = CachedLabelSprite(image: rendered, logicalSize: logicalSize, textSize: textSize)
            if labelSpriteCache.count >= 256 {
                labelSpriteCache.removeAll(keepingCapacity: true)
            }
            labelSpriteCache[key] = sprite
        }
        sprite.image.draw(
            in: CGRect(
                x: pt.x - sprite.logicalSize.width * 0.5,
                y: pt.y - sprite.logicalSize.height * 0.5,
                width: sprite.logicalSize.width,
                height: sprite.logicalSize.height
            )
        )
    }

    private static func threatColor(for target: TrafficTarget, fadedOwnshipShadow: Bool) -> UIColor {
        if fadedOwnshipShadow && target.ownshipShadow {
            return UIColor(PadTheme.label).withAlphaComponent(0.65)
        }
        if target.displayTier == .runwayOccupancyCandidate {
            return UIColor(PadTheme.caution)
        }
        if target.onGround {
            return UIColor(PadTheme.label)
        }
        return switch target.threat {
        case .resolutionAdvisory: UIColor(PadTheme.warning)
        case .trafficAdvisory: UIColor(PadTheme.caution)
        case .proximate: UIColor(PadTheme.accent)
        case .other: UIColor(PadTheme.value)
        }
    }

    // MARK: - Synchronous Map & SVS Waypoint, Airport, and Planetary Labels

    private func drawOrbitLabels(
        in _: CGContext,
        projector: GlobeOrbitProjector,
        zoom: Double,
        groundRefM: Double,
        snapshot: PadTrafficRenderSnapshot
    ) {
        var placedLabelRects: [CGRect] = []
        var drawnRouteIdents = Set<String>()

        if let leg = snapshot.crossingPreview,
           let start = projector.project(
               latDeg: leg.latitudeDeg, lonDeg: leg.longitudeDeg, elevationM: groundRefM, margin: 14.0
           ) {
            let adapt = CGFloat(snapshot.scaleProfile.adaptiveScale)
            let labelPt = CGPoint(x: start.x, y: start.y - 17.0 * adapt)
            drawHaloLabel(text: leg.ident, at: labelPt, size: 12.0 * adapt, color: UIColor(PadTheme.commanded))
            placedLabelRects.append(labelCollisionRect(text: leg.ident, at: labelPt, size: 12.0 * adapt, padX: 6.0 * adapt, padY: 4.0 * adapt))
        }

        if snapshot.showRouteWaypoints {
            // Route polylines, KML trajectory, VTF dashed ray, rubber-band preview, and waypoint/fly-over
            // circles are all rendered in the native GPU OVERLAY_PASS (`PadTrackSceneBuilder`), below symbols.
            // Only crisp CoreGraphics text labels & distance badges are drawn here.
            if let vtf = snapshot.vtfApproachRay {
                let backBrg = (vtf.inboundCourseTrueDeg + 180.0).truncatingRemainder(dividingBy: 360.0)
                let (extLat, extLon) = Self.offsetLatLon(
                    latDeg: vtf.fafLatDeg,
                    lonDeg: vtf.fafLonDeg,
                    bearingDeg: backBrg,
                    distanceM: 5.0 * 1_852.0,
                    radiusM: snapshot.bodyRadiusM
                )
                if let p0 = projector.project(latDeg: extLat, lonDeg: extLon, elevationM: groundRefM, margin: -240.0),
                   let p1 = projector.project(latDeg: vtf.fafLatDeg, lonDeg: vtf.fafLonDeg, elevationM: groundRefM, margin: -240.0) {
                    let mid = CGPoint(x: (p0.x + p1.x) * 0.5, y: (p0.y + p1.y) * 0.5)
                    drawHaloLabel(text: "VTF \(String(format: "%03.0f°", vtf.inboundCourseTrueDeg))", at: CGPoint(x: mid.x, y: mid.y - 10), size: 9.5, color: UIColor(PadTheme.plan))
                }
            }

            if let rb = snapshot.rubberBandPreview {
                let dragElev = rb.dragElevationM ?? groundRefM
                if let pD = projector.project(latDeg: rb.dragLatDeg, lonDeg: rb.dragLonDeg, elevationM: dragElev, margin: -120.0) {
                    let leg1Nm = RouteLegMetrics.between(
                        lat1Deg: rb.fromLatDeg,
                        lon1Deg: rb.fromLonDeg,
                        lat2Deg: rb.dragLatDeg,
                        lon2Deg: rb.dragLonDeg,
                        radiusMeters: snapshot.bodyRadiusM
                    ).distanceNauticalMiles
                    let leg2Nm = RouteLegMetrics.between(
                        lat1Deg: rb.dragLatDeg,
                        lon1Deg: rb.dragLonDeg,
                        lat2Deg: rb.toLatDeg,
                        lon2Deg: rb.toLonDeg,
                        radiusMeters: snapshot.bodyRadiusM
                    ).distanceNauticalMiles
                    let metricsLabel = String(format: "%.1f + %.1f NM", leg1Nm, leg2Nm)
                    drawHaloLabel(text: metricsLabel, at: CGPoint(x: pD.x, y: pD.y - 22.0), size: 10.5, color: UIColor(PadTheme.commanded))
                }
            }

            for wp in snapshot.waypoints {
                let wpElevM = snapshot.terrain3DEnabled ? (wp.elevationM ?? 0.0) : 0.0
                guard let pt = projector.project(
                    latDeg: wp.latDeg,
                    lonDeg: wp.lonDeg,
                    elevationM: wpElevM,
                    margin: 14.0
                ) else {
                    continue
                }
                let adapt = CGFloat(snapshot.scaleProfile.adaptiveScale)

                let textColor: UIColor = wp.isActive
                    ? UIColor(PadTheme.plan)
                    : (wp.isPast ? UIColor(PadTheme.label) : UIColor(PadTheme.value))
                let skipNativeNavLabel = snapshot.isEarthWgs84
                    && snapshot.suppressCoalescedAirportLabels
                    && wp.hasNavdataSymbol
                    && zoom >= 5.2
                if !skipNativeNavLabel {
                    let labelSize = 12.0 * adapt
                    let labelPt = CGPoint(x: pt.x, y: pt.y - (wp.isFlyOver ? 20.0 : 17.0) * adapt)
                    drawHaloLabel(text: wp.ident, at: labelPt, size: labelSize, color: textColor)
                    placedLabelRects.append(labelCollisionRect(text: wp.ident, at: labelPt, size: labelSize, padX: 6.0 * adapt, padY: 4.0 * adapt))
                }
                drawnRouteIdents.insert(wp.ident)

                let subTagParts = [wp.altitudeTag, wp.turnBadge].filter { !$0.isEmpty }
                if !subTagParts.isEmpty {
                    let subStr = subTagParts.joined(separator: " ")
                    let subSize = 9.8 * adapt
                    let subPt = CGPoint(x: pt.x, y: pt.y + (wp.isFlyOver ? 17.5 : 14.5) * adapt)
                    let subRect = labelCollisionRect(text: subStr, at: subPt, size: subSize, padX: 5.0 * adapt, padY: 3.0 * adapt)
                    if !placedLabelRects.contains(where: { $0.intersects(subRect) }) {
                        drawHaloLabel(text: subStr, at: subPt, size: subSize, color: textColor.withAlphaComponent(0.92))
                        placedLabelRects.append(subRect)
                    }
                }
                if !wp.timeTag.isEmpty {
                    let below = (wp.isFlyOver ? 22.5 : 19.5) + (subTagParts.isEmpty ? 0.0 : 8.0)
                    let timePt = CGPoint(x: pt.x, y: pt.y + below * adapt)
                    let timeRect = labelCollisionRect(text: wp.timeTag, at: timePt, size: 11.0 * adapt, padX: 14.0 * adapt, padY: 3.0 * adapt)
                    drawHaloLabel(text: wp.timeTag, symbol: "clock", at: timePt, size: 11.0 * adapt, color: textColor, isOnPlate: true)
                    placedLabelRects.append(timeRect)
                }
            }
        }

        if snapshot.isEarthWgs84, snapshot.showAirportLabels, zoom >= 9.2 {
            if snapshot.suppressCoalescedAirportLabels {
                return
            }
            let coalesceAirportOnly = (zoom < 11.4)
            var seenAirportKeys = Set<String>()
            for anchor in snapshot.airportLabels {
                if coalesceAirportOnly {
                    guard !drawnRouteIdents.contains(anchor.groupKey),
                          seenAirportKeys.insert(anchor.groupKey).inserted else {
                        continue
                    }
                }
                let labelText = coalesceAirportOnly ? anchor.groupKey : anchor.text
                guard let pt = projector.project(
                    latDeg: anchor.latDeg,
                    lonDeg: anchor.lonDeg,
                    elevationM: groundRefM,
                    margin: 18.0
                ) else {
                    continue
                }
                let labelPt = CGPoint(x: pt.x, y: pt.y + 16.0)
                let fontSize: CGFloat = (anchor.isPriority && !coalesceAirportOnly) ? 12.5 : 11.0
                let rect = labelCollisionRect(text: labelText, at: labelPt, size: fontSize, padX: 7.0, padY: 4.0)
                guard !placedLabelRects.contains(where: { $0.intersects(rect) }) else { continue }
                let color = anchor.isPriority ? UIColor(PadTheme.commanded) : UIColor(PadTheme.value)
                drawHaloLabel(text: labelText, at: labelPt, size: fontSize, color: color)
                placedLabelRects.append(rect)
            }
        } else if !snapshot.isEarthWgs84, zoom <= 8.0 {
            for anchor in snapshot.planetaryLabels {
                guard let pt = projector.project(
                    latDeg: anchor.latDeg,
                    lonDeg: anchor.lonDeg,
                    elevationM: groundRefM,
                    margin: 18.0
                ) else {
                    continue
                }
                let rect = labelCollisionRect(text: anchor.text, at: pt, size: 12.5, padX: 8.0, padY: 4.0)
                guard !placedLabelRects.contains(where: { $0.intersects(rect) }) else { continue }
                drawHaloLabel(text: anchor.text, at: pt, size: 12.5, color: .white)
                placedLabelRects.append(rect)
            }
        }
    }

    private func drawSvsLabels(
        in _: CGContext,
        size: CGSize,
        snapshot: PadTrafficRenderSnapshot,
        cam: SvsRenderedCamera,
        focalPx: CGFloat,
        center: CGPoint
    ) {
        var placedLabelRects: [CGRect] = []
        var drawnRouteIdents = Set<String>()
        let groundAltM = cam.ownDemM ?? 0.0
        let haloColor = UIColor(PadTheme.background).withAlphaComponent(0.95)

        func relEnu(lat: Double, lon: Double, altM: Double) -> SIMD3<Float> {
            cam.enuFromEye(latDeg: lat, lonDeg: lon, altM: altM, bodyRadiusM: snapshot.bodyRadiusM)
        }

        if snapshot.showRouteWaypoints {
            for wp in snapshot.waypoints {
                let enu = relEnu(lat: wp.latDeg, lon: wp.lonDeg, altM: (wp.elevationM ?? groundAltM) + 6.0)
                let distSq = enu.x * enu.x + enu.y * enu.y
                guard distSq <= 111_120.0 * 111_120.0,
                      let pt = Self.projectEnuToScreen(
                          enu: enu,
                          eyeRot: cam.eyeRot,
                          focalPx: focalPx,
                          center: center,
                          viewport: size,
                          minFwdMeters: 80.0,
                          clampMargin: 24.0
                      ) else {
                    continue
                }
                let radius: CGFloat = wp.isActive ? 4.8 : 4.0
                let fillColor: UIColor = wp.isActive
                    ? UIColor(PadTheme.plan)
                    : (wp.isPast ? UIColor(PadTheme.disabled) : UIColor(PadTheme.commanded))
                if wp.isFlyOver {
                    let overflyR = radius + 3.4
                    let outerRing = UIBezierPath(ovalIn: CGRect(x: pt.x - overflyR, y: pt.y - overflyR, width: overflyR * 2.0, height: overflyR * 2.0))
                    strokeWithHalo(path: outerRing, fgColor: fillColor, fgWidth: 1.6, haloColor: haloColor, haloWidth: 3.0)
                }
                let dot = UIBezierPath(ovalIn: CGRect(x: pt.x - radius, y: pt.y - radius, width: radius * 2.0, height: radius * 2.0))
                haloColor.setStroke()
                dot.lineWidth = 2.0
                dot.stroke()
                fillColor.setFill()
                dot.fill()

                let labelPt = CGPoint(x: pt.x, y: pt.y - 13.5)
                let textColor: UIColor = wp.isActive ? UIColor(PadTheme.plan) : UIColor(PadTheme.value)
                drawHaloLabel(text: wp.ident, at: labelPt, size: 10.8, color: textColor)
                placedLabelRects.append(labelCollisionRect(text: wp.ident, at: labelPt, size: 10.8, padX: 6.0, padY: 4.0))
                if !wp.timeTag.isEmpty {
                    let timePt = CGPoint(x: pt.x, y: pt.y + 13.5)
                    drawHaloLabel(text: wp.timeTag, symbol: "clock", at: timePt, size: 10.8, color: textColor, isOnPlate: true)
                    placedLabelRects.append(labelCollisionRect(text: wp.timeTag, at: timePt, size: 10.8, padX: 14.0, padY: 3.0))
                }
                drawnRouteIdents.insert(wp.ident)
            }
        }

        if snapshot.isEarthWgs84, snapshot.showAirportLabels {
            let maxRangeSq: Float = 46_300.0 * 46_300.0
            let closeRangeSq: Float = 7_408.0 * 7_408.0
            let candidates: [(anchor: PadMapLabelAnchor, enu: SIMD3<Float>, distSq: Float)] = snapshot.airportLabels.compactMap { anchor in
                let enu = relEnu(lat: anchor.latDeg, lon: anchor.lonDeg, altM: groundAltM + 5.0)
                let distSq = enu.x * enu.x + enu.y * enu.y
                guard distSq <= maxRangeSq else { return nil }
                return (anchor, enu, distSq)
            }.sorted { a, b in
                if a.anchor.isPriority != b.anchor.isPriority {
                    return a.anchor.isPriority && !b.anchor.isPriority
                }
                if abs(a.distSq - b.distSq) > 100.0 {
                    return a.distSq < b.distSq
                }
                return a.anchor.text < b.anchor.text
            }

            var seenAirports = Set<String>()
            for item in candidates {
                let coalesce = item.distSq > closeRangeSq
                if coalesce {
                    guard !drawnRouteIdents.contains(item.anchor.groupKey),
                          seenAirports.insert(item.anchor.groupKey).inserted else {
                        continue
                    }
                }
                let labelText = coalesce ? item.anchor.groupKey : item.anchor.text
                guard let pt = Self.projectEnuToScreen(
                    enu: item.enu,
                    eyeRot: cam.eyeRot,
                    focalPx: focalPx,
                    center: center,
                    viewport: size,
                    minFwdMeters: 120.0,
                    clampMargin: 28.0
                ) else {
                    continue
                }
                let rect = labelCollisionRect(text: labelText, at: pt, size: 11.0, padX: 7.0, padY: 4.0)
                guard !placedLabelRects.contains(where: { $0.intersects(rect) }) else { continue }
                let color = item.anchor.isPriority ? UIColor(PadTheme.commanded) : UIColor(PadTheme.value)
                drawHaloLabel(text: labelText, at: pt, size: 11.0, color: color)
                placedLabelRects.append(rect)
            }
        }
    }

    /// Briefing badges standing over airports in the SVS: a full tag with the count (and the worst
    /// item's line when close), a smaller tag farther out, a colour dot beyond. Drawn here and not
    /// by the map renderer, whose SVS symbol distance limit (12 km) would hide most airports.
    private func drawSvsBriefingBadges(
        in ctx: CGContext,
        size: CGSize,
        badges: [BriefingAirportBadge],
        selectedAirport: String?,
        bodyRadiusM: Double,
        cam: SvsRenderedCamera,
        focalPx: CGFloat,
        center: CGPoint
    ) {
        briefingBadgeHitRects = []
        guard !badges.isEmpty else { return }
        let groundAltM = cam.ownDemM ?? 0.0
        let fullRangeM: Float = 15_000
        let tagRangeM: Float = 90_000
        let dotRangeM: Float = 180_000

        var placed: [(badge: BriefingAirportBadge, pt: CGPoint, dist: Float)] = []
        for badge in badges {
            // The tag stands 60 m above the airport so it clears the runway labels.
            let enu = cam.enuFromEye(
                latDeg: badge.latitudeDeg, lonDeg: badge.longitudeDeg, altM: groundAltM + 60.0,
                bodyRadiusM: bodyRadiusM
            )
            let dist = (enu.x * enu.x + enu.y * enu.y).squareRoot()
            guard dist <= dotRangeM,
                  let pt = Self.projectEnuToScreen(
                      enu: enu,
                      eyeRot: cam.eyeRot,
                      focalPx: focalPx,
                      center: center,
                      viewport: size,
                      minFwdMeters: 60.0,
                      clampMargin: -40.0
                  ) else { continue }
            placed.append((badge, pt, dist))
        }
        // Far first, so nearer and worse tags end on top.
        placed.sort { a, b in
            if a.badge.severity != b.badge.severity { return a.badge.severity > b.badge.severity }
            return a.dist > b.dist
        }
        for item in placed {
            // Tag body sits above the tip; dots are small. Generous rects make the tap easy.
            let hit = item.dist > tagRangeM
                ? CGRect(x: item.pt.x - 14, y: item.pt.y - 14, width: 28, height: 28)
                : CGRect(x: item.pt.x - 30, y: item.pt.y - 44, width: 60, height: 48)
            briefingBadgeHitRects.append((item.badge.airport, hit))
            let color = Self.briefingColor(item.badge.severity)
            if item.dist > tagRangeM {
                ctx.setFillColor(color.cgColor)
                ctx.setStrokeColor(UIColor(PadTheme.background).cgColor)
                ctx.setLineWidth(1.5)
                let r: CGFloat = 4.5
                let dot = CGRect(x: item.pt.x - r, y: item.pt.y - r, width: 2 * r, height: 2 * r)
                ctx.fillEllipse(in: dot)
                ctx.strokeEllipse(in: dot)
                continue
            }
            if let selectedAirport, BriefingGeoJsonBuilder.airportKey(item.badge.airport) == selectedAirport {
                // Selection ring around the tag (screen space, so it never lies on the terrain).
                let r: CGFloat = item.dist <= tagRangeM ? 26 : 12
                let center = CGPoint(x: item.pt.x, y: item.pt.y - (item.dist <= tagRangeM ? 18 : 0))
                ctx.setStrokeColor(UIColor(PadTheme.commanded).cgColor)
                ctx.setLineWidth(3)
                ctx.strokeEllipse(in: CGRect(x: center.x - r, y: center.y - r, width: 2 * r, height: 2 * r))
            }
            let near = item.dist <= fullRangeM
            Self.drawBriefingTag(
                in: ctx,
                badge: item.badge,
                tip: item.pt,
                scale: near ? 1.0 : 0.78,
                color: color,
                showLabel: near || item.badge.severity == .warning
            )
        }
    }

    static func briefingColor(_ severity: BriefingSeverity) -> UIColor {
        switch severity {
        case .warning: UIColor(PadTheme.warning)
        case .caution: UIColor(PadTheme.caution)
        default: UIColor(red: 0.55, green: 0.60, blue: 0.68, alpha: 1)
        }
    }

    /// The same tag as the 2D map's `brief` sprite (`BriefingBadgeLayout`), pointer tip on the airport.
    static func drawBriefingTag(
        in ctx: CGContext,
        badge: BriefingAirportBadge,
        tip: CGPoint,
        scale k: CGFloat,
        color _: UIColor,
        showLabel: Bool
    ) {
        var layout = BriefingBadgeLayout(attention: badge.attentionCount, other: badge.otherCount, ddntm: badge.hasDdntm)
        layout.scale = k
        let origin = CGPoint(x: tip.x - layout.tip.x, y: tip.y - layout.tip.y)
        layout.draw(in: ctx, origin: origin, severity: badge.severity.rawValue)
        let body = CGRect(x: origin.x, y: origin.y, width: layout.size.width, height: layout.tip.y - 6 * k)

        guard showLabel, let label = badge.label else { return }
        let labelFont = UIFont.systemFont(ofSize: 13 * k, weight: .bold)
        let labelColor: UIColor = switch badge.severity {
        case .warning: UIColor(red: 1.0, green: 0.54, blue: 0.50, alpha: 1)
        case .caution: UIColor(red: 1.0, green: 0.78, blue: 0.34, alpha: 1)
        default: UIColor(red: 0.84, green: 0.86, blue: 0.89, alpha: 1)
        }
        let labelSize = (label as NSString).size(withAttributes: [.font: labelFont])
        let labelOrigin = CGPoint(x: body.maxX + 2 * k, y: body.midY - labelSize.height / 2)
        let halo: [NSAttributedString.Key: Any] = [
            .font: labelFont,
            .strokeColor: UIColor(PadTheme.background),
            .strokeWidth: 8.0,
        ]
        (label as NSString).draw(at: labelOrigin, withAttributes: halo)
        (label as NSString).draw(at: labelOrigin, withAttributes: [.font: labelFont, .foregroundColor: labelColor])
    }

    private func labelCollisionRect(
        text: String,
        at pt: CGPoint,
        size: CGFloat,
        padX: CGFloat,
        padY: CGFloat
    ) -> CGRect {
        let textSize = cachedTextSize(text: text, size: size)
        return CGRect(
            x: pt.x - textSize.width * 0.5 - padX,
            y: pt.y - textSize.height * 0.5 - padY,
            width: textSize.width + padX * 2.0,
            height: textSize.height + padY * 2.0
        )
    }

    // MARK: - Projection & Symbology Primitives

    private static func projectEnuToScreen(
        enu: SIMD3<Float>,
        eyeRot: simd_float3x3,
        focalPx: CGFloat,
        center: CGPoint,
        viewport: CGSize,
        minFwdMeters: Float = 25.0,
        clampMargin: CGFloat = 24.0
    ) -> CGPoint? {
        let camRight = simd_dot(eyeRot.columns.0, enu)
        let camUp = simd_dot(eyeRot.columns.1, enu)
        let fwdCam = -simd_dot(eyeRot.columns.2, enu)
        guard fwdCam > minFwdMeters else { return nil }

        let sx = center.x + CGFloat(camRight / fwdCam) * focalPx
        let syScreen = center.y - CGFloat(camUp / fwdCam) * focalPx
        guard sx >= clampMargin, sx <= viewport.width - clampMargin,
              syScreen >= clampMargin, syScreen <= viewport.height - clampMargin else {
            return nil
        }
        return CGPoint(x: sx, y: syScreen)
    }

    private static func rotatePoint(_ offset: CGPoint, around origin: CGPoint, radians: CGFloat) -> CGPoint {
        let c = cos(radians)
        let s = sin(radians)
        return CGPoint(
            x: origin.x + offset.x * c - offset.y * s,
            y: origin.y + offset.x * s + offset.y * c
        )
    }

    private static func chevronPath(at pt: CGPoint, r: CGFloat, radians: CGFloat) -> UIBezierPath {
        let localPts = [
            CGPoint(x: 0, y: -r * 1.15),
            CGPoint(x: r * 0.78, y: r * 0.85),
            CGPoint(x: 0, y: r * 0.34),
            CGPoint(x: -r * 0.78, y: r * 0.85),
        ]
        let p = UIBezierPath()
        for (idx, lp) in localPts.enumerated() {
            let rp = rotatePoint(lp, around: pt, radians: radians)
            if idx == 0 { p.move(to: rp) } else { p.addLine(to: rp) }
        }
        p.close()
        return p
    }

    private static func diamondPath(at pt: CGPoint, r: CGFloat) -> UIBezierPath {
        let p = UIBezierPath()
        p.move(to: CGPoint(x: pt.x, y: pt.y - r))
        p.addLine(to: CGPoint(x: pt.x + r, y: pt.y))
        p.addLine(to: CGPoint(x: pt.x, y: pt.y + r))
        p.addLine(to: CGPoint(x: pt.x - r, y: pt.y))
        p.close()
        return p
    }

    static func offsetLatLon(
        latDeg: Double,
        lonDeg: Double,
        bearingDeg: Double,
        distanceM: Double,
        radiusM: Double
    ) -> (Double, Double) {
        FlightPlanRustBridge.destination(
            fromLatDeg: latDeg, fromLonDeg: lonDeg, bearingTrueDeg: bearingDeg,
            distanceMeters: distanceM, radiusMeters: radiusM
        )
    }
}

/// Exact 3D vertical-perspective projector matching `maplibre-rs`'s `GlobeCameraState::location_to_screen`.
struct GlobeOrbitProjector {
    let width: Double
    let height: Double
    let bodyRadiusM: Double
    let radiusPx: Double
    let targetScale: Double
    let cameraDistance: Double
    let centerLatRad: Double
    let centerLonRad: Double
    let bearingRad: Double
    let pitchRad: Double
    let globeOrient: simd_quatd?
    let globeTarget: SIMD3<Double>
    let horizonNormal: SIMD3<Double>
    let horizonOffset: Double

    private static let fovyRad: Double = 0.6435011087932844 // 2 * atan(1/3)
    private static let focalScale: Double = 3.0 // 1 / tan(fovyRad / 2)
    private static let mercatorLatLimit: Double = 85.051_128_779_806_59

    init(
        viewport: CGSize,
        centerLatDeg: Double,
        centerLonDeg: Double,
        zoom: Double,
        pitchDeg: Double,
        bearingDeg: Double,
        centerElevationM: Double,
        bodyRadiusM: Double,
        globePose: GlobeCameraPose? = nil
    ) {
        self.width = max(Double(viewport.width), 1.0)
        self.height = max(Double(viewport.height), 1.0)
        self.bodyRadiusM = max(bodyRadiusM, 1_000.0)
        self.targetScale = max(1.0 + centerElevationM / self.bodyRadiusM, 0.5)
        self.cameraDistance = 1.5 * self.height
        self.centerLatRad = centerLatDeg * .pi / 180.0
        self.centerLonRad = centerLonDeg * .pi / 180.0
        self.bearingRad = bearingDeg * .pi / 180.0
        self.pitchRad = pitchDeg * .pi / 180.0

        if let pose = globePose, pose.distanceMeters.isFinite, pose.distanceMeters > 0.0 {
            let distRadii = pose.distanceMeters / self.bodyRadiusM
            self.radiusPx = self.cameraDistance / max(distRadii, 1e-6)
            let q = simd_normalize(simd_quatd(
                ix: pose.orientX,
                iy: pose.orientY,
                iz: pose.orientZ,
                r: pose.orientW
            ))
            let t = simd_normalize(SIMD3<Double>(pose.targetX, pose.targetY, pose.targetZ))
            self.globeOrient = q
            self.globeTarget = t
            let eyeOffset = q.inverse.act(SIMD3<Double>(0.0, 0.0, distRadii))
            let eye = t * self.targetScale + eyeOffset
            let dist = max(simd_length(eye), 1.0001)
            let clipR = min(self.targetScale, 1.0)
            self.horizonNormal = eye / dist
            self.horizonOffset = -(clipR * clipR) / dist
        } else {
            let clampedLat = min(abs(centerLatDeg), Self.mercatorLatLimit)
            let parallelScale = max(cos(clampedLat * .pi / 180.0), 1e-4)
            self.radiusPx = (512.0 * pow(2.0, zoom)) / (2.0 * .pi * parallelScale)
            self.globeOrient = nil
            self.globeTarget = .zero

            // Eye position in unit-sphere space for horizon occlusion (`GlobeCameraState::camera_position`).
            var eye = SIMD3<Double>(0.0, 0.0, self.cameraDistance / max(self.radiusPx, 1e-6))
            eye = Self.rotX(eye, self.pitchRad)
            eye = Self.rotZ(eye, -self.bearingRad)
            eye.z += self.targetScale
            eye = Self.rotX(eye, -self.centerLatRad)
            eye = Self.rotY(eye, self.centerLonRad)
            let dist = max(simd_length(eye), 1.0001)
            let clipR = min(self.targetScale, 1.0)
            self.horizonNormal = eye / dist
            self.horizonOffset = -(clipR * clipR) / dist
        }
    }

    func project(
        latDeg: Double,
        lonDeg: Double,
        elevationM: Double,
        margin: CGFloat = 20.0
    ) -> CGPoint? {
        let lat = latDeg * .pi / 180.0
        let lon = lonDeg * .pi / 180.0
        let cosLat = cos(lat)
        let surface = SIMD3<Double>(sin(lon) * cosLat, sin(lat), cos(lon) * cosLat)
        guard simd_dot(horizonNormal, surface) + horizonOffset >= 0.0 else {
            return nil
        }

        let elevScale = max(1.0 + elevationM / bodyRadiusM, 0.2)
        var v: SIMD3<Double>
        if let q = globeOrient {
            let u = surface * (elevScale * radiusPx) - globeTarget * (targetScale * radiusPx)
            v = q.act(u)
            v.z -= cameraDistance
        } else {
            v = surface * (elevScale * radiusPx)
            v = Self.rotY(v, -centerLonRad)
            v = Self.rotX(v, centerLatRad)
            v.z -= radiusPx * targetScale
            v = Self.rotZ(v, bearingRad)
            v = Self.rotX(v, -pitchRad)
            v.z -= cameraDistance
        }

        let negZ = -v.z
        guard negZ > 0.5 else { return nil }
        let aspect = width / height
        let ndcX = (v.x * (Self.focalScale / aspect)) / negZ
        let ndcY = (v.y * Self.focalScale) / negZ
        let sx = CGFloat((ndcX * 0.5 + 0.5) * width)
        let sy = CGFloat((-ndcY * 0.5 + 0.5) * height)
        guard sx >= margin, sx <= CGFloat(width) - margin,
              sy >= margin, sy <= CGFloat(height) - margin else {
            return nil
        }
        return CGPoint(x: sx, y: sy)
    }

    private static func rotX(_ v: SIMD3<Double>, _ a: Double) -> SIMD3<Double> {
        let c = cos(a); let s = sin(a)
        return SIMD3<Double>(v.x, v.y * c - v.z * s, v.y * s + v.z * c)
    }

    private static func rotY(_ v: SIMD3<Double>, _ a: Double) -> SIMD3<Double> {
        let c = cos(a); let s = sin(a)
        return SIMD3<Double>(v.x * c + v.z * s, v.y, -v.x * s + v.z * c)
    }

    private static func rotZ(_ v: SIMD3<Double>, _ a: Double) -> SIMD3<Double> {
        let c = cos(a); let s = sin(a)
        return SIMD3<Double>(v.x * c - v.y * s, v.x * s + v.y * c, v.z)
    }

    static func clipSegment(_ a: CGPoint, _ b: CGPoint, to rect: CGRect) -> (CGPoint, CGPoint)? {
        let dx = b.x - a.x
        let dy = b.y - a.y
        var t0: CGFloat = 0.0
        var t1: CGFloat = 1.0

        func clipEdge(_ p: CGFloat, _ q: CGFloat) -> Bool {
            if abs(p) < 1e-6 {
                return q >= 0.0
            }
            let r = q / p
            if p < 0.0 {
                if r > t1 { return false }
                if r > t0 { t0 = r }
            } else {
                if r < t0 { return false }
                if r < t1 { t1 = r }
            }
            return true
        }

        guard clipEdge(-dx, a.x - rect.minX),
              clipEdge(dx, rect.maxX - a.x),
              clipEdge(-dy, a.y - rect.minY),
              clipEdge(dy, rect.maxY - a.y) else {
            return nil
        }
        return (
            CGPoint(x: a.x + t0 * dx, y: a.y + t0 * dy),
            CGPoint(x: a.x + t1 * dx, y: a.y + t1 * dy)
        )
    }
}
