import Foundation
import FlightDeckKit

private extension AvionicsRgb {
    func rgbaTuple(alpha: Float = 1.0) -> (Float, Float, Float, Float) {
        (Float(redUnit), Float(greenUnit), Float(blueUnit), alpha)
    }
}

/// Non-tiled geodesic / piecewise track geometry snapshot fed directly to `maplibre_visionos_set_tracks`.
struct PadTrackScene: Equatable {
    struct PolylineSpec: Equatable {
        let id: UInt64
        /// Tightly packed `[latDeg, lonDeg, altMeters, ...]`.
        let packedPoints: [Double]
        let pointCount: UInt32
        let altitudeMode: UInt32
        let interpolation: UInt32
        let color: [Float]
        let casingColor: [Float]
        let widthPx: Float
        let casingWidthPx: Float
        let dashPx: Float
        let gapPx: Float
        let dashPhasePx: Float
        let zOrder: Int32
    }

    struct MarkerSpec: Equatable {
        let id: UInt64
        let latitude: Double
        let longitude: Double
        let altitudeMeters: Double
        let altitudeMode: UInt32
        let radiusPx: Float
        let fillColor: [Float]
        let strokeColor: [Float]
        let strokeWidthPx: Float
        let outerRingRadiusPx: Float
        let zOrder: Int32
    }

    let polylines: [PolylineSpec]
    let markers: [MarkerSpec]

    var isEmpty: Bool {
        polylines.isEmpty && markers.isEmpty
    }

    /// Uploads this track scene across the `maplibre_visionos_set_tracks` C ABI (zero GeoJSON or drape churn).
    func apply(to mapPtr: OpaquePointer) {
        if isEmpty {
            maplibre_visionos_clear_tracks(mapPtr)
            return
        }

        // Flatten coordinate buffers so every C pointer remains valid for the entire `maplibre_visionos_set_tracks` call.
        var flatCoords: [Double] = []
        flatCoords.reserveCapacity(polylines.reduce(0) { $0 + $1.packedPoints.count })
        var offsets: [Int] = []
        offsets.reserveCapacity(polylines.count)
        for line in polylines {
            offsets.append(flatCoords.count)
            flatCoords.append(contentsOf: line.packedPoints)
        }

        let cMarkers: [MaplibreVisionOSTrackMarker] = markers.map { m in
            MaplibreVisionOSTrackMarker(
                id: m.id,
                latitude: m.latitude,
                longitude: m.longitude,
                altitude_meters: m.altitudeMeters,
                altitude_mode: m.altitudeMode,
                radius_px: m.radiusPx,
                fill_rgba: (m.fillColor[0], m.fillColor[1], m.fillColor[2], m.fillColor[3]),
                stroke_rgba: (m.strokeColor[0], m.strokeColor[1], m.strokeColor[2], m.strokeColor[3]),
                stroke_width_px: m.strokeWidthPx,
                outer_ring_radius_px: m.outerRingRadiusPx,
                z_order: m.zOrder
            )
        }

        flatCoords.withUnsafeBufferPointer { flatBuf in
            var cPolylines: [MaplibreVisionOSTrackPolyline] = []
            cPolylines.reserveCapacity(polylines.count)
            for (idx, line) in polylines.enumerated() {
                let color = line.color
                let casing = line.casingColor
                let basePtr = flatBuf.baseAddress?.advanced(by: offsets[idx])
                cPolylines.append(
                    MaplibreVisionOSTrackPolyline(
                        id: line.id,
                        points_lat_lon_alt: basePtr,
                        point_count: line.pointCount,
                        altitude_mode: line.altitudeMode,
                        interpolation: line.interpolation,
                        color_rgba: (color[0], color[1], color[2], color[3]),
                        casing_rgba: (casing[0], casing[1], casing[2], casing[3]),
                        width_px: line.widthPx,
                        casing_width_px: line.casingWidthPx,
                        dash_px: line.dashPx,
                        gap_px: line.gapPx,
                        dash_phase_px: line.dashPhasePx,
                        z_order: line.zOrder
                    )
                )
            }
            cPolylines.withUnsafeBufferPointer { lineBuf in
                cMarkers.withUnsafeBufferPointer { markerBuf in
                    maplibre_visionos_set_tracks(
                        mapPtr,
                        lineBuf.baseAddress,
                        UInt32(lineBuf.count),
                        markerBuf.baseAddress,
                        UInt32(markerBuf.count)
                    )
                }
            }
        }
    }
}

