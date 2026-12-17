import Foundation
import flightdeck_ffiFFI

/// Chart portrayal palette passed into Rust symbology classification.
public enum AeroChartStyleCode: UInt8, Sendable {
    case base = 0
    case vfrPaper = 1
    case ifrLow = 2
    case ifrHigh = 3
}

/// Primary view style preset controlling airport, airspace, and navdata portrayal rules.
public enum MapStylePreset: UInt8, Codable, CaseIterable, Sendable {
    case vfr = 0
    case ifrLow = 1
    case ifrHigh = 2
    case briefing = 3

    public var jsonKey: String {
        switch self {
        case .vfr: "vfr"
        case .ifrLow: "ifr_low"
        case .ifrHigh: "ifr_high"
        case .briefing: "briefing"
        }
    }

    public var shortLabel: String {
        switch self {
        case .vfr: "VFR"
        case .ifrLow: "IFR L"
        case .ifrHigh: "IFR H"
        case .briefing: "Brief"
        }
    }
}

/// Optional bounded user overrides layered atop a `MapStylePreset`.
public struct MapStyleOverridesModel: Codable, Equatable, Sendable {
    public var crossoverZoomOffset: Double?
    public var detailZoomOffset: Double?
    public var casingWidthScale: Double?
    public var casingOpacity: Double?
    public var showDetailArpCircle: Bool?
    public var showControlledAirspaceLabels: Bool?
    public var minAirportRunwayFt: UInt32?
    public var showVfrWaypoints: Bool?
    public var hidePrivateAndHeliports: Bool?

    enum CodingKeys: String, CodingKey {
        case crossoverZoomOffset = "crossover_zoom_offset"
        case detailZoomOffset = "detail_zoom_offset"
        case casingWidthScale = "casing_width_scale"
        case casingOpacity = "casing_opacity"
        case showDetailArpCircle = "show_detail_arp_circle"
        case showControlledAirspaceLabels = "show_controlled_airspace_labels"
        case minAirportRunwayFt = "min_airport_runway_ft"
        case showVfrWaypoints = "show_vfr_waypoints"
        case hidePrivateAndHeliports = "hide_private_and_heliports"
    }

    public init(
        crossoverZoomOffset: Double? = nil,
        detailZoomOffset: Double? = nil,
        casingWidthScale: Double? = nil,
        casingOpacity: Double? = nil,
        showDetailArpCircle: Bool? = nil,
        showControlledAirspaceLabels: Bool? = nil,
        minAirportRunwayFt: UInt32? = nil,
        showVfrWaypoints: Bool? = nil,
        hidePrivateAndHeliports: Bool? = nil
    ) {
        self.crossoverZoomOffset = crossoverZoomOffset
        self.detailZoomOffset = detailZoomOffset
        self.casingWidthScale = casingWidthScale
        self.casingOpacity = casingOpacity
        self.showDetailArpCircle = showDetailArpCircle
        self.showControlledAirspaceLabels = showControlledAirspaceLabels
        self.minAirportRunwayFt = minAirportRunwayFt
        self.showVfrWaypoints = showVfrWaypoints
        self.hidePrivateAndHeliports = hidePrivateAndHeliports
    }

    public var isEmpty: Bool {
        crossoverZoomOffset == nil
            && detailZoomOffset == nil
            && casingWidthScale == nil
            && casingOpacity == nil
            && showDetailArpCircle == nil
            && showControlledAirspaceLabels == nil
            && minAirportRunwayFt == nil
            && showVfrWaypoints == nil
            && hidePrivateAndHeliports == nil
    }
}

/// Airspace portrayal & altitude callout rules resolved from Rust.
public struct AirspaceSymbologyStyleModel: Codable, Equatable, Sendable {
    public let showControlledAltitudeLabels: Bool
    public let ifrDeemphasis: Bool
    public let highAltitudeSuaOnly: Bool

    enum CodingKeys: String, CodingKey {
        case showControlledAltitudeLabels = "show_controlled_altitude_labels"
        case ifrDeemphasis = "ifr_deemphasis"
        case highAltitudeSuaOnly = "high_altitude_sua_only"
    }

    public static let vfrFallback = AirspaceSymbologyStyleModel(
        showControlledAltitudeLabels: true,
        ifrDeemphasis: false,
        highAltitudeSuaOnly: false
    )
}

/// Aeronautical feature admission & airway defaults resolved from Rust.
public struct NavdataFilterStyleModel: Codable, Equatable, Sendable {
    public let minAirportRunwayFt: UInt32
    public let hardSurfaceAirportsOnly: Bool
    public let hidePrivateAndHeliports: Bool
    public let showVfrWaypoints: Bool
    public let defaultAirwaysLow: Bool
    public let defaultAirwaysHigh: Bool

