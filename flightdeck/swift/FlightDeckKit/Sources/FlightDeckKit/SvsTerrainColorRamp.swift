import Foundation

/// Terrain shading modes for egocentric 6-DoF Synthetic Vision (`SVS`).
///
/// Per RTCA DO-315 / FAA AC 20-167B, certified SVS never drapes paper VFR sectionals by default;
/// instead it pairs natural hypsometric terrain relief with real-time TAWS relative-altitude hazard
/// coloring, or offers a pure relative-altitude TAWS mode.
public enum SvsTerrainColorMode: String, CaseIterable, Identifiable, Equatable, Sendable {
    /// Hypsometric elevation relief combined with TAWS caution/warning altitude bands (default).
    case reliefTaws = "Relief + TAWS"
    /// Pure TAWS relative-altitude terrain shading (`>2,000 ft` slate, `1,000–2,000 ft` green, amber, red).
    case relativeTaws = "Relative"
    /// Legacy opt-in mode keeping the active 2D map chart draped inside SVS.
    case mapChart = "Map Chart"

    public var id: String { rawValue }
}

/// Builds MapLibre `color-relief-color` elevation ramps implementing aviation SVS hypsometric
/// relief and TAWS relative-altitude hazard coloring.
public struct SvsTerrainColorRamp {
    public static let feetPerMeter: Double = 3.280839895
    /// Terrain within `1,000 ft` (`304.8 m`) below aircraft MSL enters TAWS Caution (Amber).
    public static let tawsCautionBelowM: Double = 304.8
    /// Terrain within `100 ft` (`30.48 m`) below or above aircraft MSL enters TAWS Warning (Red).
    public static let tawsWarningBelowM: Double = 30.48
    /// Pure relative mode greens terrain between `2,000 ft` and `1,000 ft` below aircraft MSL.
    public static let relativeGreenBelowM: Double = 609.6
    /// Low-AGL ground inhibit (`150 ft AGL`) avoids red washout during taxi, takeoff, and landing.
    public static let groundInhibitAglM: Double = 45.72
    /// Even under low-AGL inhibit, rising terrain `>= 200 ft` above ownship still shows caution/warning.
    public static let groundObstacleWarnAboveM: Double = 60.96
    /// Quantize aircraft altitude into `15 m` (`~50 ft`) buckets so smooth climbs avoid drape churn.
    public static let altitudeQuantizationM: Double = 15.0

    private static let tawsAmberStartHex = "#d99b18"
    private static let tawsAmberPeakHex = "#f59e0b"
    private static let tawsRedStartHex = "#dc2626"
    private static let tawsRedPeakHex = "#991b1b"

    private static let hypsometricBase: [(elevationM: Double, r: Double, g: Double, b: Double)] = [
        (-500.0, 0x14, 0x3a, 0x66),
        (0.2, 0x14, 0x3a, 0x66),
        (1.0, 0x33, 0x59, 0x3a),
        (150.0, 0x3f, 0x67, 0x41),
        (450.0, 0x59, 0x75, 0x46),
        (900.0, 0x7c, 0x7d, 0x4f),
        (1500.0, 0x98, 0x7c, 0x52),
        (2300.0, 0x94, 0x69, 0x49),
        (3200.0, 0x7c, 0x65, 0x56),
        (4200.0, 0x8b, 0x88, 0x85),
        (5500.0, 0xc4, 0xcb, 0xd2),
    ]

    /// Quantizes aircraft MSL altitude to `15 m` (`~50 ft`) buckets; non-finite defaults to `300 m`.
    public static func quantizedAltitudeM(_ altitudeMslM: Double) -> Double {
        guard altitudeMslM.isFinite else { return 300.0 }
        let clamped = min(max(altitudeMslM, -450.0), 25_000.0)
        return (clamped / altitudeQuantizationM).rounded() * altitudeQuantizationM
    }

    /// Returns `true` when ownship is within `150 ft AGL` of loaded terrain elevation.
    public static func isGroundInhibited(
        ownshipAltitudeMslM: Double,
        ownshipGroundElevationM: Double?
    ) -> Bool {
        guard ownshipAltitudeMslM.isFinite,
              let groundM = ownshipGroundElevationM,
              groundM.isFinite else {
            return false
        }
        return (ownshipAltitudeMslM - groundM) < groundInhibitAglM
    }