/// Pure builder converting authoritative `FlightPlanState`, KML playback, VTF approach ray,
/// and leg rubber-band previews into non-tiled native GPU track primitives (`OVERLAY_PASS`).
enum PadTrackSceneBuilder {
    private static let altClampToGround: UInt32 = 0
    private static let altClampToDatum: UInt32 = 1
    private static let altAbsoluteMeters: UInt32 = 2
    private static let interpGeodesic: UInt32 = 0
    private static let interpPiecewise: UInt32 = 1

    static func build(
        flightPlan: FlightPlanState,
        showRoute: Bool,
        vtfApproachRay: PadVtfApproachRay?,
        rubberBandPreview: PadRubberBandPreview?,
        isPreviewingTrack: Bool,
        kmlCoordinates: [SIMD3<Double>],
        bodyRadiusMeters: Double,
        scaleProfile: MapSymbologyScaleProfile
    ) -> PadTrackScene {
        guard showRoute else {
            return PadTrackScene(polylines: [], markers: [])
        }

        let adapt = Float(min(max(scaleProfile.adaptiveScale, 0.75), 1.6))
        let casingTuple = AvionicsColorSystem.background.rgbaTuple(alpha: 0.94)
        let casingRgba: [Float] = [casingTuple.0, casingTuple.1, casingTuple.2, casingTuple.3]
        let pastTuple = AvionicsColorSystem.disabled.rgbaTuple(alpha: 0.82)
        let commandedTuple = AvionicsColorSystem.commanded.rgbaTuple(alpha: 0.96)
        let activeTuple = AvionicsColorSystem.plan.rgbaTuple(alpha: 1.0)
        let whiteTuple = AvionicsColorSystem.value.rgbaTuple(alpha: 0.98)
        let pastRgba: [Float] = [pastTuple.0, pastTuple.1, pastTuple.2, pastTuple.3]
        let plannedRgba: [Float] = [whiteTuple.0, whiteTuple.1, whiteTuple.2, whiteTuple.3]
        let activeRgba: [Float] = [activeTuple.0, activeTuple.1, activeTuple.2, activeTuple.3]
        let commandedRgba: [Float] = [commandedTuple.0, commandedTuple.1, commandedTuple.2, commandedTuple.3]
        let whiteRgba: [Float] = plannedRgba

        var polylines: [PadTrackScene.PolylineSpec] = []
        var markers: [PadTrackScene.MarkerSpec] = []

        // 1. Optional KML / GPX replay track (Piecewise pre-sampled 3D or ground-clamped trajectory).
        if isPreviewingTrack, kmlCoordinates.count >= 2 {
            let strideStep = max(kmlCoordinates.count / 900, 1)
            var packed: [Double] = []
            var has3DAlt = false
            var idx = 0
            while idx < kmlCoordinates.count {
                let pt = kmlCoordinates[idx]
                packed.append(contentsOf: [pt.y, pt.x, pt.z])
                if abs(pt.z) > 5.0 { has3DAlt = true }
                idx += strideStep
            }
            if let last = kmlCoordinates.last,
               packed.count >= 3,
               (packed[packed.count - 3] != last.y || packed[packed.count - 2] != last.x) {
                packed.append(contentsOf: [last.y, last.x, last.z])
            }
            let count = UInt32(packed.count / 3)
            if count >= 2 {
                polylines.append(
                    PadTrackScene.PolylineSpec(
                        id: 0x4B4D_4C01,
                        packedPoints: packed,
                        pointCount: count,
                        altitudeMode: has3DAlt ? altAbsoluteMeters : altClampToGround,
                        interpolation: interpPiecewise,
                        color: plannedRgba,
                        casingColor: casingRgba,
                        widthPx: 3.4 * adapt,
                        casingWidthPx: 5.8 * adapt,
                        dashPx: 0.0,
                        gapPx: 0.0,
                        dashPhasePx: 0.0,
                        zOrder: 15
                    )
                )
            }
        }

        // 2. Direct-To PPOS origin leg if active waypoint is index 0 with explicit ownship origin.
        if let dtoFrom = flightPlan.directToOrigin,
           flightPlan.activeWaypointIndex == 0,
           let target = flightPlan.waypoints.first {
            polylines.append(
                PadTrackScene.PolylineSpec(
                    id: stableId("dto:\(dtoFrom.id.uuidString)->\(target.id.uuidString)"),
                    packedPoints: [
                        dtoFrom.latitudeDeg, dtoFrom.longitudeDeg, 0.0,
                        target.latitudeDeg, target.longitudeDeg, 0.0,
                    ],
                    pointCount: 2,
                    altitudeMode: altClampToGround,
                    interpolation: interpGeodesic,
                    color: activeRgba,
                    casingColor: casingRgba,
                    widthPx: 4.2 * adapt,
                    casingWidthPx: 6.8 * adapt,
                    dashPx: 0.0,
                    gapPx: 0.0,
                    dashPhasePx: 0.0,
                    zOrder: 30
                )
            )
        }

        // 3. Authoritative Flight Plan legs (`past`, `active`, `planned`, `missedApproach`).
        for leg in flightPlan.legs {
            let isDraggedLeg = rubberBandPreview.map { rb in
                (rb.fromWaypointId == leg.from.id && rb.toWaypointId == leg.to.id) || rb.legIndex == leg.fromIndex
            } ?? false

            let baseColor: [Float]
            let zOrder: Int32
            var coreWidth: Float = 3.6 * adapt
            var casingWidth: Float = 6.0 * adapt
            var dashPx: Float = 0.0
            var gapPx: Float = 0.0

            switch leg.role {
            case .past:
                baseColor = pastRgba
                coreWidth = 2.6 * adapt
                casingWidth = 4.8 * adapt
                zOrder = 10
            case .planned:
                baseColor = plannedRgba
                coreWidth = 3.8 * adapt
                casingWidth = 7.0 * adapt
                zOrder = 20
            case .active:
                baseColor = activeRgba
                coreWidth = 4.6 * adapt
                casingWidth = 7.8 * adapt
                zOrder = 30
            case .missedApproach:
                baseColor = plannedRgba
                coreWidth = 3.4 * adapt
                casingWidth = 6.4 * adapt
                dashPx = 10.0 * adapt
                gapPx = 6.0 * adapt
                zOrder = 25
            }

            let effectiveColor: [Float]
            let effectiveCasing: [Float]
            if isDraggedLeg {
                effectiveColor = [baseColor[0], baseColor[1], baseColor[2], 0.34]
                effectiveCasing = [casingRgba[0], casingRgba[1], casingRgba[2], 0.30]
                coreWidth = 2.2 * adapt
                casingWidth = 3.8 * adapt
                dashPx = 5.0 * adapt
                gapPx = 5.0 * adapt
            } else {
                effectiveColor = baseColor
                effectiveCasing = casingRgba
            }

            polylines.append(
                PadTrackScene.PolylineSpec(
                    id: stableId(leg.id),
                    packedPoints: [
                        leg.from.latitudeDeg, leg.from.longitudeDeg, 0.0,
                        leg.to.latitudeDeg, leg.to.longitudeDeg, 0.0,
                    ],
                    pointCount: 2,
                    altitudeMode: altClampToGround,
                    interpolation: interpGeodesic,
                    color: effectiveColor,
                    casingColor: effectiveCasing,
                    widthPx: coreWidth,
                    casingWidthPx: casingWidth,
                    dashPx: dashPx,
                    gapPx: gapPx,
                    dashPhasePx: 0.0,
                    zOrder: zOrder
                )
            )
        }

        // 4. Optional Vectors-to-Final (`VTF`) 5 NM extended final approach course ray.
        if let vtf = vtfApproachRay {
            let backBrg = (vtf.inboundCourseTrueDeg + 180.0).truncatingRemainder(dividingBy: 360.0)
            let ext = PadTrafficOverlayUIView.offsetLatLon(
                latDeg: vtf.fafLatDeg,
                lonDeg: vtf.fafLonDeg,
                bearingDeg: backBrg,
                distanceM: 5.0 * 1_852.0,
                radiusM: max(bodyRadiusMeters, 1_000.0)
            )
            polylines.append(
                PadTrackScene.PolylineSpec(
                    id: 0x5654_4601,
                    packedPoints: [
                        ext.0, ext.1, 0.0,
                        vtf.fafLatDeg, vtf.fafLonDeg, 0.0,
                    ],
                    pointCount: 2,
                    altitudeMode: altClampToGround,
                    interpolation: interpGeodesic,
                    color: [activeRgba[0], activeRgba[1], activeRgba[2], 0.92],
                    casingColor: casingRgba,
                    widthPx: 2.6 * adapt,
                    casingWidthPx: 4.8 * adapt,
                    dashPx: 7.0 * adapt,
                    gapPx: 5.0 * adapt,
                    dashPhasePx: 0.0,
                    zOrder: 28
                )
            )
        }

        // 5. Optional live leg click-and-drag rubber-band preview (`From -> Drag -> To` + handle).
        if let rb = rubberBandPreview {
            polylines.append(
                PadTrackScene.PolylineSpec(
                    id: 0x5242_4E44,
                    packedPoints: [
                        rb.fromLatDeg, rb.fromLonDeg, 0.0,
                        rb.dragLatDeg, rb.dragLonDeg, 0.0,
                        rb.toLatDeg, rb.toLonDeg, 0.0,
                    ],
                    pointCount: 3,
                    altitudeMode: altClampToGround,
                    interpolation: interpGeodesic,
                    color: commandedRgba,
                    casingColor: casingRgba,
                    widthPx: 3.6 * adapt,
                    casingWidthPx: 6.4 * adapt,
                    dashPx: 8.0 * adapt,
                    gapPx: 5.0 * adapt,
                    dashPhasePx: 0.0,
                    zOrder: 40
                )
            )
            markers.append(
                PadTrackScene.MarkerSpec(
                    id: 0x5242_4D4B,
                    latitude: rb.dragLatDeg,
                    longitude: rb.dragLonDeg,
                    altitudeMeters: 0.0,
                    altitudeMode: altClampToGround,
                    radiusPx: 6.5 * adapt,
                    fillColor: commandedRgba,
                    strokeColor: casingRgba,
                    strokeWidthPx: 2.2 * adapt,
                    outerRingRadiusPx: 11.0 * adapt,
                    zOrder: 60
                )
            )
        }

        // 6. Waypoint circles & fly-over rings rendered below map labels and above terrain/polylines.
        let clampedActive = flightPlan.waypoints.count >= 2
            ? min(max(flightPlan.activeWaypointIndex, 1), flightPlan.waypoints.count - 1)
            : max(flightPlan.activeWaypointIndex, 0)
        for (idx, wp) in flightPlan.waypoints.enumerated() {
            let isActive = (idx == flightPlan.activeWaypointIndex)
            let isPast = flightPlan.waypoints.count >= 2 && idx + 1 < clampedActive && !isActive
            let fill = isActive ? activeRgba : (isPast ? pastRgba : plannedRgba)
            let stroke = isActive ? whiteRgba : casingRgba
            let radius = Float(isActive ? 6.8 : (isPast ? 4.8 : 5.8)) * adapt
            let outerRing = (wp.turnType == .flyOver)
                ? (radius + 4.4 * adapt)
                : (isActive ? (radius + 3.6 * adapt) : 0.0)
            markers.append(
                PadTrackScene.MarkerSpec(
                    id: stableId(wp.id.uuidString),
                    latitude: wp.latitudeDeg,
                    longitude: wp.longitudeDeg,
                    altitudeMeters: 0.0,
                    altitudeMode: (abs(wp.latitudeDeg) > 85.0) ? altClampToDatum : altClampToGround,
                    radiusPx: radius,
                    fillColor: fill,
                    strokeColor: stroke,
                    strokeWidthPx: (isActive ? 2.2 : 2.4) * adapt,
                    outerRingRadiusPx: outerRing,
                    zOrder: isActive ? 55 : 50
                )
            )
        }

        return PadTrackScene(polylines: polylines, markers: markers)
    }

    private static func stableId(_ key: String) -> UInt64 {
        var h: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in key.utf8 {
            h ^= UInt64(byte)
            h = h &* 0x0100_0000_01b3
        }
        return h
    }
}