    enum CodingKeys: String, CodingKey {
        case minAirportRunwayFt = "min_airport_runway_ft"
        case hardSurfaceAirportsOnly = "hard_surface_airports_only"
        case hidePrivateAndHeliports = "hide_private_and_heliports"
        case showVfrWaypoints = "show_vfr_waypoints"
        case defaultAirwaysLow = "default_airways_low"
        case defaultAirwaysHigh = "default_airways_high"
    }

    public static let vfrFallback = NavdataFilterStyleModel(
        minAirportRunwayFt: 0,
        hardSurfaceAirportsOnly: false,
        hidePrivateAndHeliports: false,
        showVfrWaypoints: true,
        defaultAirwaysLow: false,
        defaultAirwaysHigh: false
    )
}

/// Resolved airport symbology stroke widths, opacities, and zoom thresholds exported by Rust.
public struct AirportSymbologyStyleModel: Codable, Equatable, Sendable {
    public let crossoverZooms: [Double]
    public let terminalCircleFadeStart: Double
    public let terminalCircleFadeEnd: Double
    public let casingFadeStart: Double
    public let casingFadeEnd: Double
    public let casingCenterlineWidthPt: Double
    public let casingHaloWidthPt: Double
    public let casingTacPeakWidthPt: Double
    public let casingTacPeakHaloWidthPt: Double
    public let casingEdgeWidthPt: Double
    public let casingEdgeHaloWidthPt: Double
    public let innerWhiteWidthPt: Double
    public let casingOpacity: Double
    public let symbolOpacityPaper: Double
    public let symbolOpacityDark: Double
    public let showDetailArpCircle: Bool

    enum CodingKeys: String, CodingKey {
        case crossoverZooms = "crossover_zooms"
        case terminalCircleFadeStart = "terminal_circle_fade_start"
        case terminalCircleFadeEnd = "terminal_circle_fade_end"
        case casingFadeStart = "casing_fade_start"
        case casingFadeEnd = "casing_fade_end"
        case casingCenterlineWidthPt = "casing_centerline_width_pt"
        case casingHaloWidthPt = "casing_halo_width_pt"
        case casingTacPeakWidthPt = "casing_tac_peak_width_pt"
        case casingTacPeakHaloWidthPt = "casing_tac_peak_halo_width_pt"
        case casingEdgeWidthPt = "casing_edge_width_pt"
        case casingEdgeHaloWidthPt = "casing_edge_halo_width_pt"
        case innerWhiteWidthPt = "inner_white_width_pt"
        case casingOpacity = "casing_opacity"
        case symbolOpacityPaper = "symbol_opacity_paper"
        case symbolOpacityDark = "symbol_opacity_dark"
        case showDetailArpCircle = "show_detail_arp_circle"
    }

    public static let vfrFallback = AirportSymbologyStyleModel(
        crossoverZooms: [8.5, 9.3, 10.0, 10.5, 11.4],
        terminalCircleFadeStart: 12.2,
        terminalCircleFadeEnd: 12.8,
        casingFadeStart: 13.2,
        casingFadeEnd: 13.8,
        casingCenterlineWidthPt: 7.4,
        casingHaloWidthPt: 8.6,
        casingTacPeakWidthPt: 17.5,
        casingTacPeakHaloWidthPt: 19.0,
        casingEdgeWidthPt: 4.6,
        casingEdgeHaloWidthPt: 5.8,
        innerWhiteWidthPt: 2.0,
        casingOpacity: 1.0,
        symbolOpacityPaper: 0.88,
        symbolOpacityDark: 0.98,
        showDetailArpCircle: true
    )
}

/// Complete resolved style preset returned from Rust `flightdeck_resolve_style_config_json`.
public struct ResolvedMapStyleConfigModel: Codable, Equatable, Sendable {
    public let preset: String
    public let airport: AirportSymbologyStyleModel
    public let airspace: AirspaceSymbologyStyleModel
    public let navdata: NavdataFilterStyleModel
}

/// Cross-screen constant-visual-angle symbology hierarchy computed in Rust (`flightdeck_map::navdata::scale`).
public struct MapSymbologyScaleProfile: Equatable, Sendable {
    public let adaptiveScale: Float
    public let ownshipIconScale: Float
    public let trafficIconZ4: Float
    public let trafficIconZ8: Float
    public let trafficIconZ12: Float
    public let trafficLabelScale: Float
    public let trafficLabelOffsetAbove: Float
    public let trafficLabelOffsetBelow: Float
    public let aeroIconZ4: Float
    public let aeroIconZ7: Float
    public let aeroIconZ10: Float
    public let aeroIconZ13: Float
    public let aeroLabelScale: Float
    public let aeroLabelOffsetY: Float
    public let routeCoreWidth: Float
    public let routeCasingWidth: Float
    public let declutterCellScale: Float