    /// Computes a strictly ascending `(elevationM, #RRGGBB)` ramp for `color-relief-color`.
    public static func stops(
        mode: SvsTerrainColorMode,
        ownshipAltitudeMslM: Double,
        ownshipGroundElevationM: Double?
    ) -> [(elevationM: Double, hex: String)] {
        let ownAlt = quantizedAltitudeM(ownshipAltitudeMslM)
        let inhibited = isGroundInhibited(
            ownshipAltitudeMslM: ownshipAltitudeMslM,
            ownshipGroundElevationM: ownshipGroundElevationM
        )
        let effectiveMode: SvsTerrainColorMode = (mode == .mapChart) ? .reliefTaws : mode

        var raw: [(Double, String)] = []
        switch effectiveMode {
        case .reliefTaws, .mapChart:
            if inhibited {
                let cautionStart = ownAlt + groundObstacleWarnAboveM
                let transitionBase = cautionStart - 15.0
                for stop in hypsometricBase where stop.elevationM < transitionBase - 0.5 {
                    raw.append((stop.elevationM, hexString(stop.r, stop.g, stop.b)))
                }
                raw.append((transitionBase, hypsometricHex(at: transitionBase)))
                raw.append((cautionStart, tawsAmberStartHex))
                raw.append((ownAlt + 120.0, tawsAmberPeakHex))
                raw.append((ownAlt + 150.0, tawsRedStartHex))
                raw.append((ownAlt + 450.0, tawsRedPeakHex))
            } else {
                let cautionStart = ownAlt - tawsCautionBelowM
                let warnStart = ownAlt - tawsWarningBelowM
                let preCaution = cautionStart - 15.0
                for stop in hypsometricBase where stop.elevationM < preCaution - 0.5 {
                    raw.append((stop.elevationM, hexString(stop.r, stop.g, stop.b)))
                }
                raw.append((preCaution, hypsometricHex(at: preCaution)))
                raw.append((cautionStart, tawsAmberStartHex))
                raw.append((warnStart - 6.0, tawsAmberPeakHex))
                raw.append((warnStart, tawsRedStartHex))
                raw.append((ownAlt + 350.0, tawsRedPeakHex))
            }
        case .relativeTaws:
            if inhibited {
                let cautionStart = ownAlt + groundObstacleWarnAboveM
                let transitionBase = cautionStart - 15.0
                if transitionBase > 1.0 {
                    raw.append((-500.0, "#143a66"))
                    raw.append((0.2, "#143a66"))
                    raw.append((1.0, "#2c6a3e"))
                }
                raw.append((transitionBase, "#3a7d4a"))
                raw.append((cautionStart, tawsAmberStartHex))
                raw.append((ownAlt + 120.0, tawsAmberPeakHex))
                raw.append((ownAlt + 150.0, tawsRedStartHex))
                raw.append((ownAlt + 450.0, tawsRedPeakHex))
            } else {
                let greenStart = ownAlt - relativeGreenBelowM
                let cautionStart = ownAlt - tawsCautionBelowM
                let warnStart = ownAlt - tawsWarningBelowM
                let slateEnd = greenStart - 15.0
                if slateEnd > 1.0 {
                    raw.append((-500.0, "#143a66"))
                    raw.append((0.2, "#143a66"))
                    raw.append((1.0, "#202a36"))
                }
                raw.append((slateEnd, "#202a36"))
                raw.append((greenStart, "#2c6a3e"))
                raw.append((cautionStart - 8.0, "#3a7d4a"))
                raw.append((cautionStart, tawsAmberStartHex))
                raw.append((warnStart - 6.0, tawsAmberPeakHex))
                raw.append((warnStart, tawsRedStartHex))
                raw.append((ownAlt + 350.0, tawsRedPeakHex))
            }
        }

        return enforceStrictlyAscending(raw)
    }

    /// Computes a strictly ascending `(elevationM, #RRGGBB)` ramp for SVS 3D extruded buildings.
    /// Safe structures render in cool cockpit slate-blue (`#4f6378` -> `#7b93ab`), while roof
    /// and floor tiers encroaching within TAWS caution/warning altitude bands turn amber and red.
    public static func buildingStops(
        ownshipAltitudeMslM: Double,
        ownshipGroundElevationM: Double?
    ) -> [(elevationM: Double, hex: String)] {
        let ownAlt = quantizedAltitudeM(ownshipAltitudeMslM)
        let inhibited = isGroundInhibited(
            ownshipAltitudeMslM: ownshipAltitudeMslM,
            ownshipGroundElevationM: ownshipGroundElevationM
        )
        let safeLowHex = "#4f6378"
        let safeHighHex = "#7b93ab"

        var raw: [(Double, String)] = []
        if inhibited {
            let cautionStart = ownAlt + groundObstacleWarnAboveM
            raw.append((-500.0, safeLowHex))
            raw.append((cautionStart - 15.0, safeHighHex))
            raw.append((cautionStart, tawsAmberStartHex))
            raw.append((ownAlt + 120.0, tawsAmberPeakHex))
            raw.append((ownAlt + 150.0, tawsRedStartHex))
            raw.append((ownAlt + 450.0, "#ef4444"))
        } else {
            let cautionStart = ownAlt - tawsCautionBelowM
            let warnStart = ownAlt - tawsWarningBelowM
            raw.append((-500.0, safeLowHex))
            raw.append((cautionStart - 15.0, safeHighHex))
            raw.append((cautionStart, tawsAmberStartHex))
            raw.append((warnStart - 6.0, tawsAmberPeakHex))
            raw.append((warnStart, tawsRedStartHex))
            raw.append((ownAlt + 350.0, "#ef4444"))
        }
        return enforceStrictlyAscending(raw)
    }

