import Foundation

/// Centralized, hierarchically balanced stroke widths (`pt`) for every vector line layer in `airport_surface`.
private enum AirportSurfaceLineWidths {
    private static func zoom(_ stops: (Double, Double)...) -> [Any] {
        var expr: [Any] = ["interpolate", ["linear"], ["zoom"]]
        for (z, w) in stops {
            expr.append(z)
            expr.append(w)
        }
        return expr
    }

    static var holdShortBacking: [Any] { zoom((13.6, 2.4), (15.0, 4.8), (17.0, 9.2)) }
    static var holdShortStripe: [Any] { zoom((13.6, 0.72), (15.0, 1.25), (17.0, 2.2)) }
    static var ilsHold: [Any] { zoom((13.8, 0.85), (16.0, 1.7)) }
    static var hotspotRing: [Any] { zoom((12.2, 1.4), (15.0, 2.4)) }
    static var rampSector: [Any] { zoom((12.8, 1.1), (16.0, 1.9)) }
    static var taxiwayCenterlinePrimary: [Any] { zoom((12.6, 0.42), (14.5, 0.78), (16.5, 1.30)) }
    static var taxiwayCenterlineSecondary: [Any] { zoom((13.6, 0.36), (15.0, 0.68), (16.8, 1.15)) }
    static var enhancedCenterline: [Any] { zoom((13.6, 0.52), (15.0, 0.90), (17.0, 1.50)) }
    static var nonMovement: [Any] { zoom((13.6, 0.65), (16.0, 1.25)) }
    static var deicingLine: [Any] { zoom((13.8, 0.75), (16.0, 1.45)) }
    static var apronTaxilane: [Any] { zoom((15.0, 0.32), (16.2, 0.58), (17.5, 0.96)) }
    static var standOutline: [Any] { zoom((15.1, 0.52), (16.5, 1.00)) }
}

extension EarthStyleBuilder {
    static let airportSurfaceSourceId = "airport_surface"
    static let airportSurfaceHotspotFillLayerId = "airport-surface-hotspot-fill"
    static let airportSurfaceHotspotBadgeLayerId = "airport-surface-hotspot-badge"

    /// 2D chart-only airport surface overlays hidden in 3D SVS mode so SVS retains crisp physical
    /// pavement, curved centerlines, FAA Pattern A hold-short bars, filled stopway/blastpad chevrons,
    /// stand bay outlines, and SPHPS signs without floating pills.
    static let airportSurfaceChartOnlyLayerIds: [String] = [
        "airport-surface-deicing-fill",
        "airport-surface-deicing-lines",
        "airport-surface-special-movement",
        "airport-surface-ramp-sector-line",
        airportSurfaceHotspotFillLayerId,
        "airport-surface-hotspot-ring",
        "airport-surface-taxiway-badges",
        "airport-surface-ramp-badges",
        airportSurfaceHotspotBadgeLayerId,
        "airport-surface-deice-labels",
        "airport-surface-stand-badges",
    ]