    /// Computes an ergonomic scale profile for the active physical display & user preset.
    public static func compute(
        viewportWidthPt: Double,
        viewportHeightPt: Double,
        pixelsPerInch: Double,
        backingScale: Double,
        viewingDistanceMm: Double = 0.0,
        userScale: Double = 1.0
    ) -> MapSymbologyScaleProfile {
        let raw = flightdeck_compute_map_symbology_scale(
            Float(viewportWidthPt),
            Float(viewportHeightPt),
            Float(pixelsPerInch),
            Float(backingScale),
            Float(viewingDistanceMm),
            Float(userScale)
        )
        return MapSymbologyScaleProfile(
            adaptiveScale: raw.adaptive_scale,
            ownshipIconScale: raw.ownship_icon_scale,
            trafficIconZ4: raw.traffic_icon_z4,
            trafficIconZ8: raw.traffic_icon_z8,
            trafficIconZ12: raw.traffic_icon_z12,
            trafficLabelScale: raw.traffic_label_scale,
            trafficLabelOffsetAbove: raw.traffic_label_offset_above,
            trafficLabelOffsetBelow: raw.traffic_label_offset_below,
            aeroIconZ4: raw.aero_icon_z4,
            aeroIconZ7: raw.aero_icon_z7,
            aeroIconZ10: raw.aero_icon_z10,
            aeroIconZ13: raw.aero_icon_z13,
            aeroLabelScale: raw.aero_label_scale,
            aeroLabelOffsetY: raw.aero_label_offset_y,
            routeCoreWidth: raw.route_core_width,
            routeCasingWidth: raw.route_casing_width,
            declutterCellScale: raw.declutter_cell_scale
        )
    }

    /// Reference baseline (`adaptiveScale = 1.0`) calibrated for iPad Pro 11" (`264 PPI`, `520 mm`).
    public static let ipadPro11Default = compute(
        viewportWidthPt: 1210.0,
        viewportHeightPt: 834.0,
        pixelsPerInch: 264.0,
        backingScale: 2.0,
        viewingDistanceMm: 520.0,
        userScale: 1.0
    )

    fileprivate var ffiValue: FlightDeckMapSymbologyScale {
        FlightDeckMapSymbologyScale(
            adaptive_scale: adaptiveScale,
            ownship_icon_scale: ownshipIconScale,
            traffic_icon_z4: trafficIconZ4,
            traffic_icon_z8: trafficIconZ8,
            traffic_icon_z12: trafficIconZ12,
            traffic_label_scale: trafficLabelScale,
            traffic_label_offset_above: trafficLabelOffsetAbove,
            traffic_label_offset_below: trafficLabelOffsetBelow,
            aero_icon_z4: aeroIconZ4,
            aero_icon_z7: aeroIconZ7,
            aero_icon_z10: aeroIconZ10,
            aero_icon_z13: aeroIconZ13,
            aero_label_scale: aeroLabelScale,
            aero_label_offset_y: aeroLabelOffsetY,
            route_core_width: routeCoreWidth,
            route_casing_width: routeCasingWidth,
            declutter_cell_scale: declutterCellScale
        )
    }
}

/// Canonical MapLibre aeronautical style layers exported from `flightdeck-map` via FFI so
/// iPadOS, visionOS, and desktop/web `simulate-app` share one exact visual definition.
public enum FlightDeckAeroStyleLayers {
    /// Returns IAC true-to-scale vector runway casing & interior line layers.
    public static func iacRunwayLayers(
        sourceName: String,
        sourceLayer: String? = nil,
        onPaperChart: Bool
    ) -> [[String: Any]] {
        fetchLayers(
            kind: 0,
            sourceName: sourceName,
            sourceLayer: sourceLayer,
            onPaperChart: onPaperChart,
            scale: .ipadPro11Default
        )
    }

    /// Returns stratified aeronautical point, navaid, magnetic rose, distant-fallback, and label layers.
    public static func symbolLayers(
        sourceName: String,
        sourceLayer: String? = nil,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        fetchLayers(
            kind: 1,
            sourceName: sourceName,
            sourceLayer: sourceLayer,
            onPaperChart: onPaperChart,
            scale: scaleProfile
        )
    }