    /// Returns a MapLibre `fill-extrusion-color` expression over `["elevation"]`.
    public static func buildingExpressionObject(
        ownshipAltitudeMslM: Double,
        ownshipGroundElevationM: Double?
    ) -> [Any] {
        let rampStops = buildingStops(
            ownshipAltitudeMslM: ownshipAltitudeMslM,
            ownshipGroundElevationM: ownshipGroundElevationM
        )
        return expressionArray(from: rampStops)
    }

    /// Serializes `buildingExpressionObject` to compact UTF-8 JSON for C FFI updates.
    public static func buildingExpressionJson(
        ownshipAltitudeMslM: Double,
        ownshipGroundElevationM: Double?
    ) -> String {
        serializeExpression(
            buildingExpressionObject(
                ownshipAltitudeMslM: ownshipAltitudeMslM,
                ownshipGroundElevationM: ownshipGroundElevationM
            ),
            fallback: "[\"interpolate\",[\"linear\"],[\"elevation\"],0,\"#4f6378\",3000,\"#7b93ab\"]"
        )
    }

    /// Returns a MapLibre style expression array (`["interpolate", ["linear"], ["elevation"], ...]`).
    public static func maplibreExpressionObject(
        mode: SvsTerrainColorMode,
        ownshipAltitudeMslM: Double,
        ownshipGroundElevationM: Double?
    ) -> [Any] {
        let rampStops = stops(
            mode: mode,
            ownshipAltitudeMslM: ownshipAltitudeMslM,
            ownshipGroundElevationM: ownshipGroundElevationM
        )
        return expressionArray(from: rampStops)
    }

    /// Serializes `maplibreExpressionObject` to compact UTF-8 JSON for C FFI style updates.
    public static func maplibreExpressionJson(
        mode: SvsTerrainColorMode,
        ownshipAltitudeMslM: Double,
        ownshipGroundElevationM: Double?
    ) -> String {
        serializeExpression(
            maplibreExpressionObject(
                mode: mode,
                ownshipAltitudeMslM: ownshipAltitudeMslM,
                ownshipGroundElevationM: ownshipGroundElevationM
            ),
            fallback: "[\"interpolate\",[\"linear\"],[\"elevation\"],0,\"#33593a\",3000,\"#987c52\"]"
        )
    }

    private static func expressionArray(from rampStops: [(elevationM: Double, hex: String)]) -> [Any] {
        var expr: [Any] = ["interpolate", ["linear"], ["elevation"]]
        expr.reserveCapacity(3 + rampStops.count * 2)
        for stop in rampStops {
            expr.append((stop.elevationM * 100.0).rounded() / 100.0)
            expr.append(stop.hex)
        }
        return expr
    }

    private static func serializeExpression(_ obj: [Any], fallback: String) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: obj),
              let text = String(data: data, encoding: .utf8) else {
            return fallback
        }
        return text
    }

    private static func enforceStrictlyAscending(_ raw: [(Double, String)]) -> [(elevationM: Double, hex: String)] {
        var out: [(elevationM: Double, hex: String)] = []
        out.reserveCapacity(min(raw.count, 64))
        for (elev, hex) in raw {
            guard elev.isFinite else { continue }
            if let last = out.last {
                let nextElev = elev > last.elevationM + 0.5 ? elev : last.elevationM + 0.5
                out.append((nextElev, hex))
            } else {
                out.append((elev, hex))
            }
            if out.count == 64 { break }
        }
        if out.count < 2 {
            return [(-500.0, "#143a66"), (5000.0, "#c4cbd2")]
        }
        return out
    }

    private static func hypsometricHex(at elevationM: Double) -> String {
        guard let first = hypsometricBase.first, let last = hypsometricBase.last else {
            return "#33593a"
        }
        if elevationM <= first.elevationM {
            return hexString(first.r, first.g, first.b)
        }
        if elevationM >= last.elevationM {
            return hexString(last.r, last.g, last.b)
        }
        for i in 1..<hypsometricBase.count {
            let a = hypsometricBase[i - 1]
            let b = hypsometricBase[i]
            if elevationM <= b.elevationM {
                let span = max(b.elevationM - a.elevationM, 1e-6)
                let t = min(max((elevationM - a.elevationM) / span, 0.0), 1.0)
                return hexString(
                    a.r + (b.r - a.r) * t,
                    a.g + (b.g - a.g) * t,
                    a.b + (b.b - a.b) * t
                )
            }
        }
        return hexString(last.r, last.g, last.b)
    }

    private static func hexString(_ r: Double, _ g: Double, _ b: Double) -> String {
        let ri = min(max(Int(r.rounded()), 0), 255)
        let gi = min(max(Int(g.rounded()), 0), 255)
        let bi = min(max(Int(b.rounded()), 0), 255)
        return String(format: "#%02x%02x%02x", ri, gi, bi)
    }
}