    /// Under-runway pavement layers (Tier 1 base pavement & Tier 2/4 stratified aprons/stands).
    /// Mounted strictly below `airport_runways` so surveyed runway polygons own runway-taxiway junctions.
    static func buildAirportSurfaceUnderRunwayLayers(
        onPaperChart: Bool,
        svsTerrainActive: Bool
    ) -> [[String: Any]] {
        let baseOpacity: [Any] = ["interpolate", ["linear"], ["zoom"], 11.2, 0.0, 12.2, onPaperChart ? 0.90 : 0.95]
        let chartOnlyVis = svsTerrainActive ? "none" : "visible"
        return [
            // Tier 1 (z11.2..12.4): Primary Airport Surfaces, Shoulders & Stopways
            [
                "id": "airport-surface-shoulders",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "pavement",
                "filter": ["==", ["get", "kind"], "shoulder"],
                "minzoom": 11,
                "paint": [
                    "fill-color": onPaperChart ? "rgba(62, 68, 78, 0.85)" : "rgba(44, 50, 58, 0.90)",
                    "fill-opacity": baseOpacity,
                ],
            ],
            [
                "id": "airport-surface-aprons",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "pavement",
                "filter": ["==", ["get", "kind"], "apron"],
                "minzoom": 11,
                "paint": [
                    "fill-color": onPaperChart ? "rgba(104, 112, 124, 0.86)" : "rgba(74, 82, 94, 0.92)",
                    "fill-opacity": baseOpacity,
                ],
            ],
            [
                "id": "airport-surface-taxiways",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "pavement",
                "filter": ["==", ["get", "kind"], "taxiway"],
                "minzoom": 11,
                "paint": [
                    "fill-color": onPaperChart ? "rgba(82, 90, 102, 0.92)" : "rgba(60, 66, 76, 0.96)",
                    "fill-opacity": baseOpacity,
                ],
            ],
            [
                "id": "airport-surface-runway-fallback",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "pavement",
                "filter": ["==", ["get", "kind"], "runway_fallback"],
                "minzoom": 11.5,
                "paint": [
                    "fill-color": "#222933",
                    "fill-opacity": baseOpacity,
                ],
            ],
            [
                "id": "airport-surface-islands",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "pavement",
                "filter": ["==", ["get", "kind"], "island"],
                "minzoom": 12,
                "paint": [
                    "fill-color": onPaperChart ? "rgba(218, 224, 210, 0.72)" : "rgba(42, 68, 48, 0.86)",
                    "fill-opacity": baseOpacity,
                ],
            ],
            [
                "id": "airport-surface-stopways",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "pavement",
                "filter": ["in", ["get", "kind"], ["literal", ["stopway", "emas", "blastpad"]]],
                "minzoom": 11,
                "paint": [
                    "fill-color": "#2E343D",
                    "fill-opacity": baseOpacity,
                ],
            ],
            // Tier 2 (z12.8..13.4): Filled FAA AC 150/5340-1M 45° Blastpad/EMAS Chevrons pointing INTO runway
            [
                "id": "airport-surface-stopway-chevrons",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "stopway_chevron"],
                "minzoom": 12.8,
                "paint": [
                    "fill-color": "#FFD426",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 12.8, 0.0, 13.4, 0.95],
                ],
            ],
            [
                "id": "airport-surface-buildings",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "pavement",
                "filter": ["==", ["get", "kind"], "building"],
                "minzoom": 12,
                "paint": [
                    "fill-color": onPaperChart ? "rgba(64, 70, 82, 0.90)" : "rgba(46, 52, 62, 0.92)",
                    "fill-outline-color": "rgba(203, 213, 225, 0.45)",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 12.0, 0.0, 13.0, 0.92],
                ],
            ],
            // Tier 3 (z13.6..14.4): De-icing bays & Non-movement boundary markings
            [
                "id": "airport-surface-deicing-fill",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "deicing_pad"],
                "minzoom": 13.4,
                "layout": ["visibility": chartOnlyVis],
                "paint": [
                    "fill-color": "rgba(56, 189, 248, 0.16)",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.2, 0.95],
                ],
            ],
            [
                "id": "airport-surface-deicing-lines",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "deice_bay_line"],
                "minzoom": 13.6,
                "layout": ["visibility": chartOnlyVis, "line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "rgba(56, 189, 248, 0.92)",
                    "line-width": AirportSurfaceLineWidths.deicingLine,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.2, 1.0],
                ],
            ],
            [
                "id": "airport-surface-non-movement",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "non_movement_boundary"],
                "minzoom": 13.5,
                "layout": ["line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "#EAB308",
                    "line-width": AirportSurfaceLineWidths.nonMovement,
                    "line-dasharray": [3.0, 2.0],
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.1, 0.90],
                ],
            ],
            // Tier 4 (z15.0+): Apron Taxilanes & Gate Stand Bays (decluttered away from runway/taxiway overview)
            [
                "id": "airport-surface-apron-taxilane",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "apron_taxilane"],
                "minzoom": 14.9,
                "layout": ["line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "#E5B935",
                    "line-width": AirportSurfaceLineWidths.apronTaxilane,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 15.0, 0.0, 15.7, 0.86],
                ],
            ],
            [
                "id": "airport-surface-stands-fill",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "stands",
                "minzoom": 15.0,
                "paint": [
                    "fill-color": "rgba(148, 163, 184, 0.16)",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 15.1, 0.0, 15.8, 0.88],
                ],
            ],
            [
                "id": "airport-surface-stands-outline",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "stands",
                "minzoom": 15.0,
                "layout": ["line-cap": "square", "line-join": "miter"],
                "paint": [
                    "line-color": "rgba(226, 232, 240, 0.56)",
                    "line-width": AirportSurfaceLineWidths.standOutline,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 15.1, 0.0, 15.8, 0.90],
                ],
            ],
        ]
    }

    /// Over-runway pavement markings & operational labels mounted strictly above `airport_runways`
    /// so taxiway centerlines extending onto runways, enhanced centerlines, Pattern A hold-short bars,
    /// viewport-fixed SPHPS, hotspots, and stratified badges never get occluded by runway fills.
    static func buildAirportSurfaceOverRunwayLayers(
        onPaperChart _: Bool,
        svsTerrainActive: Bool
    ) -> [[String: Any]] {
        let chartOnlyVis = svsTerrainActive ? "none" : "visible"
        return [
            // FAA AIM FIG 2-3-10 Taxiway Edge Line & Perpendicular Yellow Shoulder Stripes
            [
                "id": "airport-surface-taxiway-edge",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "taxiway_edge"],
                "minzoom": 14.3,
                "layout": ["line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "#EAB308",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 14.3, 0.8, 16.5, 1.8],
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 14.4, 0.0, 14.9, 0.88],
                ],
            ],
            [
                "id": "airport-surface-taxiway-shoulder-stripes",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "taxiway_shoulder_stripe"],
                "minzoom": 14.5,
                "paint": [
                    "fill-color": "#EAB308",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 14.6, 0.0, 15.1, 0.86],
                ],
            ],
            // Tier 2 (z12.6..13.3): Primary Movement Taxiway Centerlines
            [
                "id": "airport-surface-taxiway-centerline-primary",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "taxiway_centerline_primary"],
                "minzoom": 12.5,
                "layout": ["line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "#FACC15",
                    "line-width": AirportSurfaceLineWidths.taxiwayCenterlinePrimary,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 12.6, 0.0, 13.3, 0.94],
                ],
            ],
            // Tier 3 (z13.6..14.3): Secondary Connector & Crossover Taxiway Centerlines
            [
                "id": "airport-surface-taxiway-centerline-secondary",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "taxiway_centerline_secondary"],
                "minzoom": 13.5,
                "layout": ["line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "#FACC15",
                    "line-width": AirportSurfaceLineWidths.taxiwayCenterlineSecondary,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.3, 0.90],
                ],
            ],
            // Tier 3 (z13.6..14.6): Enhanced Centerlines, Pattern A Hold-Short Bars & ILS Critical Holds
            [
                "id": "airport-surface-enhanced-centerline",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "enhanced_centerline"],
                "minzoom": 13.5,
                "layout": ["line-cap": "butt", "line-join": "miter"],
                "paint": [
                    "line-color": "#FFD426",
                    "line-width": AirportSurfaceLineWidths.enhancedCenterline,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.1, 0.98],
                ],
            ],
            [
                "id": "airport-surface-hold-backing",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "hold_short_backing"],
                "minzoom": 13.5,
                "maxzoom": 15.0,
                "layout": ["line-cap": "butt", "line-join": "miter"],
                "paint": [
                    "line-color": "#0F141A",
                    "line-width": AirportSurfaceLineWidths.holdShortBacking,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.0, 0.92, 14.4, 0.92, 14.8, 0.0],
                ],
            ],
            [
                "id": "airport-surface-hold-solid",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "hold_short_solid"],
                "minzoom": 13.5,
                "maxzoom": 15.0,
                "layout": ["line-cap": "butt", "line-join": "miter"],
                "paint": [
                    "line-color": "#FFD426",
                    "line-width": AirportSurfaceLineWidths.holdShortStripe,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.0, 1.0, 14.4, 1.0, 14.8, 0.0],
                ],
            ],
            [
                "id": "airport-surface-hold-dash",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "hold_short_dash"],
                "minzoom": 13.5,
                "maxzoom": 15.0,
                "layout": ["line-cap": "butt", "line-join": "miter"],
                "paint": [
                    "line-color": "#FFD426",
                    "line-width": AirportSurfaceLineWidths.holdShortStripe,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.0, 1.0, 14.4, 1.0, 14.8, 0.0],
                ],
            ],
            // High-zoom crisp physical FAA AIM 2-3-5 Pattern A polygons (2 solid + 2 dashed with black gaps)
            [
                "id": "airport-surface-hold-backing-poly",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "hold_short_backing_poly"],
                "minzoom": 14.2,
                "paint": [
                    "fill-color": "#0F141A",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 14.3, 0.0, 14.7, 0.96],
                ],
            ],
            [
                "id": "airport-surface-hold-solid-poly",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "hold_short_solid_poly"],
                "minzoom": 14.2,
                "paint": [
                    "fill-color": "#FFD426",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 14.3, 0.0, 14.7, 1.0],
                ],
            ],
            [
                "id": "airport-surface-hold-dash-poly",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "hold_short_dash_poly"],
                "minzoom": 14.2,
                "paint": [
                    "fill-color": "#FFD426",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 14.3, 0.0, 14.7, 1.0],
                ],
            ],
            // Ground-painted FAA AC 150/5340-1M Fig D-5 & Appendix B SPHPS (border -> red bg -> white glyphs)
            [
                "id": "airport-surface-sphps-border",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "sphps_border"],
                "minzoom": 13.8,
                "paint": [
                    "fill-color": "#0F141A",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 13.9, 0.0, 14.4, 0.98],
                ],
            ],
            [
                "id": "airport-surface-sphps-bg",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "sphps_bg"],
                "minzoom": 13.8,
                "paint": [
                    "fill-color": "#C8102E",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 13.9, 0.0, 14.4, 0.99],
                ],
            ],
            [
                "id": "airport-surface-sphps-glyph",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "sphps_glyph"],
                "minzoom": 13.8,
                "paint": [
                    "fill-color": "#FFFFFF",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 13.9, 0.0, 14.4, 1.0],
                ],
            ],
            // FAA AIM FIG 2-3-16 ILS Critical Area Holding Position ("Ladder") & Boundary
            [
                "id": "airport-surface-ils-critical-boundary",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "ils_critical_boundary"],
                "minzoom": 14.2,
                "layout": ["visibility": chartOnlyVis, "line-cap": "butt", "line-join": "miter"],
                "paint": [
                    "line-color": "rgba(250, 204, 21, 0.55)",
                    "line-dasharray": [4, 3],
                    "line-width": 1.1,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 14.2, 0.0, 14.8, 0.72],
                ],
            ],
            [
                "id": "airport-surface-ils-hold-line",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "ils_hold_line"],
                "minzoom": 13.5,
                "maxzoom": 15.0,
                "layout": ["line-cap": "butt", "line-join": "miter"],
                "paint": [
                    "line-color": "#FFD426",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 13.5, 1.5, 14.6, 2.4],
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.0, 0.95, 14.4, 0.95, 14.8, 0.0],
                ],
            ],
            [
                "id": "airport-surface-ils-hold-backing-poly",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "ils_hold_backing_poly"],
                "minzoom": 14.2,
                "paint": [
                    "fill-color": "#0F141A",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 14.3, 0.0, 14.7, 0.96],
                ],
            ],
            [
                "id": "airport-surface-ils-hold-yellow-poly",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "ils_hold_yellow_poly"],
                "minzoom": 14.2,
                "paint": [
                    "fill-color": "#FFD426",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 14.3, 0.0, 14.7, 1.0],
                ],
            ],
            [
                "id": "airport-surface-special-movement",
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "special_movement"],
                "minzoom": 12.2,
                "layout": ["visibility": chartOnlyVis],
                "paint": [
                    "fill-color": "rgba(239, 68, 68, 0.14)",
                    "fill-outline-color": "rgba(239, 68, 68, 0.72)",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 12.5, 0.0, 13.2, 0.95],
                ],
            ],
            [
                "id": "airport-surface-ramp-sector-line",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "markings_line",
                "filter": ["==", ["get", "kind"], "ramp_sector_line"],
                "minzoom": 12.6,
                "layout": ["visibility": chartOnlyVis, "line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "rgba(15, 23, 42, 0.78)",
                    "line-width": AirportSurfaceLineWidths.rampSector,
                    "line-dasharray": [2.2, 1.8],
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 12.8, 0.0, 13.4, 0.92],
                ],
            ],
            [
                "id": airportSurfaceHotspotFillLayerId,
                "type": "fill",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "hotspot"],
                "minzoom": 12,
                "layout": ["visibility": chartOnlyVis],
                "paint": [
                    "fill-color": "rgba(249, 115, 22, 0.14)",
                    "fill-opacity": ["interpolate", ["linear"], ["zoom"], 12.0, 0.0, 12.8, 0.95],
                ],
            ],
            [
                "id": "airport-surface-hotspot-ring",
                "type": "line",
                "source": airportSurfaceSourceId,
                "source-layer": "special",
                "filter": ["==", ["get", "kind"], "hotspot"],
                "minzoom": 12,
                "layout": ["visibility": chartOnlyVis, "line-cap": "round", "line-join": "round"],
                "paint": [
                    "line-color": "#EA580C",
                    "line-width": AirportSurfaceLineWidths.hotspotRing,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 12.0, 0.0, 12.8, 0.96],
                ],
            ],
            // Tier 3 (z13.2+): Taxiway Badges (ground-painted SPHPS rendered in vector fill layers above)
            [
                "id": "airport-surface-taxiway-badges",
                "type": "symbol",
                "source": airportSurfaceSourceId,
                "source-layer": "labels",
                "filter": ["==", ["get", "kind"], "taxiway"],
                "minzoom": 13.0,
                "layout": [
                    "visibility": chartOnlyVis,
                    "icon-image": ["concat", "surf_badge:", ["get", "badge_id"]],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 13.2, 0.60, 15.0, 0.80, 16.5, 0.94],
                    "icon-allow-overlap": false,
                    "icon-padding": 3.0,
                    "symbol-sort-key": 20,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], 13.2, 0.0, 13.8, 0.98],
                ],
            ],
            [
                "id": "airport-surface-ramp-badges",
                "type": "symbol",
                "source": airportSurfaceSourceId,
                "source-layer": "labels",
                "filter": ["==", ["get", "kind"], "ramp_freq"],
                "minzoom": 12.6,
                "layout": [
                    "visibility": chartOnlyVis,
                    "icon-image": ["concat", "surf_badge:", ["get", "badge_id"]],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 12.8, 0.68, 15.0, 0.88],
                    "icon-allow-overlap": false,
                    "icon-padding": 4.0,
                    "symbol-sort-key": 5,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], 12.8, 0.0, 13.4, 0.98],
                ],
            ],
            [
                "id": airportSurfaceHotspotBadgeLayerId,
                "type": "symbol",
                "source": airportSurfaceSourceId,
                "source-layer": "labels",
                "filter": ["==", ["get", "kind"], "hotspot"],
                "minzoom": 12,
                "layout": [
                    "visibility": chartOnlyVis,
                    "icon-image": ["concat", "surf_badge:", ["get", "badge_id"]],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 12.2, 0.72, 14.5, 0.92],
                    "icon-allow-overlap": true,
                    "symbol-sort-key": 3,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], 12.0, 0.0, 12.6, 0.98],
                ],
            ],
            [
                "id": "airport-surface-deice-labels",
                "type": "symbol",
                "source": airportSurfaceSourceId,
                "source-layer": "labels",
                "filter": ["==", ["get", "kind"], "deice"],
                "minzoom": 13.5,
                "layout": [
                    "visibility": chartOnlyVis,
                    "text-field": ["get", "name"],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 13.6, 10.5, 16.0, 13.0],
                    "text-justify": "center",
                    "text-anchor": "center",
                    "text-allow-overlap": false,
                    "text-padding": 2.0,
                    "symbol-sort-key": 25,
                ],
                "paint": [
                    "text-color": "#FFFFFF",
                    "text-halo-color": "rgba(15, 23, 42, 0.92)",
                    "text-halo-width": 1.6,
                    "text-opacity": ["interpolate", ["linear"], ["zoom"], 13.6, 0.0, 14.2, 0.96],
                ],
            ],
            // Tier 4 (z15.4+): Stand Badges
            [
                "id": "airport-surface-stand-badges",
                "type": "symbol",
                "source": airportSurfaceSourceId,
                "source-layer": "labels",
                "filter": ["==", ["get", "kind"], "stand"],
                "minzoom": 15.4,
                "layout": [
                    "visibility": chartOnlyVis,
                    "icon-image": ["concat", "surf_badge:", ["get", "badge_id"]],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 15.5, 0.54, 16.8, 0.78],
                    "icon-allow-overlap": false,
                    "icon-padding": 2.0,
                    "symbol-sort-key": 40,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], 15.5, 0.0, 16.1, 0.92],
                ],
            ],
        ]
    }
}