    /// Returns stratified aeronautical symbol layers configured by `preset` and optional `overrides`.
    public static func symbolLayers(
        sourceName: String,
        sourceLayer: String? = nil,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default,
        preset: MapStylePreset,
        overrides: MapStyleOverridesModel = MapStyleOverridesModel()
    ) -> [[String: Any]] {
        let srcBytes = Array(sourceName.utf8)
        let slBytes = Array((sourceLayer ?? "").utf8)
        let ovBytes = Array((try? JSONEncoder().encode(overrides)) ?? Data())
        let buf = srcBytes.withUnsafeBufferPointer { srcPtr in
            slBytes.withUnsafeBufferPointer { slPtr in
                ovBytes.withUnsafeBufferPointer { ovPtr in
                    flightdeck_aero_symbol_layers_for_preset_json(
                        srcPtr.baseAddress,
                        srcPtr.count,
                        slPtr.baseAddress,
                        slPtr.count,
                        onPaperChart ? 1 : 0,
                        scaleProfile.ffiValue,
                        preset.rawValue,
                        ovPtr.baseAddress,
                        ovPtr.count
                    )
                }
            }
        }
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return [] }
        let data = Data(bytes: ptr, count: buf.len)
        return (try? JSONSerialization.jsonObject(with: data) as? [[String: Any]]) ?? []
    }

    /// Resolves centralized airport & symbology style defaults for `preset` plus optional `overrides`.
    public static func resolveStyleConfig(
        preset: MapStylePreset,
        overrides: MapStyleOverridesModel = MapStyleOverridesModel()
    ) -> ResolvedMapStyleConfigModel {
        let ovBytes = Array((try? JSONEncoder().encode(overrides)) ?? Data())
        let buf = ovBytes.withUnsafeBufferPointer { ovPtr in
            flightdeck_resolve_style_config_json(preset.rawValue, ovPtr.baseAddress, ovPtr.count)
        }
        defer { flightdeck_byte_buffer_free(buf) }
        if let ptr = buf.ptr, buf.len > 0 {
            let data = Data(bytes: ptr, count: buf.len)
            if let decoded = try? JSONDecoder().decode(ResolvedMapStyleConfigModel.self, from: data) {
                return decoded
            }
        }
        return ResolvedMapStyleConfigModel(
            preset: preset.jsonKey,
            airport: .vfrFallback,
            airspace: .vfrFallback,
            navdata: .vfrFallback
        )
    }

    /// Returns physical rotating airport beacon star & `BCN` label layers (`minzoom >= 10.5`).
    public static func physicalBeaconLayers(
        sourceName: String = "airport_beacons",
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        fetchLayers(
            kind: 2,
            sourceName: sourceName,
            sourceLayer: nil,
            onPaperChart: onPaperChart,
            scale: scaleProfile
        )
    }

    /// Returns the shared airspace style for both moving map and synthetic vision.
    public static func airspace(
        paper: Bool, ifr: Bool, high: Bool, labels: Bool,
        classG: Bool, transition: Bool, restricted: Bool, military: Bool, capEnabled: Bool
    ) -> [[String: Any]] {
        let input = FlightDeckAirspaceStyle(
            paper: paper, ifr: ifr, high: high, labels: labels, class_g: classG,
            transition: transition, restricted: restricted, military: military,
            cap_enabled: capEnabled
        )
        return decodeLayers(flightdeck_airspace_style_layers_json(input))
    }

    /// Returns the selected sector layers used by point inspection and catalog search.
    public static func inspectedAirspace() -> [[String: Any]] {
        decodeLayers(flightdeck_inspected_airspace_layers_json())
    }

    /// Synthetic-vision volumes for structured TFR and UAS briefing limits.
    public static func briefingVolumes() -> [[String: Any]] {
        decodeLayers(flightdeck_briefing_volume_layers_json())
    }

    private static func fetchLayers(
        kind: UInt8,
        sourceName: String,
        sourceLayer: String?,
        onPaperChart: Bool,
        scale: MapSymbologyScaleProfile
    ) -> [[String: Any]] {
        let srcBytes = Array(sourceName.utf8)
        let slBytes = Array((sourceLayer ?? "").utf8)
        let buf = srcBytes.withUnsafeBufferPointer { srcPtr in
            slBytes.withUnsafeBufferPointer { slPtr in
                flightdeck_aero_style_layers_json(
                    kind,
                    srcPtr.baseAddress,
                    srcPtr.count,
                    slPtr.baseAddress,
                    slPtr.count,
                    onPaperChart,
                    scale.ffiValue
                )
            }
        }
        return decodeLayers(buf)
    }

    private static func decodeLayers(_ buf: FlightDeckByteBuffer) -> [[String: Any]] {
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return [] }
        let data = Data(bytes: ptr, count: buf.len)
        return (try? JSONSerialization.jsonObject(with: data) as? [[String: Any]]) ?? []
    }
}

/// Bitmask filtering which aeronautical point categories Rust compiles and picks.
public struct AeroNavCategoryMask: OptionSet, Hashable, Sendable {
    public let rawValue: UInt32

    public init(rawValue: UInt32) {
        self.rawValue = rawValue
    }

    public static let airports = AeroNavCategoryMask(rawValue: 1 << 0)
    public static let navaids = AeroNavCategoryMask(rawValue: 1 << 1)
    public static let fixes = AeroNavCategoryMask(rawValue: 1 << 2)
    public static let vfrWaypoints = AeroNavCategoryMask(rawValue: 1 << 3)
    public static let all: AeroNavCategoryMask = [.airports, .navaids, .fixes, .vfrWaypoints]
}

/// Straight-alpha RGBA bitmap rasterized in Rust (`flightdeck_map::navdata::sprites`).
public struct RenderedAeroSpriteRgba: Sendable {
    public let width: Int
    public let height: Int
    public let pixelRatio: Float
    public let anchorX: Float
    public let anchorY: Float
    public let rgba: Data
}

/// Stateless FFI bridge into Rust's analytical SDF FAA symbol rasterizer.
public enum FlightDeckAeroSpriteRenderer {
    public static func renderRgba(spec: String, pixelRatio: Float) -> RenderedAeroSpriteRgba? {
        let trimmed = spec.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let bytes = Array(trimmed.utf8)
        let img = bytes.withUnsafeBufferPointer { buf in
            flightdeck_render_aero_sprite_rgba(buf.baseAddress, buf.count, pixelRatio)
        }
        defer { flightdeck_byte_buffer_free(img.buffer) }
        guard img.width > 0, img.height > 0, let ptr = img.buffer.ptr, img.buffer.len > 0 else {
            return nil
        }
        return RenderedAeroSpriteRgba(
            width: Int(img.width),
            height: Int(img.height),
            pixelRatio: img.pixel_ratio,
            anchorX: img.anchor_x,
            anchorY: img.anchor_y,
            rgba: Data(bytes: ptr, count: img.buffer.len)
        )
    }
}

enum AeroNavJsonDecoder {
    private struct WirePoint: Decodable {
        let key: String
        let ident: String
        let kind: String
        let name: String
        let region: String
        let lat: Double
        let lon: Double
        let elev_ft: Int?
        let runways: [String]?
    }

    static func decodeSinglePoint(from data: Data, airportLookup: (String) -> ResolvedAirport?) -> NavigationPoint? {
        guard !data.isEmpty,
              let wire = try? JSONDecoder().decode(WirePoint.self, from: data) else {
            return nil
        }
        return toNavigationPoint(wire, airportLookup: airportLookup)
    }

    static func decodePointArray(from data: Data, airportLookup: (String) -> ResolvedAirport?) -> [NavigationPoint] {
        guard !data.isEmpty,
              let items = try? JSONDecoder().decode([WirePoint].self, from: data) else {
            return []
        }
        return items.compactMap { toNavigationPoint($0, airportLookup: airportLookup) }
    }

    private static func decodeWaypointKind(_ raw: String) -> WaypointKind? {
        switch raw {
        case "dme": return .tacan
        case "ndb_dme": return .ndb
        case "heliport", "seaplane": return .airport
        default: return WaypointKind(rawValue: raw)
        }
    }

    static func decodeGeoJsonSymbolHit(
        properties: [String: Any],
        airportLookup: (String) -> ResolvedAirport?
    ) -> NavigationPoint? {
        guard let ident = properties["ident"] as? String,
              let kindStr = properties["kind"] as? String,
              let kind = decodeWaypointKind(kindStr),
              let lat = (properties["lat"] as? NSNumber)?.doubleValue,
              let lon = (properties["lon"] as? NSNumber)?.doubleValue,
              lat.isFinite, lon.isFinite else {
            return nil
        }
        if kind == .airport, let apt = airportLookup(ident) {
            return NavigationPoint(
                key: "apt:\(apt.code)",
                identifier: apt.code,
                kind: .airport,
                name: apt.municipality.isEmpty ? apt.name : "\(apt.name) · \(apt.municipality)",
                region: (properties["region"] as? String) ?? "",
                latitudeDeg: apt.latitudeDeg,
                longitudeDeg: apt.longitudeDeg,
                elevationDatumM: apt.elevationDatumM,
                runways: apt.runways
            )
        }
        let name = (properties["name"] as? String) ?? ident
        let region = (properties["region"] as? String) ?? ""
        let key = (properties["key"] as? String) ?? "\(kind.rawValue):\(ident):\(region)"
        let elevM = Double((properties["elev_ft"] as? NSNumber)?.intValue ?? 0) * 0.3048
        return NavigationPoint(
            key: key,
            identifier: ident,
            kind: kind,
            name: name,
            region: region,
            latitudeDeg: lat,
            longitudeDeg: lon,
            elevationDatumM: elevM
        )
    }

    private static func toNavigationPoint(
        _ w: WirePoint,
        airportLookup: (String) -> ResolvedAirport?
    ) -> NavigationPoint? {
        guard let kind = decodeWaypointKind(w.kind) else { return nil }
        if kind == .airport, let apt = airportLookup(w.ident) {
            return NavigationPoint(
                key: "apt:\(apt.code)",
                identifier: apt.code,
                kind: .airport,
                name: apt.municipality.isEmpty ? apt.name : "\(apt.name) · \(apt.municipality)",
                region: w.region,
                latitudeDeg: apt.latitudeDeg,
                longitudeDeg: apt.longitudeDeg,
                elevationDatumM: apt.elevationDatumM,
                runways: apt.runways
            )
        }
        return NavigationPoint(
            key: w.key,
            identifier: w.ident,
            kind: kind,
            name: w.name,
            region: w.region,
            latitudeDeg: w.lat,
            longitudeDeg: w.lon,
            elevationDatumM: Double(w.elev_ft ?? 0) * 0.3048,
            runways: w.runways ?? []
        )
    }
}

extension FlightDeckController {
    /// Synchronizes the active 28-day `SIMWPT01` (`nasr_waypoints.bin`) pack and UTC reference clock
    /// into Rust (`flightdeck_map::navdata`), clearing Earth navdata immediately when expired or offloaded.
    public func syncNavdataPackToRust() {
        let overrideDate = dataPackStore.referenceUtcOverride
        let hasOverride = overrideDate != nil
        let overrideUnix = overrideDate?.timeIntervalSince1970 ?? 0.0
        _ = sessionHandle.withSession { session in
            flightdeck_session_set_navdata_clock(session, hasOverride, overrideUnix)
        }

        let resolvedPack = dataPackStore.resolvedPackSet(at: overrideDate ?? Date()).waypoints
        guard let pack = resolvedPack else {
            if syncedNavdataPackPath != nil || syncedNavdataEffectiveDate != nil {
                _ = sessionHandle.withSession { session in
                    flightdeck_session_clear_navdata(session)
                }
                syncedNavdataPackPath = nil
                syncedNavdataEffectiveDate = nil
            }
            return
        }

        if syncedNavdataPackPath == pack.filePath && syncedNavdataEffectiveDate == pack.effectiveDate {
            return
        }

        guard let data = try? Data(contentsOf: URL(fileURLWithPath: pack.filePath), options: .mappedIfSafe),
              !data.isEmpty else {
            _ = sessionHandle.withSession { session in
                flightdeck_session_clear_navdata(session)
            }
            syncedNavdataPackPath = nil
            syncedNavdataEffectiveDate = nil
            return
        }

        let airacBytes = Array(pack.airacCode.utf8)
        let effBytes = Array(pack.effectiveDate.utf8)
        let effFrom = pack.effectiveFromUtc.timeIntervalSince1970
        let effUntil = pack.effectiveUntilUtc.timeIntervalSince1970

        let loaded = sessionHandle.withSession { session in
            data.withUnsafeBytes { rawBuf in
                let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                return airacBytes.withUnsafeBufferPointer { airacBuf in
                    effBytes.withUnsafeBufferPointer { effBuf in
                        flightdeck_session_load_navdata_simwpt(
                            session,
                            ptr,
                            data.count,
                            airacBuf.baseAddress,
                            airacBuf.count,
                            effBuf.baseAddress,
                            effBuf.count,
                            effFrom,
                            effUntil
                        )
                    }
                }
            }
        } ?? false

        if loaded {
            if data.starts(with: Data("SIMWPT01".utf8)),
               let bundledV2Url = Bundle.main.url(forResource: "nasr_waypoints", withExtension: "bin"),
               bundledV2Url.path != pack.filePath,
               let v2Data = try? Data(contentsOf: bundledV2Url, options: .mappedIfSafe),
               v2Data.starts(with: Data("SIMWPT02".utf8)) {
                _ = sessionHandle.withSession { session in
                    v2Data.withUnsafeBytes { rawBuf in
                        let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                        return flightdeck_session_supplement_navdata_simwpt2(session, ptr, v2Data.count)
                    }
                }
            }
            syncedNavdataPackPath = pack.filePath
            syncedNavdataEffectiveDate = pack.effectiveDate
        } else {
            syncedNavdataPackPath = nil
            syncedNavdataEffectiveDate = nil
        }
    }

    /// Prepares a `@Sendable` background query closure after synchronizing active navdata packs on the main actor.
    public func makeAeroPointsQuery(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        zoom: Double,
        enabledMask: AeroNavCategoryMask = .all,
        chartStyle: AeroChartStyleCode = .base,
        opaquePaperChart: Bool
    ) -> @Sendable () -> String {
        syncNavdataPackToRust()
        let handle = sessionHandle
        let nowUtcS = (dataPackStore.referenceUtcOverride ?? Date()).timeIntervalSince1970
        let maskRaw = enabledMask.rawValue
        let styleRaw = chartStyle.rawValue
        return {
            let buf = handle.withSession { session in
                flightdeck_session_aero_points_geojson(
                    session,
                    minLat,
                    minLon,
                    maxLat,
                    maxLon,
                    zoom,
                    maskRaw,
                    styleRaw,
                    opaquePaperChart,
                    nowUtcS
                )
            }
            guard let buf else {
                return "{\"type\":\"FeatureCollection\",\"features\":[]}"
            }
            defer { flightdeck_byte_buffer_free(buf) }
            guard let ptr = buf.ptr, buf.len > 0 else {
                return "{\"type\":\"FeatureCollection\",\"features\":[]}"
            }
            return String(
                decoding: UnsafeBufferPointer(start: ptr, count: buf.len),
                as: UTF8.self
            )
        }
    }

    /// Returns zoom-decluttered GeoJSON (`FeatureCollection`) of airports, navaids, fixes, or
    /// planetary landmarks generated and cycle-gated inside Rust.
    public func aeroPointsGeoJson(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        zoom: Double,
        enabledMask: AeroNavCategoryMask = .all,
        chartStyle: AeroChartStyleCode = .base,
        opaquePaperChart: Bool
    ) -> String {
        makeAeroPointsQuery(
            minLat: minLat,
            minLon: minLon,
            maxLat: maxLat,
            maxLon: maxLon,
            zoom: zoom,
            enabledMask: enabledMask,
            chartStyle: chartStyle,
            opaquePaperChart: opaquePaperChart
        )()
    }

    /// Picks the nearest visible nav point within `maxRadiusMeters` via Rust spatial indexing,
    /// returning `nil` if nothing is hit or if Earth navdata is expired/unloaded.
    public func pickNavPoint(
        latitudeDeg: Double,
        longitudeDeg: Double,
        maxRadiusMeters: Double,
        zoom: Double,
        enabledMask: AeroNavCategoryMask = .all
    ) -> NavigationPoint? {
        syncNavdataPackToRust()
        let nowUtcS = (dataPackStore.referenceUtcOverride ?? Date()).timeIntervalSince1970
        let buf = sessionHandle.withSession { session in
            flightdeck_session_pick_nav_point_json(
                session,
                latitudeDeg,
                longitudeDeg,
                maxRadiusMeters,
                zoom,
                enabledMask.rawValue,
                nowUtcS
            )
        }
        guard let buf else { return nil }
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return nil }
        let data = Data(bytes: ptr, count: buf.len)
        return AeroNavJsonDecoder.decodeSinglePoint(from: data) { [weak self] code in
            self?.lookupAirport(code)
        }
    }

    /// Decodes a tapped MapLibre symbol property dictionary into a full [`NavigationPoint`]
    /// enriched with surveyed runway designators when applicable.
    public func decodeAeroSymbolHit(properties: [String: Any]) -> NavigationPoint? {
        guard isEarthNavdataUsable || primaryBody != .earth else { return nil }
        return AeroNavJsonDecoder.decodeGeoJsonSymbolHit(properties: properties) { [weak self] code in
            self?.lookupAirport(code)
        }
    }

    /// Executes multi-format aeronautical search across the Rust FFI boundary when `SIMWPT01`/`02` is active.
    internal func rustSearchNavigationPoints(
        query: String,
        nearLatDeg: Double?,
        nearLonDeg: Double?,
        viewportBbox: (minLat: Double, minLon: Double, maxLat: Double, maxLon: Double)? = nil,
        limit: Int
    ) -> [NavigationPoint]? {
        syncNavdataPackToRust()
        guard primaryBody == .earth else { return nil }
        guard syncedNavdataPackPath != nil else { return nil }
        let queryBytes = Array(query.utf8)
        let hasNear = nearLatDeg != nil && nearLonDeg != nil
        let nearLat = nearLatDeg ?? 0.0
        let nearLon = nearLonDeg ?? 0.0
        let hasVp = viewportBbox != nil
        let minLat = viewportBbox?.minLat ?? 0.0
        let minLon = viewportBbox?.minLon ?? 0.0
        let maxLat = viewportBbox?.maxLat ?? 0.0
        let maxLon = viewportBbox?.maxLon ?? 0.0
        let nowUtcS = (dataPackStore.referenceUtcOverride ?? Date()).timeIntervalSince1970
        let buf = sessionHandle.withSession { session in
            queryBytes.withUnsafeBufferPointer { qBuf in
                flightdeck_session_search_nav_points_viewport_json(
                    session,
                    qBuf.baseAddress,
                    qBuf.count,
                    hasNear,
                    nearLat,
                    nearLon,
                    hasVp,
                    minLat,
                    minLon,
                    maxLat,
                    maxLon,
                    UInt32(max(limit, 1)),
                    nowUtcS
                )
            }
        }
        guard let buf else { return nil }
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return [] }
        let data = Data(bytes: ptr, count: buf.len)
        return AeroNavJsonDecoder.decodePointArray(from: data) { [weak self] code in
            self?.lookupAirport(code)
        }
    }

    /// Synchronizes the active offline `airspace.pmtiles` path into Rust for point/catalog queries.
    public func syncAirspacePmTilesPathIfNeeded() {
        let resolvedPath: String? = primaryBody == .earth
            ? dataPackStore.validity(for: .faaNasrAirspace).activePack?.filePath
            : nil
        if syncedAirspacePmTilesPath == resolvedPath {
            return
        }
        let ok: Bool = sessionHandle.withSession { session in
            if let path = resolvedPath {
                let bytes = Array(path.utf8)
                return bytes.withUnsafeBufferPointer { buf in
                    flightdeck_session_set_airspace_pmtiles_path(session, buf.baseAddress, buf.count)
                }
            }
            return flightdeck_session_set_airspace_pmtiles_path(session, nil, 0)
        } ?? false
        syncedAirspacePmTilesPath = ok ? resolvedPath : nil
    }

    /// Returns all offline FAA NASR airspaces enclosing `(latitudeDeg, longitudeDeg)` sorted low-to-high.
    public func airspacesAtPoint(latitudeDeg: Double, longitudeDeg: Double) -> [InspectedAirspace] {
        guard primaryBody == .earth else { return [] }
        syncAirspacePmTilesPathIfNeeded()
        guard syncedAirspacePmTilesPath != nil else { return [] }
        let buf = sessionHandle.withSession { session in
            flightdeck_session_airspaces_at_point_json(session, latitudeDeg, longitudeDeg)
        }
        guard let buf else { return [] }
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 2 else { return [] }
        let data = Data(bytes: ptr, count: buf.len)
        return (try? JSONDecoder().decode([InspectedAirspace].self, from: data)) ?? []
    }

    /// Searches offline FAA NASR airspaces by identifier or name (`"WALKER"`, `"CLASS B"`, etc.).
    public func searchAirspaces(
        _ query: String,
        near reference: FlightPlanWaypoint? = nil,
        limit: Int = 12
    ) -> [InspectedAirspace] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard primaryBody == .earth, trimmed.count >= 2 else { return [] }
        syncAirspacePmTilesPathIfNeeded()
        guard syncedAirspacePmTilesPath != nil else { return [] }
        let nearLat = reference?.latitudeDeg ?? mapReferenceLatitudeDeg
        let nearLon = reference?.longitudeDeg ?? mapReferenceLongitudeDeg
        let qBytes = Array(trimmed.utf8)
        let buf = sessionHandle.withSession { session in
            qBytes.withUnsafeBufferPointer { qBuf in
                flightdeck_session_search_airspaces_json(
                    session,
                    qBuf.baseAddress,
                    qBuf.count,
                    nearLat.isFinite && nearLon.isFinite,
                    nearLat,
                    nearLon,
                    UInt32(max(limit, 1))
                )
            }
        }
        guard let buf else { return [] }
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 2 else { return [] }
        let data = Data(bytes: ptr, count: buf.len)
        return (try? JSONDecoder().decode([InspectedAirspace].self, from: data)) ?? []
    }
}
