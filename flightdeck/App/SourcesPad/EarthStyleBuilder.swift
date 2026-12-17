import Foundation
import FlightDeckKit

/// Deterministic MapLibre v8 style compiler separating Base Surface (`Terrain` vs `Satellite`),
/// Offline Aeronautical Chart Packs (`Off`, `US VFR`, `IFR Low`, `IFR High` with strict cycle gating),
/// granular 3D NASR Airspace portrayal, surveyed airport runways, and typed `FPL` route waypoints.
enum EarthStyleBuilder {
    static let emptyFeatureCollection = "{\"type\":\"FeatureCollection\",\"features\":[]}"

    static func hasValidAeroChart(
        config: PadLayerConfiguration,
        resolvedPacks: ResolvedAeroPackSet,
        drapedSectionalManifestUrl: String? = nil,
        hasNativeSectional: Bool? = nil
    ) -> Bool {
        switch config.aeroChart {
        case .none:
            return false
        case .usVfr:
            let nativeAvailable = hasNativeSectional
                ?? !nativeSectionalPaths(config: config, referenceUtc: Date()).isEmpty
            return resolvedPacks.vfrSectional != nil || resolvedPacks.vfrTerminal != nil
                || nativeAvailable
                || drapedSectionalManifestUrl != nil
        case .ifrLow:
            return resolvedPacks.ifrLow != nil
        case .ifrHigh:
            return resolvedPacks.ifrHigh != nil
        }
    }

    /// Style layer id of the GPU-drawn Sectional chart pack.
    static let nativeSectionalLayerId = "vfr-sectional-native"
    /// Dedicated SVS terrain color-relief, hillshade, and water layers (toggled in-place in `.svs`).
    static let svsTerrainReliefLayerId = "svs-terrain-relief"
    static let svsTerrainHillshadeLayerId = "svs-terrain-hillshade"
    static let svsWaterLayerId = "svs-water"
    static let svsWaterwayLayerId = "svs-waterway"
    /// Bundled regional SVS tiered extruded building source & layers (skyline + midrise).
    static let svsBuildingsSourceId = "svs_buildings"
    /// GeoJSON source carrying `BriefingGeoJsonBuilder` output (Leidos briefing hazards).
    static let briefingHazardsSourceId = "briefing_hazards"
    /// GeoJSON source highlighting a tapped or searched airspace polygon boundary.
    static let inspectedAirspaceSourceId = "inspected_airspace_highlight"
    /// GeoJSON source carrying fail-closed Airmass `METAR` / `SPECI` / `PIREP` station features.
    static let weatherStationsSourceId = "weather_stations"
    /// GeoJSON source carrying altitude-filtered Airmass `AIRMET` / `SIGMET` / `G-AIRMET` / `CWA` advisories.
    static let weatherAdvisoriesSourceId = "weather_advisories"
    /// Map-only Airmass station layer IDs (`weather_stations`).
    static let weatherStationLayerIds = [
        "weather-station-ring", "weather-station-pirep", "weather-station-label",
    ]
    /// Map-only Airmass advisory layer IDs (`weather_advisories`).
    static let weatherAdvisoryLayerIds = [
        "weather-advisory-fill", "weather-advisory-outline", "weather-advisory-label",
    ]
    /// Briefing layers drawn on the 2D map only: diamonds and METAR rings clutter the SVS, and the
    /// SVS draws airport badges in its own overlay (`PadSvsTrafficOverlay`).
    /// Everything draped on the ground is 2D only: in the SVS a line or ring painted on the terrain
    /// reads as a frame on the hills, not as a highlight (potato 12-14). The SVS shows volumes and
    /// overlay badges instead, and highlights the selection on them.
    static let briefingMapOnlyLayerIds = [
        "briefing-hazard-diamond", "briefing-metar-ring", "briefing-airport-badge", "briefing-hazard-fill",
        "briefing-hazard-line-casing", "briefing-hazard-line", "briefing-passing-casing", "briefing-passing",
        "briefing-selected-area", "briefing-selected-point",
        "briefing-subselected-area", "briefing-subselected-point",
        "briefing-runway-closed-flash", "briefing-runway-closed-casing", "briefing-runway-closed",
        "briefing-runway-closed-x-flash", "briefing-runway-closed-x",
    ]
    /// Briefing layers drawn in the SVS only: TFR / UAS volumes (§6.2) and the selected volume.
    static let briefingSvsOnlyLayerIds = [
        "briefing-volume-agl", "briefing-volume-msl", "briefing-volume-selected-agl", "briefing-volume-selected-msl",
    ]
    static let svsBuildingsSkylineLayerId = "svs-buildings-skyline"
    static let svsBuildingsMidriseLayerId = "svs-buildings-midrise"

    /// The installed Sectional sheets to draw on the GPU as one chart set, when the US VFR chart
    /// is shown without the 3D terrain drape (which keeps the PMTiles raster); empty for none.
    static func nativeSectionalPaths(config: PadLayerConfiguration, referenceUtc: Date) -> [String] {
        guard config.aeroChart == .usVfr, !config.terrain3D else { return [] }
        return SectionalChartpack.installedPaths(at: referenceUtc)
    }

    static let defaultPlateCornersFlat: [Double] = [
        0.0, 0.01,
        0.01, 0.01,
        0.01, 0.0,
        0.0, 0.0,
    ]

    static func buildEarthStyleJson(
        config: PadLayerConfiguration,
        resolvedPacks: ResolvedAeroPackSet,
        referenceUtcOverride: Date? = nil,
        runwaysGeoJson: String,
        trafficGeoJson: String = emptyFeatureCollection,
        aeroNavGeoJson: String = emptyFeatureCollection,
        airportBeaconsGeoJson: String = emptyFeatureCollection,
        enrouteAirwaysGeoJson: String = emptyFeatureCollection,
        briefingHazardsGeoJson: String = emptyFeatureCollection,
        weatherStationsGeoJson: String = emptyFeatureCollection,
        weatherAdvisoriesGeoJson: String = emptyFeatureCollection,
        drapedSectionalManifestUrl: String? = nil,
        pinnedPlate: PinnedMapPlate? = nil,
        pinnedPlateVisible: Bool = true,
        pinnedPlateOpacity: Double = 0.84,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default,
        ownshipAltitudeFt: Double? = nil,
        briefingReportActive: Bool = false
    ) -> String {
        guard let styleUrl = Bundle.main.url(forResource: "airspace_vfr_sectional", withExtension: "json"),
              let text = try? String(contentsOf: styleUrl, encoding: .utf8),
              let styleData = text.data(using: .utf8),
              var root = (try? JSONSerialization.jsonObject(with: styleData)) as? [String: Any],
              var sources = root["sources"] as? [String: Any],
              let baseLayers = root["layers"] as? [[String: Any]] else {
            return fallbackEmptyStyle
        }

        configureSources(
            &sources,
            config: config,
            resolvedPacks: resolvedPacks,
            referenceUtcOverride: referenceUtcOverride,
            runwaysGeoJson: runwaysGeoJson,
            trafficGeoJson: trafficGeoJson,
            aeroNavGeoJson: aeroNavGeoJson,
            airportBeaconsGeoJson: airportBeaconsGeoJson,
            enrouteAirwaysGeoJson: enrouteAirwaysGeoJson,
            briefingHazardsGeoJson: briefingHazardsGeoJson,
            weatherStationsGeoJson: weatherStationsGeoJson,
            weatherAdvisoriesGeoJson: weatherAdvisoriesGeoJson,
            drapedSectionalManifestUrl: drapedSectionalManifestUrl,
            pinnedPlate: pinnedPlate
        )
        root["sources"] = sources
        root["glyphs"] = AeroChartTileProxy.shared.glyphsTemplateUrl()
            ?? "https://tiles.openfreemap.org/fonts/{fontstack}/{range}.pbf"

        if config.terrain3D {
            root["terrain"] = [
                "source": "terrainSource",
                "exaggeration": 1,
            ]
        } else {
            root.removeValue(forKey: "terrain")
        }

        let initialPlateAlpha = (pinnedPlate != nil && pinnedPlateVisible)
            ? min(max(pinnedPlateOpacity, 0.25), 1.0)
            : 0.0
        let nativeSectional = !nativeSectionalPaths(config: config, referenceUtc: referenceUtcOverride ?? Date()).isEmpty
        root["layers"] = buildEarthLayers(
            from: baseLayers,
            config: config,
            resolvedPacks: resolvedPacks,
            nativeSectional: nativeSectional,
            hasDrapedSectional: drapedSectionalManifestUrl != nil,
            initialPlateOpacity: initialPlateAlpha,
            scaleProfile: scaleProfile,
            ownshipAltitudeFt: ownshipAltitudeFt,
            briefingReportActive: briefingReportActive
        )
        root = MapStylePolicy.applyDefaultStylePolicy(root)

        guard let outData = try? JSONSerialization.data(withJSONObject: root),
              let outStr = String(data: outData, encoding: .utf8) else {
            return text
        }
        return outStr
    }

    // MARK: - Sources (`tileSize: 256` on 256px FAA offline charts + explicit `bounds` + zero online chart fallback)

    private static func configureSources(
        _ sources: inout [String: Any],
        config: PadLayerConfiguration,
        resolvedPacks: ResolvedAeroPackSet,
        referenceUtcOverride: Date?,
        runwaysGeoJson: String,
        trafficGeoJson: String,
        aeroNavGeoJson: String,
        airportBeaconsGeoJson: String,
        enrouteAirwaysGeoJson: String,
        briefingHazardsGeoJson: String,
        weatherStationsGeoJson: String,
        weatherAdvisoriesGeoJson: String,
        drapedSectionalManifestUrl: String?,
        pinnedPlate: PinnedMapPlate?
    ) {
        // Strip template placeholders and online FAA chart URLs so only verified offline packs are used.
        sources.removeValue(forKey: "airspace")
        sources.removeValue(forKey: "vfr_sectional")
        sources.removeValue(forKey: "vfr_sectional_online")
        sources.removeValue(forKey: "vfr_terminal")
        sources.removeValue(forKey: "ifr_low")
        sources.removeValue(forKey: "ifr_high")

        let chartRendered = hasValidAeroChart(
            config: config,
            resolvedPacks: resolvedPacks,
            drapedSectionalManifestUrl: drapedSectionalManifestUrl
        )
        let opaquePaperChart = chartRendered && config.chartOpacity >= 0.92
        let skipDemForOpaque2D = !config.terrain3D && opaquePaperChart

        if skipDemForOpaque2D {
            sources.removeValue(forKey: "terrainSource")
            sources.removeValue(forKey: "hillshadeSource")
        } else {
            // Use Mapterhorn (USGS 3DEP + Copernicus GLO-30, 512px lossless WebP Terrarium) instead of
            // the unmaintained 2018 AWS Mapzen Terrarium archive, which carries +/-32,768 m USGS NED
            // void/overflow spikes (e.g. Culebra Peak, CO z11 425/796). Keeping terrainSource and
            // hillshadeSource identical lets maplibre-rs deduplicate fetches and GPU DEM textures.
            // At tileSize 512, z11 matches z12 256px resolution 1:1 with VFR Sectional drapes, and z12
            // covers global land cleanly at ~15 m/sample without hitting z13 sparse-coverage 404s.
            // Served through the loopback proxy: an installed offline terrain pack first, Mapterhorn
            // online for tiles no pack holds. Offline, the zoom stops at the most detailed pack's
            // so the map overzooms instead of asking for tiles nothing can serve.
            let proxy = AeroChartTileProxy.shared
            proxy.terrainTiles.configure(paths: [ChartSet.terrainRegions, .terrainGlobal].flatMap {
                ChartSheets.installedPaths(at: referenceUtcOverride ?? Date(), set: $0)
            })
            let demMaxZoom = min(opaquePaperChart ? 11 : 12, proxy.terrainMaxZoom())
            let mapterhornDem: [String: Any] = [
                "type": "raster-dem",
                "tiles": [proxy.terrainTileTemplateUrl() ?? TerrainTiles.onlineTemplate],
                "tileSize": 512,
                "encoding": "terrarium",
                "minzoom": 0,
                "maxzoom": demMaxZoom,
                "attribution": "© Mapterhorn",
            ]
            sources["terrainSource"] = mapterhornDem
            sources["hillshadeSource"] = mapterhornDem
        }
        if config.baseSurface != .satellite {
            sources.removeValue(forKey: "satellite")
        } else if opaquePaperChart, var satSrc = sources["satellite"] as? [String: Any] {
            satSrc["maxzoom"] = 8
            sources["satellite"] = satSrc
        }

        AeroChartTileProxy.shared.startIfNeeded()
        AeroChartTileProxy.shared.configureActivePacks(resolvedPacks, referenceUtcOverride: referenceUtcOverride)
        if let basemapPath = Bundle.main.path(forResource: "world_basemap", ofType: "pmtiles") {
            AeroChartTileProxy.shared.configureBasemapArchive(filePath: basemapPath)
        }
        if let fontsUrl = Bundle.main.resourceURL?.appendingPathComponent("fonts", isDirectory: true),
           FileManager.default.fileExists(atPath: fontsUrl.path) {
            AeroChartTileProxy.shared.configureBundledFontsDirectory(fontsUrl)
        }

        let desiredMaxZoom = opaquePaperChart ? 5 : (config.baseSurface == .aeronautical ? 14 : 7)
        let omtMaxZoom = AeroChartTileProxy.shared.isNetworkReachable
            ? desiredMaxZoom
            : min(desiredMaxZoom, AeroChartTileProxy.shared.maxAvailableOfflineBasemapZoom())
        if let offlineBasemapUrl = AeroChartTileProxy.shared.basemapTileTemplateUrl() {
            sources["openmaptiles"] = [
                "type": "vector",
                "tiles": [offlineBasemapUrl],
                "minzoom": 0,
                "maxzoom": omtMaxZoom,
                "attribution": "OpenFreeMap · OpenMapTiles · OpenStreetMap (Offline + Persistent Cache)",
            ]
        } else if var omtSrc = sources["openmaptiles"] as? [String: Any] {
            omtSrc["minzoom"] = 0
            omtSrc["maxzoom"] = omtMaxZoom
            sources["openmaptiles"] = omtSrc
        }

        if config.airspace3D, let airPack = resolvedPacks.airspace {
            sources["airspace"] = [
                "type": "vector",
                "url": "pmtiles://file://\(airPack.filePath)",
                "minzoom": airPack.minZoom,
                "maxzoom": airPack.maxZoom,
                "bounds": airPack.bounds,
            ]
        }

        if let svsBuildingsPath = Bundle.main.path(forResource: "svs_buildings_nj_nyc", ofType: "pmtiles") {
            sources[svsBuildingsSourceId] = [
                "type": "vector",
                "url": "pmtiles://file://\(svsBuildingsPath)",
                "minzoom": 10,
                "maxzoom": 13,
                "bounds": [-74.85, 40.35, -73.45, 41.20],
            ]
        }

        if let surfPack = resolvedPacks.airportSurface {
            sources[airportSurfaceSourceId] = [
                "type": "vector",
                "url": "pmtiles://file://\(surfPack.filePath)",
                "minzoom": surfPack.minZoom,
                "maxzoom": surfPack.maxZoom,
                "bounds": surfPack.bounds,
            ]
        }

        switch config.aeroChart {
        case .none:
            break
        case .usVfr:
            let nativeSectional = !nativeSectionalPaths(config: config, referenceUtc: referenceUtcOverride ?? Date()).isEmpty
            if let secPack = resolvedPacks.vfrSectional, !nativeSectional {
                sources["vfr_sectional"] = chartRasterSourceConfig(for: secPack, terrain3D: config.terrain3D)
            } else if !nativeSectional, let manifestUrl = drapedSectionalManifestUrl {
                sources["vfr_sectional"] = [
                    "type": "raster",
                    "url": manifestUrl,
                    "tileSize": 256,
                ]
            }
            if let tacPack = resolvedPacks.vfrTerminal {
                sources["vfr_terminal"] = chartRasterSourceConfig(for: tacPack, terrain3D: config.terrain3D)
            }
        case .ifrLow:
            if let ifrLowPack = resolvedPacks.ifrLow {
                sources["ifr_low"] = chartRasterSourceConfig(for: ifrLowPack, terrain3D: config.terrain3D)
            }
        case .ifrHigh:
            if let ifrHighPack = resolvedPacks.ifrHigh {
                sources["ifr_high"] = chartRasterSourceConfig(for: ifrHighPack, terrain3D: config.terrain3D)
            }
        }

        if config.baseSurface == .terrain {
            sources["topo_relief"] = [
                "type": "raster",
                "tiles": [
                    "https://services.arcgisonline.com/ArcGIS/rest/services/World_Physical_Map/MapServer/tile/{z}/{y}/{x}",
                ],
                "tileSize": 256,
                "minzoom": 0,
                "maxzoom": 8,
                "attribution": "US National Park Service / Esri Shaded Relief",
            ]
        }

        let effectiveRunwayJson = (config.airportSurface && config.airportRunways)
            ? runwaysGeoJson
            : emptyFeatureCollection
        let rwyObj = (effectiveRunwayJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources["airport_runways"] = [
            "type": "geojson",
            "maxzoom": 18,
            "tolerance": 0.0,
            "buffer": 128,
            "data": rwyObj,
        ]

        // Route polylines and waypoint markers render via native non-tiled GPU tracks (`OVERLAY_PASS`).
        // Traffic and ownship overlays are rendered synchronously at 60 Hz by `PadSvsTrafficOverlay`.
        let effectiveAeroNavJson = (config.aeroNavOverlay && resolvedPacks.waypoints != nil)
            ? aeroNavGeoJson
            : emptyFeatureCollection
        let aeroNavObj = (effectiveAeroNavJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources["aero_nav_points"] = [
            "type": "geojson",
            "maxzoom": 12,
            "buffer": 128,
            "data": aeroNavObj,
        ]
        let effectiveBeaconsJson = (config.aeroNavOverlay && resolvedPacks.waypoints != nil)
            ? airportBeaconsGeoJson
            : emptyFeatureCollection
        let beaconsObj = (effectiveBeaconsJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources["airport_beacons"] = [
            "type": "geojson",
            "maxzoom": 16,
            "buffer": 128,
            "data": beaconsObj,
        ]
        let airwayBands = config.resolvedAirwayBands
        let effectiveAirwaysJson = ((airwayBands.includeLow || airwayBands.includeHigh) && resolvedPacks.cifpProcedures != nil)
            ? enrouteAirwaysGeoJson
            : emptyFeatureCollection
        let airwaysObj = (effectiveAirwaysJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources["enroute_airways"] = [
            "type": "geojson",
            "maxzoom": 16,
            "buffer": 128,
            "data": airwaysObj,
        ]

        // Leidos briefing hazards (TFRs, closed NOTAMs, weather advisories, METAR stations).
        // Always mounted so `syncBriefingHazardsIfNeeded` can update it in place.
        let briefingObj = (briefingHazardsGeoJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources[briefingHazardsSourceId] = [
            "type": "geojson",
            "maxzoom": 14,
            "buffer": 64,
            "data": briefingObj,
        ]
        sources[inspectedAirspaceSourceId] = [
            "type": "geojson",
            "maxzoom": 10,
            "tolerance": 0.0,
            "buffer": 64,
            "data": ["type": "FeatureCollection", "features": []],
        ]

        // Live Airmass station METAR/PIREP rings and altitude-filtered AIRMET/SIGMET advisories.
        let weatherStationsObj = (weatherStationsGeoJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources[weatherStationsSourceId] = [
            "type": "geojson",
            "maxzoom": 14,
            "buffer": 64,
            "data": weatherStationsObj,
        ]
        let weatherAdvisoriesObj = (weatherAdvisoriesGeoJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources[weatherAdvisoriesSourceId] = [
            "type": "geojson",
            "maxzoom": 14,
            "buffer": 64,
            "data": weatherAdvisoriesObj,
        ]

        let plateUrl = (pinnedPlate?.pngFileUrl ?? GeoPdfPlateRenderer.placeholderTransparentPngUrl()).absoluteString
        let flat = (pinnedPlate?.cornersLonLat.count == 8) ? (pinnedPlate?.cornersLonLat ?? defaultPlateCornersFlat) : defaultPlateCornersFlat
        sources["procedure_plate"] = [
            "type": "image",
            "url": plateUrl,
            "coordinates": [
                [flat[0], flat[1]],
                [flat[2], flat[3]],
                [flat[4], flat[5]],
                [flat[6], flat[7]],
            ],
        ]
    }

    private static func chartRasterSourceConfig(
        for pack: InstalledAeroPack,
        terrain3D: Bool
    ) -> [String: Any] {
        // Keep `tileSize: 128` for standard 1.5-2x Retina sampling; low-pitch sharpness comes from
        // 2048px terrain drapes, nadir zoom bias, trilinear 16x anisotropic sampling, and -0.5
        // LOD bias without inflating steep-pitch horizon tile counts.
        let tileSize = 128
        if let templateUrl = AeroChartTileProxy.shared.tileTemplateUrl(
            for: pack.authority,
            effectiveDate: pack.effectiveDate,
            cacheBustGeneration: true
        ) {
            return [
                "type": "raster",
                "tiles": [templateUrl],
                "tileSize": tileSize,
                "minzoom": pack.minZoom,
                "maxzoom": pack.maxZoom,
                "bounds": pack.bounds,
            ]
        }
        return [
            "type": "raster",
            "url": "pmtiles://file://\(pack.filePath)",
            "tileSize": tileSize,
            "minzoom": pack.minZoom,
            "maxzoom": pack.maxZoom,
            "bounds": pack.bounds,
        ]
    }

    // MARK: - Layer Stack Assembly (Base Surface -> Hillshade -> Offline Aero Chart -> Georef Plate -> Airspace -> Route & Runways)

    private static func buildEarthLayers(
        from rawLayers: [[String: Any]],
        config: PadLayerConfiguration,
        resolvedPacks: ResolvedAeroPackSet,
        nativeSectional: Bool,
        hasDrapedSectional: Bool,
        initialPlateOpacity: Double,
        scaleProfile: MapSymbologyScaleProfile,
        ownshipAltitudeFt: Double?,
        briefingReportActive: Bool
    ) -> [[String: Any]] {
        let styleCfg = FlightDeckAeroStyleLayers.resolveStyleConfig(
            preset: config.resolvedStylePreset(briefingReportActive: briefingReportActive),
            overrides: config.styleOverrides
        )
        let isAeroDark = (config.baseSurface == .aeronautical)
        var out: [[String: Any]] = [
            [
                "id": "background",
                "type": "background",
                "paint": ["background-color": isAeroDark ? "#131a24" : "#060e1c"],
            ],
            [
                "id": "antarctic-ice-fill",
                "type": "fill",
                "source": "antarctic-ice",
                "paint": ["fill-color": isAeroDark ? "#1c2633" : "#dce6f0"],
            ],
        ]

        // 1. Physical Base Surface (`Aero Dark` global OpenMapTiles vector, `Terrain` relief, or `Satellite`).
        switch config.baseSurface {
        case .aeronautical:
            out.append(contentsOf: buildDarkAeronauticalBasemapLayers())
        case .terrain:
            out.append([
                "id": "terrain-physical-surface",
                "type": "raster",
                "source": "topo_relief",
                "paint": [
                    "raster-fade-duration": 0,
                    "raster-resampling": "linear",
                ],
            ])
            for layer in rawLayers where (layer["id"] as? String) == "country-boundaries" {
                out.append(layer)
            }
        case .satellite:
            out.append([
                "id": "satellite-surface",
                "type": "raster",
                "source": "satellite",
                "paint": [
                    "raster-fade-duration": 0,
                    "raster-resampling": "linear",
                ],
            ])
            for layer in rawLayers where (layer["id"] as? String) == "country-boundaries" {
                out.append(layer)
            }
        }

        let chartRendered = hasValidAeroChart(
            config: config,
            resolvedPacks: resolvedPacks,
            drapedSectionalManifestUrl: hasDrapedSectional ? "chartset://active" : nil
        )
        let opaquePaperChart = chartRendered && config.chartOpacity >= 0.92

        // 2. Hillshade: subtle DEM relief mounted below chart overlays (skipped on opaque 2D charts).
        if config.terrain3D || !opaquePaperChart {
            out.append([
                "id": "hills",
                "type": "hillshade",
                "source": "hillshadeSource",
                "minzoom": config.baseSurface == .terrain ? 2 : 3,
                "paint": [
                    "hillshade-shadow-color": isAeroDark ? "#070c14" : "#1a2430",
                    "hillshade-highlight-color": isAeroDark ? "#2c3a4d" : "#fffdf5",
                    "hillshade-exaggeration": config.baseSurface == .terrain
                        ? 0.55
                        : (opaquePaperChart && config.terrain3D ? 0.16 : (isAeroDark ? 0.22 : 0.25)),
                ],
            ])
        }

        // 3. Offline Aeronautical Chart Overlay (`US VFR`, `IFR Low`, `IFR High`) — ONLY when cycle is valid!
        let hasDrapedChartpack = !nativeSectional && resolvedPacks.vfrSectional == nil && hasDrapedSectional
        out.append(contentsOf: chartDrapeLayers(
            for: config.aeroChart,
            opacity: config.chartOpacity,
            resolvedPacks: resolvedPacks,
            nativeSectional: nativeSectional,
            hasDrapedSectional: hasDrapedChartpack
        ))

        // 3a. Aviation SVS terrain relief + TAWS hazard bands + hydrography (visible in `.svs` without recreating the map).
        if config.terrain3D || !opaquePaperChart {
            out.append(contentsOf: svsTerrainLayers(mode: config.svsTerrainMode))
        }
        if Bundle.main.path(forResource: "svs_buildings_nj_nyc", ofType: "pmtiles") != nil {
            out.append(contentsOf: svsBuildingLayers())
        }

        // 3b. Georeferenced Procedure Plate Overlay (`ImageSource`, updated live via FFI without recreating the map).
        out.append([
            "id": "procedure-plate-layer",
            "type": "raster",
            "source": "procedure_plate",
            "paint": [
                "raster-opacity": initialPlateOpacity,
                "raster-fade-duration": 0,
                "raster-resampling": "linear",
            ],
        ])

        // 4. Mode-aware & policy-aware 3D NASR Airspace volumes, rims & altitude labels.
        if config.airspace3D, resolvedPacks.airspace != nil {
            out.append(contentsOf: buildAirspaceLayers(
                config: config,
                chartRendered: chartRendered,
                ownshipAltitudeFt: ownshipAltitudeFt,
                styleConfig: styleCfg
            ))
        }

        // 4b. Enroute CIFP Airways (`V`, `T`, `J`, `Q`) + labels below flight plan legs & nav symbols.
        // Always mount the layer when CIFP is valid so `syncEnrouteAirwaysIfNeeded` can toggle bands in-place.
        if config.aeroNavOverlay, config.airwaysMode != .off, resolvedPacks.cifpProcedures != nil {
            let bands = config.resolvedAirwayBands
            let minZ = (bands.includeHigh && !bands.includeLow) ? 5.0 : 6.5
            out.append(contentsOf: buildEnrouteAirwaysLayers(
                sourceName: "enroute_airways",
                onPaperChart: chartRendered,
                minZoom: minZ
            ))
        }

        // 4c. Global ocean & country overview labels (`z0.8..7.0`) placed BELOW aeronautical layers so
        // geographic labels never knock out airports or navaids in MapLibre's collision grid.
        for var layer in rawLayers {
            let id = (layer["id"] as? String) ?? ""
            if id == "ocean-labels" {
                layer["minzoom"] = 0.8
                layer["maxzoom"] = 7.0
                var layout = (layer["layout"] as? [String: Any]) ?? [:]
                layout["text-allow-overlap"] = false
                layout["text-ignore-placement"] = false
                layout["text-padding"] = 18
                layout["symbol-sort-key"] = ["coalesce", ["get", "rank"], 6]
                layer["layout"] = layout
                var paint = (layer["paint"] as? [String: Any]) ?? [:]
                if isAeroDark {
                    paint["text-color"] = "#4d7aa8"
                    paint["text-halo-color"] = "#060d18"
                }
                paint["text-opacity"] = [
                    "interpolate", ["linear"], ["zoom"],
                    0.8, 0.0,
                    1.3, 1.0,
                    6.0, 1.0,
                    6.8, 0.0,
                ]
                layer["paint"] = paint
                out.append(layer)
            } else if id == "country-labels" {
                // Single continuous country-labels layer across z1.0..7.0 prevents the z3.2 hard swap flicker.
                layer["minzoom"] = 1.0
                layer["maxzoom"] = 7.0
                layer["filter"] = [
                    "all",
                    ["==", ["get", "class"], "country"],
                    ["<=", ["coalesce", ["get", "rank"], 4], 4],
                ]
                var layout = (layer["layout"] as? [String: Any]) ?? [:]
                layout["text-allow-overlap"] = false
                layout["text-ignore-placement"] = false
                layout["text-padding"] = 12
                layout["symbol-sort-key"] = ["coalesce", ["get", "rank"], 6]
                layout["text-size"] = [
                    "interpolate", ["linear"], ["zoom"],
                    1.0, 10.5,
                    3.5, 13.0,
                    6.5, 14.5,
                ]
                layer["layout"] = layout
                var paint = (layer["paint"] as? [String: Any]) ?? [:]
                if isAeroDark {
                    paint["text-color"] = "#94acc4"
                    paint["text-halo-color"] = "#0a1019"
                }
                paint["text-opacity"] = [
                    "interpolate", ["linear"], ["zoom"],
                    1.0, 0.0,
                    1.5, 1.0,
                    6.0, 1.0,
                    6.8, 0.0,
                ]
                layer["paint"] = paint
                out.append(layer)
            }
        }

        // 4d. Leidos briefing hazards (design-briefing-map §4.3): above charts, airspace and airways,
        //     below airport surfaces, runways, the flight plan and nav symbols.
        out.append(contentsOf: buildBriefingHazardLayers(
            sourceName: briefingHazardsSourceId,
            onPaperChart: chartRendered
        ))
        out.append(contentsOf: buildWeatherAdvisoryLayers(
            sourceName: weatherAdvisoriesSourceId,
            config: config
        ))
        out.append(contentsOf: buildWeatherStationLayers(
            sourceName: weatherStationsSourceId,
            config: config
        ))
        let highlightClassColor: [Any] = [
            "match",
            ["coalesce", ["get", "class_code"], ""],
            "B", "#0088ff",
            "C", "#c026d3",
            "D", "#0ea5e9",
            "E", "#22c55e",
            ["P", "R", "TFR"], "#ef4444",
            "ADIZ", "#d946ef",
            ["SFRA", "FRZ"], "#f43f5e",
            "FIR", "#14b8a6",
            "UIR", "#818cf8",
            ["MOA", "W", "A"], "#f97316",
            "#38bdf8",
        ]
        let highlightCasingColor = "#070d16"
        let hasExtrudedHighlightVolume: [Any] = [
            "all",
            [">", ["get", "upper_m"], 0.0],
            ["!", ["match", ["get", "class_code"], ["ADIZ", "FIR", "UIR"], true, false]],
        ]
        out.append(contentsOf: [
            [
                "id": "inspected-airspace-fill",
                "type": "fill",
                "source": inspectedAirspaceSourceId,
                "paint": [
                    "fill-color": highlightClassColor,
                    "fill-opacity": 0.16,
                ],
            ],
            [
                "id": "inspected-airspace-outline-casing",
                "type": "line",
                "source": inspectedAirspaceSourceId,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": [
                    "line-cap": "round",
                    "line-join": "round",
                ],
                "paint": [
                    "line-color": highlightCasingColor,
                    "line-width": 6.0,
                    "line-opacity": 0.65,
                ],
            ],
            [
                "id": "inspected-airspace-outline",
                "type": "line",
                "source": inspectedAirspaceSourceId,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": [
                    "line-cap": "round",
                    "line-join": "round",
                ],
                "paint": [
                    "line-color": highlightClassColor,
                    "line-width": 3.4,
                    "line-opacity": 0.92,
                ],
            ],
            [
                "id": "inspected-airspace-volume",
                "type": "fill-extrusion",
                "source": inspectedAirspaceSourceId,
                "filter": hasExtrudedHighlightVolume,
                "paint": [
                    "fill-extrusion-translucent": true,
                    "fill-extrusion-vertical-gradient": true,
                    "fill-extrusion-part": "full",
                    "fill-extrusion-base": ["get", "lower_m"],
                    "fill-extrusion-height": ["get", "upper_m"],
                    "fill-extrusion-base-datum": ["get", "lower_datum"],
                    "fill-extrusion-height-datum": ["get", "upper_datum"],
                    "fill-extrusion-color": highlightClassColor,
                    "fill-extrusion-opacity": 0.36,
                ],
            ],
            [
                "id": "inspected-airspace-rim-floor",
                "type": "line",
                "source": inspectedAirspaceSourceId,
                "filter": [
                    "all",
                    hasExtrudedHighlightVolume,
                    ["==", ["get", "has_floor_rim"], true],
                ],
                "layout": [
                    "line-cap": "round",
                    "line-join": "round",
                ],
                "paint": [
                    "line-elevation": ["get", "lower_m"],
                    "line-elevation-datum": ["get", "lower_datum"],
                    "line-color": highlightClassColor,
                    "line-width": 3.6,
                    "line-opacity": 0.96,
                ],
            ],
            [
                "id": "inspected-airspace-rim-ceiling",
                "type": "line",
                "source": inspectedAirspaceSourceId,
                "filter": hasExtrudedHighlightVolume,
                "layout": [
                    "line-cap": "round",
                    "line-join": "round",
                ],
                "paint": [
                    "line-elevation": ["get", "upper_m"],
                    "line-elevation-datum": ["get", "upper_datum"],
                    "line-color": highlightClassColor,
                    "line-width": 4.0,
                    "line-opacity": 0.98,
                ],
            ],
        ])

        // 5. Detailed airport aprons/taxiways/centerlines (above paper/digital charts, below runways)
        //    -> Crisp vector IAC runways -> runway centerline/threshold details
        //    -> FAA hold-short bars, SPHPS, taxiway badges, hot spots, de-icing pads, ramp freqs, stands
        //    -> flight-plan leg segments & hollow focus rings
        //    -> Stratified nav symbols & labels.
        let hasAirportSurface = config.airportSurface
            && config.airportRunways
            && resolvedPacks.airportSurface != nil
        if hasAirportSurface {
            out.append(contentsOf: buildAirportSurfaceUnderRunwayLayers(
                onPaperChart: chartRendered,
                svsTerrainActive: false
            ))
        }
        let hasAeroWaypoints = config.aeroNavOverlay && resolvedPacks.waypoints != nil
        if hasAeroWaypoints {
            out.append(contentsOf: buildAeroIacRunwayStyleLayers(
                sourceName: "aero_nav_points",
                sourceLayer: nil,
                onPaperChart: chartRendered
            ))
        }
        if config.airportSurface && config.airportRunways {
            out.append(contentsOf: buildAirportRunwayStyleLayers(
                onPaperChart: chartRendered,
                suppressRedundantSurface: hasAeroWaypoints,
                styleConfig: styleCfg
            ))
        }
        if hasAirportSurface {
            out.append(contentsOf: buildAirportSurfaceOverRunwayLayers(
                onPaperChart: chartRendered,
                svsTerrainActive: false
            ))
        }
        // Briefing runway closures go strictly above airport surface & runway pavement markings.
        out.append(contentsOf: buildBriefingRunwayClosureLayers(sourceName: briefingHazardsSourceId))
        // Non-tiled GPU tracks (`maplibre_visionos_set_tracks`) draw in `OVERLAY_PASS` strictly below symbol layers.
        if hasAeroWaypoints {
            out.append(contentsOf: buildPhysicalBeaconStyleLayers(
                onPaperChart: chartRendered,
                scaleProfile: scaleProfile
            ))
            var navLayers = buildAeroNavStratifiedLayers(
                sourceName: "aero_nav_points",
                sourceLayer: nil,
                onPaperChart: chartRendered,
                scaleProfile: scaleProfile,
                stylePreset: config.resolvedStylePreset(briefingReportActive: briefingReportActive),
                styleOverrides: config.styleOverrides
            )
            if !(config.airportSurface && config.airportRunways) {
                navLayers = navLayers.compactMap { layer in
                    guard let id = layer["id"] as? String else { return layer }
                    if id == "aero-airport-detail-symbol" {
                        return nil
                    }
                    if id.hasPrefix("aero-airport-pre-") || id == "aero-point-distant-fallback" {
                        var mutable = layer
                        mutable.removeValue(forKey: "maxzoom")
                        return mutable
                    }
                    return layer
                }
            }
            out.append(contentsOf: navLayers)
        }

        // 5b. Ownship & traffic are rendered synchronously at 60 Hz by `PadSvsTrafficOverlay`.

        return out
    }

    static func svsTerrainLayers(mode: SvsTerrainColorMode) -> [[String: Any]] {
        let initialRamp = SvsTerrainColorRamp.maplibreExpressionObject(
            mode: mode == .mapChart ? .reliefTaws : mode,
            ownshipAltitudeMslM: 914.4,
            ownshipGroundElevationM: 0.0
        )
        return [
            [
                "id": svsTerrainReliefLayerId,
                "type": "color-relief",
                "source": "hillshadeSource",
                "minzoom": 0,
                "layout": ["visibility": "none"],
                "paint": [
                    "color-relief-opacity": 1.0,
                    "color-relief-color": initialRamp,
                ],
            ],
            [
                "id": svsTerrainHillshadeLayerId,
                "type": "hillshade",
                "source": "hillshadeSource",
                "minzoom": 0,
                "layout": ["visibility": "none"],
                "paint": [
                    "hillshade-shadow-color": "#09111b",
                    "hillshade-highlight-color": "#fff8e8",
                    "hillshade-illumination-direction": 315,
                    "hillshade-exaggeration": 0.52,
                ],
            ],
            [
                "id": svsWaterLayerId,
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "water",
                "layout": ["visibility": "none"],
                "paint": [
                    "fill-color": "#143d6b",
                ],
            ],
            [
                "id": svsWaterwayLayerId,
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "waterway",
                "minzoom": 6,
                "layout": [
                    "visibility": "none",
                    "line-join": "round",
                    "line-cap": "round",
                ],
                "paint": [
                    "line-color": "#1c5087",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 6, 0.8, 12, 2.2],
                    "line-opacity": 0.90,
                ],
            ],
        ]
    }

    static func svsBuildingLayers() -> [[String: Any]] {
        let initialBuildingRamp = SvsTerrainColorRamp.buildingExpressionObject(
            ownshipAltitudeMslM: 914.4,
            ownshipGroundElevationM: 0.0
        )
        return [
            [
                "id": svsBuildingsSkylineLayerId,
                "type": "fill-extrusion",
                "source": svsBuildingsSourceId,
                "source-layer": "skyline",
                "minzoom": 9.5,
                "layout": ["visibility": "none"],
                "paint": [
                    "fill-extrusion-height": ["get", "h"],
                    "fill-extrusion-base": ["get", "b"],
                    "fill-extrusion-color": initialBuildingRamp,
                    "fill-extrusion-opacity": [
                        "interpolate", ["linear"], ["zoom"],
                        9.5, 0.0,
                        10.2, 0.92,
                    ],
                    "fill-extrusion-vertical-gradient": true,
                ],
            ],
            [
                "id": svsBuildingsMidriseLayerId,
                "type": "fill-extrusion",
                "source": svsBuildingsSourceId,
                "source-layer": "midrise",
                "minzoom": 11.5,
                "layout": ["visibility": "none"],
                "paint": [
                    "fill-extrusion-height": ["get", "h"],
                    "fill-extrusion-base": ["get", "b"],
                    "fill-extrusion-color": initialBuildingRamp,
                    "fill-extrusion-opacity": [
                        "interpolate", ["linear"], ["zoom"],
                        11.5, 0.0,
                        12.2, 0.88,
                    ],
                    "fill-extrusion-vertical-gradient": true,
                ],
            ],
        ]
    }

    static func chartLayerIds(
        for chart: EarthAeroChart,
        resolvedPacks: ResolvedAeroPackSet,
        hasDrapedSectional: Bool = false
    ) -> [String] {
        switch chart {
        case .none:
            return []
        case .usVfr:
            var ids: [String] = []
            if resolvedPacks.vfrSectional != nil || hasDrapedSectional {
                ids.append("vfr-sectional-drape")
            }
            if resolvedPacks.vfrTerminal != nil { ids.append("vfr-terminal-drape") }
            return ids
        case .ifrLow:
            return resolvedPacks.ifrLow != nil ? ["ifr-low-drape"] : []
        case .ifrHigh:
            return resolvedPacks.ifrHigh != nil ? ["ifr-high-drape"] : []
        }
    }

    /// Equatorial-zoom Schmitt trigger thresholds for binary Sectional <-> TAC switching.
    /// Equatorial zoom is latitude-invariant (constant ground scale), and the 0.50-zoom
    /// hysteresis deadband eliminates pan/elevation chatter with zero semi-transparent overlap.
    static let vfrTerminalEnterEquatorialZoom: Double = 10.15
    static let vfrTerminalExitEquatorialZoom: Double = 9.65

    private static func chartDrapeLayers(
        for chart: EarthAeroChart,
        opacity: Double,
        resolvedPacks: ResolvedAeroPackSet,
        nativeSectional: Bool = false,
        hasDrapedSectional: Bool = false
    ) -> [[String: Any]] {
        let clampedAlpha = min(max(opacity, 0.25), 1.0)
        switch chart {
        case .none:
            return []
        case .usVfr:
            var layers: [[String: Any]] = []
            if nativeSectional {
                layers.append(["id": nativeSectionalLayerId, "type": "custom", "minzoom": 0])
            } else if resolvedPacks.vfrSectional != nil || hasDrapedSectional {
                layers.append([
                    "id": "vfr-sectional-drape",
                    "type": "raster",
                    "source": "vfr_sectional",
                    "minzoom": 0,
                    "paint": [
                        "raster-opacity": clampedAlpha,
                        "raster-fade-duration": 0,
                        "raster-resampling": "linear",
                    ],
                ])
            }
            if resolvedPacks.vfrTerminal != nil {
                layers.append([
                    "id": "vfr-terminal-drape",
                    "type": "raster",
                    "source": "vfr_terminal",
                    "minzoom": 8.6,
                    "paint": [
                        "raster-opacity": 0.0,
                        "raster-fade-duration": 0,
                        "raster-resampling": "linear",
                    ],
                ])
            }
            return layers
        case .ifrLow:
            guard resolvedPacks.ifrLow != nil else { return [] }
            return [
                [
                    "id": "ifr-low-drape",
                    "type": "raster",
                    "source": "ifr_low",
                    "minzoom": 0,
                    "paint": [
                        "raster-opacity": clampedAlpha,
                        "raster-fade-duration": 0,
                        "raster-resampling": "linear",
                    ],
                ],
            ]
        case .ifrHigh:
            guard resolvedPacks.ifrHigh != nil else { return [] }
            return [
                [
                    "id": "ifr-high-drape",
                    "type": "raster",
                    "source": "ifr_high",
                    "minzoom": 0,
                    "paint": [
                        "raster-opacity": clampedAlpha,
                        "raster-fade-duration": 0,
                        "raster-resampling": "linear",
                    ],
                ],
            ]
        }
    }

    // MARK: - Granular & Mode-Aware 3D Airspace Portrayal

    private static func buildAirspaceLayers(
        config: PadLayerConfiguration,
        chartRendered: Bool,
        ownshipAltitudeFt: Double?,
        styleConfig: ResolvedMapStyleConfigModel
    ) -> [[String: Any]] {
        let isIfr: Bool
        let isIfrHigh: Bool
        switch config.airspacePolicy {
        case .autoChart:
            isIfr = styleConfig.airspace.ifrDeemphasis
            isIfrHigh = styleConfig.airspace.highAltitudeSuaOnly
        case .vfrFull:
            isIfr = false
            isIfrHigh = false
        case .ifrDeemphasized:
            isIfr = true
            isIfrHigh = (config.aeroChart == .ifrHigh)
        }

        var filterClauses: [Any] = [
            "all",
            ["!", ["get", "is_enroute_blanket"]],
        ]

        if config.airspaceAltitudeCapEnabled {
            let baseFt = ownshipAltitudeFt ?? 5_000.0
            let capMslM = (baseFt + Double(config.airspaceAltitudeCapAboveFt)) * 0.3048
            filterClauses.append([
                "any",
                ["match", ["get", "class"], ["P", "R", "W", "TFR"], true, false],
                ["<=", ["coalesce", ["get", "lower_m"], 0.0], capMslM],
            ])
        }

        if !config.classG {
            filterClauses.append(["!=", ["get", "class"], "G"])
            filterClauses.append(["!=", ["get", "local_type"], "CLASS_G"])
        }
        if !config.prohibitedRestrictedWarning {
            filterClauses.append(["!", ["match", ["get", "class"], ["P", "R", "W"], true, false]])
        }
        if !config.moaAndAlert {
            filterClauses.append(["!", ["match", ["get", "class"], ["MOA", "A"], true, false]])
        }

        if isIfrHigh {
            filterClauses.append(["match", ["get", "class"], ["P", "R", "W"], true, false])
        } else if isIfr {
            var ifrClasses = ["B", "C", "NSA"]
            if config.prohibitedRestrictedWarning { ifrClasses.append(contentsOf: ["P", "R", "W"]) }
            if config.moaAndAlert { ifrClasses.append(contentsOf: ["MOA", "A"]) }
            if config.classG { ifrClasses.append("G") }
            filterClauses.append(["match", ["get", "class"], ifrClasses, true, false])
        } else if !config.classE5Transition {
            filterClauses.append([
                "!",
                [
                    "match",
                    ["get", "local_type"],
                    ["CLASS_E5", "CLASS_E6", "CLASS_E_OTHER"],
                    true,
                    false,
                ],
            ])
        }

        let isPaperChart = chartRendered
        let bcFillOpacity: Double = isIfr ? 0.04 : (isPaperChart ? 0.13 : 0.23)
        let dFillOpacity: Double = isPaperChart ? 0.10 : 0.19
        let eFillOpacity: Double = isPaperChart ? 0.10 : 0.17
        let moaFillOpacity: Double = isIfr ? 0.025 : (isPaperChart ? 0.03 : 0.10)
        let bcRimOpacity: Double = isIfr ? 0.24 : 0.90
        let bcRimWidth: Double = isIfr ? 1.05 : 2.15

        let volumeColor: [Any] = [
            "match", ["get", "class"],
            "B", "#0072ce",
            "C", "#9e2a7b",
            "D", "#0060b8",
            "E", "#9e2a7b",
            "G", "#475569",
            "P", "#c81d3c",
            "R", "#29489e",
            "W", "#3457b2",
            "A", "#8f3270",
            "MOA", "#8f3270",
            "NSA", "#b02376",
            "#0072ce",
        ]
        let volumeOpacity: [Any] = [
            "match", ["get", "class"],
            "B", bcFillOpacity,
            "C", bcFillOpacity,
            "D", dFillOpacity,
            "E", ["match", ["get", "local_type"], "CLASS_E5", 0.06, eFillOpacity],
            "G", 0.05,
            "P", 0.32,
            "R", 0.22,
            "W", 0.16,
            "A", moaFillOpacity,
            "MOA", moaFillOpacity,
            "NSA", 0.22,
            0.14,
        ]

        let rimColor: [Any] = [
            "match", ["get", "class"],
            "B", "#004c99",
            "C", "#881d69",
            "P", "#a80f2b",
            ["R", "W"], "#223b8a",
            ["A", "MOA", "NSA"], "#881d69",
            "#004c99",
        ]
        let rimWidth: [Any] = [
            "match", ["get", "class"],
            ["B", "C"], bcRimWidth,
            "P", 2.6,
            ["R", "W"], 2.0,
            1.45,
        ]
        let rimOpacity: [Any] = [
            "match", ["get", "class"],
            ["B", "C"], bcRimOpacity,
            "P", 0.98,
            ["R", "W", "NSA"], 0.94,
            isIfr ? 0.48 : 0.88,
        ]

        // Stage airspaces progressively across zoom instead of popping every class at z6:
        // Tier 1 (z5.0+): Class B & hazard SUA (P/R/W/TFR)
        // Tier 2 (z6.6+): Class C & military (MOA/A/TRSA)
        // Tier 3 (z8.0+): Class D, NSA, E transition, G
        let tier1Classes: [Any] = ["match", ["get", "class"], ["B", "P", "R", "W", "TFR"], true, false]
        let tier2Classes: [Any] = ["match", ["get", "class"], ["C", "MOA", "A", "TRSA"], true, false]
        let tier3Classes: [Any] = ["!", ["match", ["get", "class"], ["B", "P", "R", "W", "TFR", "C", "MOA", "A", "TRSA"], true, false]]
        let tiers: [(suffix: String, minZoom: Double, fadeEnd: Double, predicate: [Any])] = [
            ("tier1", 5.0, 5.9, tier1Classes),
            ("tier2", 6.6, 7.5, tier2Classes),
            ("tier3", 8.0, 8.9, tier3Classes),
        ]

        var layers: [[String: Any]] = []
        for tier in tiers {
            let tierFilter: [Any] = ["all", filterClauses, tier.predicate]
            let tieredVolumeOpacity: [Any] = [
                "interpolate", ["linear"], ["zoom"],
                tier.minZoom, 0.0,
                tier.fadeEnd, volumeOpacity,
            ]
            let tieredRimOpacity: [Any] = [
                "interpolate", ["linear"], ["zoom"],
                tier.minZoom, 0.0,
                tier.fadeEnd, rimOpacity,
            ]
            layers.append(contentsOf: [
                [
                    "id": "airspace-rim-surface-solid-\(tier.suffix)",
                    "type": "line",
                    "source": "airspace",
                    "source-layer": "airspace_boundary",
                    "minzoom": tier.minZoom,
                    "filter": [
                        "all",
                        tierFilter,
                        ["==", ["get", "boundary_role"], "surface_floor"],
                    ],
                    "layout": ["line-join": "round", "line-cap": "round"],
                    "paint": [
                        "line-elevation": 3.0,
                        "line-elevation-datum": "agl",
                        "line-color": rimColor,
                        "line-width": rimWidth,
                        "line-opacity": tieredRimOpacity,
                    ],
                ],
                [
                    "id": "airspace-rim-floor-solid-\(tier.suffix)",
                    "type": "line",
                    "source": "airspace",
                    "source-layer": "airspace_boundary",
                    "minzoom": tier.minZoom,
                    "filter": [
                        "all",
                        tierFilter,
                        ["==", ["get", "boundary_role"], "floor"],
                    ],
                    "layout": ["line-join": "round", "line-cap": "round"],
                    "paint": [
                        "line-elevation": ["get", "rim_m"],
                        "line-elevation-datum": ["get", "rim_datum"],
                        "line-color": rimColor,
                        "line-width": rimWidth,
                        "line-opacity": tieredRimOpacity,
                    ],
                ],
                [
                    "id": "airspace-volumes-vfr-\(tier.suffix)",
                    "type": "fill-extrusion",
                    "source": "airspace",
                    "source-layer": "airspace",
                    "minzoom": tier.minZoom,
                    "filter": tierFilter,
                    "paint": [
                        "fill-extrusion-translucent": true,
                        "fill-extrusion-vertical-gradient": true,
                        "fill-extrusion-part": ["get", "part"],
                        "fill-extrusion-base": ["get", "lower_m"],
                        "fill-extrusion-height": ["get", "display_upper_m"],
                        "fill-extrusion-base-datum": ["get", "lower_datum"],
                        "fill-extrusion-height-datum": ["get", "display_upper_datum"],
                        "fill-extrusion-color": volumeColor,
                        "fill-extrusion-opacity": tieredVolumeOpacity,
                    ],
                ],
                [
                    "id": "airspace-rim-ceiling-solid-\(tier.suffix)",
                    "type": "line",
                    "source": "airspace",
                    "source-layer": "airspace_boundary",
                    "minzoom": tier.minZoom,
                    "filter": [
                        "all",
                        tierFilter,
                        ["==", ["get", "boundary_role"], "ceiling"],
                        ["match", ["get", "class"], ["B", "C", "P", "R", "W", "A", "MOA"], true, false],
                    ],
                    "layout": ["line-join": "round", "line-cap": "round"],
                    "paint": [
                        "line-elevation": ["get", "rim_m"],
                        "line-elevation-datum": ["get", "rim_datum"],
                        "line-color": rimColor,
                        "line-width": rimWidth,
                        "line-opacity": tieredRimOpacity,
                    ],
                ],
            ])
        }

        if !isIfr {
            layers.append([
                "id": "airspace-rim-ceiling-dashed",
                "type": "line",
                "source": "airspace",
                "source-layer": "airspace_boundary",
                "minzoom": 8.0,
                "filter": [
                    "all",
                    filterClauses,
                    ["==", ["get", "boundary_role"], "ceiling"],
                    [
                        "any",
                        ["match", ["get", "class"], ["D", "NSA"], true, false],
                        ["match", ["get", "local_type"], ["CLASS_E2", "CLASS_E3", "CLASS_E4"], true, false],
                    ],
                ],
                "layout": ["line-join": "round", "line-cap": "butt"],
                "paint": [
                    "line-elevation": ["get", "rim_m"],
                    "line-elevation-datum": ["get", "rim_datum"],
                    "line-color": ["match", ["get", "class"], "D", "#004c99", "#881d69"],
                    "line-dasharray": [4, 3],
                    "line-width": 1.9,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 8.0, 0.0, 8.9, 0.90],
                ],
            ])
        } else if !isIfrHigh {
            layers.append([
                "id": "airspace-rim-nsa-ifr",
                "type": "line",
                "source": "airspace",
                "source-layer": "airspace_boundary",
                "minzoom": 8.0,
                "filter": [
                    "all",
                    filterClauses,
                    ["==", ["get", "boundary_role"], "ceiling"],
                    ["==", ["get", "class"], "NSA"],
                ],
                "layout": ["line-join": "round", "line-cap": "butt"],
                "paint": [
                    "line-elevation": ["get", "rim_m"],
                    "line-elevation-datum": ["get", "rim_datum"],
                    "line-color": "#9e1c68",
                    "line-dasharray": [4, 3],
                    "line-width": 2.1,
                    "line-opacity": ["interpolate", ["linear"], ["zoom"], 8.0, 0.0, 8.9, 0.94],
                ],
            ])
        }

        let textHaloColor = "#070d16"
        let labelOpacity = isPaperChart ? 0.94 : 0.96
        let themeTag = isPaperChart ? "paper" : "dark"

        // FAA IAC 2 §3.9.4 & Appendix 7 (A-26):
        // - Place sector altitude callouts inside airspace polygons (`pole_of_inaccessibility`),
        //   not straddling perimeter boundary lines.
        // - Show values in hundreds of feet MSL, zero-padded to at least 2 digits (`700' -> 07`).
        // - Prefix `-` ONLY for "to, but not including" (`upper_exclusive`) and `+` ONLY for
        //   "above, not including" (`lower_exclusive`). Surface floor is `SFC`.
        let upperFtExpr: [Any] = [
            "coalesce",
            ["get", "sector_upper_ft"],
            ["get", "upper_ft"],
            ["*", ["coalesce", ["get", "upper_m"], 0], 3.28084],
        ]
        let lowerFtExpr: [Any] = [
            "coalesce",
            ["get", "lower_ft"],
            ["*", ["coalesce", ["get", "lower_m"], 0], 3.28084],
        ]
        let upperHundredsNum: [Any] = ["round", ["/", upperFtExpr, 100]]
        let lowerHundredsNum: [Any] = ["round", ["/", lowerFtExpr, 100]]
        let pad2: ([Any]) -> [Any] = { numExpr in
            [
                "case",
                ["all", [">=", numExpr, 0], ["<", numExpr, 10]],
                ["concat", "0", ["to-string", numExpr]],
                ["to-string", numExpr],
            ]
        }
        let upperHundreds = pad2(upperHundredsNum)
        let lowerHundreds = pad2(lowerHundredsNum)
        let ceilingTag: [Any] = [
            "case",
            ["==", ["get", "upper_exclusive"], true],
            ["concat", "-", upperHundreds],
            upperHundreds,
        ]
        let bcFloorTag: [Any] = [
            "case",
            ["<=", lowerFtExpr, 1.0],
            "SFC",
            ["==", ["get", "lower_exclusive"], true],
            ["concat", "+", lowerHundreds],
            lowerHundreds,
        ]
        let suaLowerTag: [Any] = [
            "case",
            ["<=", lowerFtExpr, 1.0],
            "SFC",
            [">=", lowerFtExpr, 18_000.0],
            ["concat", "FL", lowerHundreds],
            ["==", ["get", "lower_datum"], "agl"],
            ["concat", ["to-string", ["round", lowerFtExpr]], "' AGL"],
            ["==", ["get", "lower_exclusive"], true],
            ["concat", "+", lowerHundreds],
            lowerHundreds,
        ]
        let suaUpperTag: [Any] = [
            "case",
            [">=", upperFtExpr, 60_000.0],
            "UNL",
            [">=", upperFtExpr, 18_000.0],
            ["concat", "FL", upperHundreds],
            ["==", ["get", "upper_exclusive"], true],
            ["concat", "-", upperHundreds],
            upperHundreds,
        ]

        if styleConfig.airspace.showControlledAltitudeLabels, !isIfrHigh {
            let bcShelfOrCoreFilter: ([String]) -> [Any] = { _ in
                [
                    "any",
                    ["match", ["get", "part"], ["full", "floor"], true, false],
                    [
                        "all",
                        ["==", ["get", "part"], "walls"],
                        ["<=", ["coalesce", ["get", "lower_ft"], 1], 0],
                    ],
                ]
            }

            layers.append([
                "id": "airspace-label-class-d",
                "type": "symbol",
                "source": "airspace",
                "source-layer": "airspace",
                "minzoom": 8.8,
                "filter": [
                    "all",
                    filterClauses,
                    ["==", ["get", "class"], "D"],
                    [
                        "any",
                        ["==", ["get", "part"], "full"],
                        [
                            "all",
                            ["==", ["get", "part"], "walls"],
                            ["<=", ["coalesce", ["get", "lower_ft"], 1], 0],
                        ],
                    ],
                ],
                "layout": [
                    "symbol-placement": "point",
                    "icon-image": [
                        "case",
                        ["all", ["==", ["get", "part"], "full"], [">", lowerFtExpr, 1.0]],
                        ["concat", "airspace_tag:D|\(themeTag)|", ceilingTag, "|", bcFloorTag],
                        ["concat", "airspace_tag:D|\(themeTag)|", ceilingTag, "|"],
                    ],
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 8.8, 0.88, 11.5, 1.08],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-padding": 6,
                    "icon-allow-overlap": false,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], 8.8, 0.0, 9.5, labelOpacity],
                ],
            ])

            layers.append([
                "id": "airspace-label-class-b",
                "type": "symbol",
                "source": "airspace",
                "source-layer": "airspace",
                "minzoom": 7.4,
                "filter": [
                    "all",
                    filterClauses,
                    ["==", ["get", "class"], "B"],
                    bcShelfOrCoreFilter(["B"]),
                ],
                "layout": [
                    "symbol-placement": "point",
                    "icon-image": ["concat", "airspace_tag:B|\(themeTag)|", ceilingTag, "|", bcFloorTag],
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 7.4, 0.88, 11.5, 1.08],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-padding": 6,
                    "icon-allow-overlap": false,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], 7.4, 0.0, 8.2, labelOpacity],
                ],
            ])

            layers.append([
                "id": "airspace-label-class-c",
                "type": "symbol",
                "source": "airspace",
                "source-layer": "airspace",
                "minzoom": 8.0,
                "filter": [
                    "all",
                    filterClauses,
                    ["==", ["get", "class"], "C"],
                    bcShelfOrCoreFilter(["C"]),
                ],
                "layout": [
                    "symbol-placement": "point",
                    "icon-image": ["concat", "airspace_tag:C|\(themeTag)|", ceilingTag, "|", bcFloorTag],
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 8.0, 0.88, 11.5, 1.08],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-padding": 6,
                    "icon-allow-overlap": false,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], 8.0, 0.0, 8.8, labelOpacity],
                ],
            ])
        }

        let suaColor: [Any] = [
            "match", ["get", "class"],
            "P", chartRendered ? "#dc2626" : "#ef4444",
            ["R", "W"], chartRendered ? "#2952b3" : "#4e7fe8",
            chartRendered ? "#9e2a7b" : "#c74ca3",
        ]
        layers.append([
            "id": "airspace-label-sua",
            "type": "symbol",
            "source": "airspace",
            "source-layer": "airspace",
            "minzoom": 7.4,
            "filter": [
                "all",
                filterClauses,
                ["match", ["get", "class"], ["P", "R", "W", "MOA", "A", "NSA"], true, false],
                ["match", ["get", "part"], ["full", "roof"], true, false],
            ],
            "layout": [
                "symbol-placement": "point",
                "text-field": [
                    "concat",
                    ["coalesce", ["get", "ident"], ["get", "class"]],
                    "\n",
                    suaLowerTag,
                    "\u{2013}",
                    suaUpperTag,
                ],
                "text-font": ["Noto Sans Bold"],
                "text-size": ["interpolate", ["linear"], ["zoom"], 7.4, 9.5, 12.0, 11.5],
                "text-line-height": 1.05,
                "text-justify": "center",
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-padding": 6,
            ],
            "paint": [
                "text-color": suaColor,
                "text-halo-color": textHaloColor,
                "text-halo-width": 1.6,
                "text-opacity": ["interpolate", ["linear"], ["zoom"], 7.4, 0.0, 8.2, labelOpacity],
            ],
        ])

        return layers
    }

    // MARK: - Global Dark Aeronautical Vector Basemap (`openmaptiles`) & Enroute CIFP Airways

    private static func buildDarkAeronauticalBasemapLayers() -> [[String: Any]] {
        let nameEnExpr: [Any] = [
            "coalesce",
            ["get", "name:en"],
            ["get", "name:latin"],
            ["get", "name"],
        ]
        return [
            [
                "id": "aero-dark-landcover",
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "landcover",
                "paint": [
                    "fill-color": [
                        "match", ["get", "class"],
                        "wood", "#15202b",
                        "forest", "#15202b",
                        "grass", "#151f29",
                        "ice", "#1d2836",
                        "sand", "#1b212a",
                        "#141c26",
                    ],
                    "fill-opacity": 0.55,
                ],
            ],
            [
                "id": "aero-dark-park",
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "park",
                "minzoom": 5,
                "paint": [
                    "fill-color": "#16242d",
                    "fill-opacity": 0.40,
                ],
            ],
            [
                "id": "aero-dark-urban",
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "landuse",
                "minzoom": 5,
                "filter": ["match", ["get", "class"], ["residential", "commercial", "industrial", "suburb"], true, false],
                "paint": [
                    "fill-color": "#1c2533",
                    "fill-opacity": 0.58,
                ],
            ],
            [
                "id": "aero-dark-water",
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "water",
                "paint": [
                    "fill-color": "#080e18",
                ],
            ],
            [
                "id": "aero-dark-waterway",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "waterway",
                "minzoom": 6,
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": "#112136",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 6, 0.6, 12, 1.8],
                    "line-opacity": 0.85,
                ],
            ],
            [
                "id": "aero-dark-buildings",
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "building",
                "minzoom": 13.0,
                "paint": [
                    "fill-color": "#1e2b3d",
                    "fill-outline-color": "#384b66",
                    "fill-opacity": 0.85,
                ],
            ],
            [
                "id": "aero-dark-highways",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "transportation",
                "minzoom": 8,
                "filter": ["match", ["get", "class"], ["motorway", "trunk", "primary"], true, false],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": ["match", ["get", "class"], "motorway", "#28374a", "#1f2b3b"],
                    "line-width": ["interpolate", ["linear"], ["zoom"], 8, 0.55, 13, 1.6],
                    "line-opacity": 0.45,
                ],
            ],
            [
                "id": "aero-dark-state-boundaries",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "boundary",
                "minzoom": 3.5,
                "filter": ["all", ["==", ["get", "admin_level"], 4], ["!=", ["get", "maritime"], 1]],
                "layout": ["line-join": "round", "line-cap": "butt"],
                "paint": [
                    "line-color": "#384c66",
                    "line-dasharray": [4, 3],
                    "line-width": 0.85,
                    "line-opacity": 0.70,
                ],
            ],
            [
                "id": "aero-dark-country-boundaries",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "boundary",
                "filter": ["all", ["==", ["get", "admin_level"], 2], ["!=", ["get", "maritime"], 1]],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": "#526a87",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 1, 0.7, 7, 1.3],
                    "line-opacity": 0.82,
                ],
            ],
            [
                "id": "aero-dark-water-labels",
                "type": "symbol",
                "source": "openmaptiles",
                "source-layer": "water_name",
                "minzoom": 6.5,
                "layout": [
                    "text-field": nameEnExpr,
                    "text-font": ["Noto Sans Italic"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 6.5, 10, 11, 13],
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#456e99",
                    "text-halo-color": "#060c16",
                    "text-halo-width": 1.4,
                ],
            ],
            [
                "id": "aero-dark-state-labels",
                "type": "symbol",
                "source": "openmaptiles",
                "source-layer": "place",
                "minzoom": 3.8,
                "maxzoom": 8.5,
                "filter": ["==", ["get", "class"], "state"],
                "layout": [
                    "text-field": nameEnExpr,
                    "text-font": ["Noto Sans Bold"],
                    "text-transform": "uppercase",
                    "text-padding": 12,
                    "symbol-sort-key": ["coalesce", ["get", "rank"], 4],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 4.0, 9.5, 7.5, 12.0],
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#566e8c",
                    "text-halo-color": "#09101a",
                    "text-halo-width": 1.4,
                    "text-opacity": [
                        "interpolate", ["linear"], ["zoom"],
                        3.8, 0.0,
                        4.4, 1.0,
                        7.5, 1.0,
                        8.3, 0.0,
                    ],
                ],
            ],
            [
                "id": "aero-dark-city-labels",
                "type": "symbol",
                "source": "openmaptiles",
                "source-layer": "place",
                "minzoom": 5.2,
                "filter": [
                    "all",
                    ["match", ["get", "class"], ["city", "town"], true, false],
                    ["<=", ["coalesce", ["get", "rank"], 8], 7],
                ],
                "layout": [
                    "text-field": nameEnExpr,
                    "text-font": ["Noto Sans Regular"],
                    "symbol-sort-key": ["coalesce", ["get", "rank"], 8],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 5.5, 10, 11, 12.5],
                    "text-padding": 8,
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#7388a3",
                    "text-halo-color": "#0a1019",
                    "text-halo-width": 1.4,
                    "text-opacity": [
                        "interpolate", ["linear"], ["zoom"],
                        5.2, 0.0,
                        5.8, 1.0,
                    ],
                ],
            ],
            [
                "id": "aero-dark-peak-labels",
                "type": "symbol",
                "source": "openmaptiles",
                "source-layer": "mountain_peak",
                "minzoom": 8.5,
                "layout": [
                    "text-field": ["concat", nameEnExpr, " ", ["to-string", ["round", ["coalesce", ["get", "ele_ft"], 0]]], "'"],
                    "text-font": ["Noto Sans Italic"],
                    "text-size": 9.5,
                    "text-padding": 10,
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#7b8fa8",
                    "text-halo-color": "#0a1019",
                    "text-halo-width": 1.3,
                ],
            ],
        ]
    }

    /// Runway closures (§5.2): whole runway = red dashed line + X at each end; partial =
    /// red line over the closed part only; scheduled = amber dashed line (closed at some hours).
    private static func buildBriefingRunwayClosureLayers(sourceName: String) -> [[String: Any]] {
        let casing = AvionicsColorSystem.background.hex
        let kindIs: (String) -> [Any] = { ["==", ["get", "kind"], $0] }
        let isAnyClosureX: [Any] = [
            "any",
            ["==", ["get", "kind"], "runway_closed_end"],
            ["==", ["get", "kind"], "runway_closed_partial_x"],
        ]
        let isSelectedExpr: [Any] = [
            "any",
            ["==", ["get", "selected"], true],
            ["==", ["get", "is_selected"], true],
        ]
        let color: [Any] = ["case", ["==", ["get", "scheduled"], true], AvionicsColorSystem.caution.hex, AvionicsColorSystem.warning.hex]
        return [
            // Flashing outer red highlight halo along the closed runway centerline during active briefing.
            [
                "id": "briefing-runway-closed-flash",
                "type": "line",
                "source": sourceName,
                "filter": kindIs("runway_closed"),
                "minzoom": 9.0,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-cap": "round"],
                "paint": [
                    "line-color": AvionicsColorSystem.warning.hex,
                    "line-width": [
                        "interpolate", ["exponential", 2.0], ["zoom"],
                        9.0, ["case", isSelectedExpr, 14.0, 10.0],
                        14.0, ["case", isSelectedExpr, 34.0, 26.0],
                        16.0, ["case", isSelectedExpr, 44.0, 32.0],
                    ],
                    "line-opacity": 0.75,
                ],
            ],
            // Whole & partial runway closures: red stripe over closed extent + IAC X markers.
            [
                "id": "briefing-runway-closed-casing",
                "type": "line",
                "source": sourceName,
                "filter": kindIs("runway_closed"),
                "minzoom": 9.0,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-cap": "butt"],
                "paint": [
                    "line-color": casing,
                    "line-width": ["interpolate", ["exponential", 2.0], ["zoom"], 9.0, 6.0, 14.0, 20.0],
                ],
            ],
            [
                "id": "briefing-runway-closed",
                "type": "line",
                "source": sourceName,
                "filter": kindIs("runway_closed"),
                "minzoom": 9.0,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-cap": "butt"],
                "paint": [
                    "line-color": color,
                    "line-width": ["interpolate", ["exponential", 2.0], ["zoom"], 9.0, 3.5, 14.0, 13.0],
                    "line-dasharray": [2.0, 1.2],
                ],
            ],
            [
                "id": "briefing-runway-closed-x-flash",
                "type": "circle",
                "source": sourceName,
                "filter": isAnyClosureX,
                "minzoom": 9.5,
                "paint": [
                    "circle-radius": [
                        "interpolate", ["linear"], ["zoom"],
                        9.5, ["case", isSelectedExpr, 16.0, 12.0],
                        14.0, ["case", isSelectedExpr, 26.0, 20.0],
                    ],
                    "circle-color": "rgba(255, 56, 56, 0.24)",
                    "circle-stroke-width": 2.5,
                    "circle-stroke-color": AvionicsColorSystem.warning.hex,
                    "circle-opacity": 0.85,
                    "circle-stroke-opacity": 0.9,
                    "circle-pitch-scale": "viewport",
                    "circle-pitch-alignment": "viewport",
                ],
            ],
            [
                "id": "briefing-runway-closed-x",
                "type": "symbol",
                "source": sourceName,
                "filter": isAnyClosureX,
                "minzoom": 9.5,
                "layout": [
                    "icon-image": "\(BriefingSpriteProvider.namespace):rwyx",
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 9.5, 0.85, 14.0, 1.25],
                    "icon-allow-overlap": true,
                    "icon-ignore-placement": true,
                ],
            ],
        ]
    }

    private static func buildBriefingHazardLayers(
        sourceName: String,
        onPaperChart: Bool
    ) -> [[String: Any]] {
        let casing = AvionicsColorSystem.background.hex
        // Areas: warning red / caution amber / advisory slate (not the blue of class B labels).
        let severityColor: [Any] = [
            "match", ["get", "severity"],
            "warning", AvionicsColorSystem.warning.hex,
            "caution", AvionicsColorSystem.caution.hex,
            "#8c99ad",
        ]
        let flightCategoryColor: [Any] = [
            "match", ["get", "flight_cat"],
            "VFR", "#2fbf5b",
            "MVFR", "#3b82f6",
            "IFR", "#ef4444",
            "LIFR", "#d946ef",
            "#8c99ad",
        ]
        let isArea: [Any] = ["==", ["geometry-type"], "Polygon"]
        let kindIs: (String) -> [Any] = { ["==", ["get", "kind"], $0] }
        return [
            [
                "id": "briefing-hazard-fill",
                "type": "fill",
                "source": sourceName,
                "filter": isArea,
                "paint": [
                    "fill-color": severityColor,
                    "fill-opacity": onPaperChart ? 0.20 : 0.28,
                ],
            ],
            [
                "id": "briefing-hazard-line-casing",
                "type": "line",
                "source": sourceName,
                "filter": isArea,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": casing,
                    "line-width": ["interpolate", ["linear"], ["zoom"], 5.0, 3.6, 11.0, 6.0],
                    "line-opacity": 0.85,
                ],
            ],
            [
                "id": "briefing-hazard-line",
                "type": "line",
                "source": sourceName,
                "filter": isArea,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": severityColor,
                    "line-width": ["interpolate", ["linear"], ["zoom"], 5.0, 2.0, 11.0, 3.6],
                    "line-opacity": 1.0,
                ],
            ],
            // SVS only (§6.2): translucent volumes with a floor and a ceiling for TFRs and UAS areas.
            // "agl" puts each vertex on the terrain under it (renderer ElevationDatum::VertexAgl).
            [
                "id": "briefing-volume-agl",
                "type": "fill-extrusion",
                "source": sourceName,
                "filter": ["all", isArea, ["==", ["get", "volume"], true], ["==", ["get", "datum"], "agl"]],
                "layout": ["visibility": "none"],
                "paint": [
                    "fill-extrusion-translucent": true,
                    "fill-extrusion-vertical-gradient": true,
                    "fill-extrusion-base": ["get", "base_m"],
                    "fill-extrusion-height": ["get", "top_m"],
                    "fill-extrusion-base-datum": "agl",
                    "fill-extrusion-height-datum": "agl",
                    "fill-extrusion-color": severityColor,
                    "fill-extrusion-opacity": 0.32,
                ],
            ],
            [
                "id": "briefing-volume-msl",
                "type": "fill-extrusion",
                "source": sourceName,
                "filter": ["all", isArea, ["==", ["get", "volume"], true], ["==", ["get", "datum"], "msl"]],
                "layout": ["visibility": "none"],
                "paint": [
                    "fill-extrusion-translucent": true,
                    "fill-extrusion-vertical-gradient": true,
                    "fill-extrusion-base": ["get", "base_m"],
                    "fill-extrusion-height": ["get", "top_m"],
                    "fill-extrusion-base-datum": "msl",
                    "fill-extrusion-height-datum": "msl",
                    "fill-extrusion-color": severityColor,
                    "fill-extrusion-opacity": 0.32,
                ],
            ],
            // SVS: the selected volume in cyan, drawn over its severity volume.
            [
                "id": "briefing-volume-selected-agl",
                "type": "fill-extrusion",
                "source": sourceName,
                "filter": ["all", isArea, ["==", ["get", "volume"], true], ["==", ["get", "datum"], "agl"],
                           ["==", ["get", "selected"], true]],
                "layout": ["visibility": "none"],
                "paint": [
                    "fill-extrusion-translucent": true,
                    "fill-extrusion-base": ["get", "base_m"],
                    "fill-extrusion-height": ["get", "top_m"],
                    "fill-extrusion-base-datum": "agl",
                    "fill-extrusion-height-datum": "agl",
                    "fill-extrusion-color": AvionicsColorSystem.commanded.hex,
                    "fill-extrusion-opacity": 0.45,
                ],
            ],
            [
                "id": "briefing-volume-selected-msl",
                "type": "fill-extrusion",
                "source": sourceName,
                "filter": ["all", isArea, ["==", ["get", "volume"], true], ["==", ["get", "datum"], "msl"],
                           ["==", ["get", "selected"], true]],
                "layout": ["visibility": "none"],
                "paint": [
                    "fill-extrusion-translucent": true,
                    "fill-extrusion-base": ["get", "base_m"],
                    "fill-extrusion-height": ["get", "top_m"],
                    "fill-extrusion-base-datum": "msl",
                    "fill-extrusion-height-datum": "msl",
                    "fill-extrusion-color": AvionicsColorSystem.commanded.hex,
                    "fill-extrusion-opacity": 0.45,
                ],
            ],
            // Route segment inside an area during the flight (§5.4): a casing plus a severity line,
            // drawn over the magenta route so the pilot sees where it applies.
            [
                "id": "briefing-passing-casing",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "passing_segment"],
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": casing,
                    "line-width": ["interpolate", ["linear"], ["zoom"], 6.0, 7.0, 12.0, 12.0],
                ],
            ],
            [
                "id": "briefing-passing",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "passing_segment"],
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": severityColor,
                    "line-width": ["interpolate", ["linear"], ["zoom"], 6.0, 4.0, 12.0, 7.0],
                ],
            ],
            // Selected item (panel): a bright cyan outline on top of its area.
            [
                "id": "briefing-selected-area",
                "type": "line",
                "source": sourceName,
                "filter": ["all", isArea, ["any", ["==", ["get", "selected"], true], ["==", ["get", "is_selected"], true]]],
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": AvionicsColorSystem.commanded.hex,
                    "line-width": ["interpolate", ["linear"], ["zoom"], 5.0, 3.5, 11.0, 6.0],
                ],
            ],
            // Selected point (badge, diamond, METAR): a cyan ring under the symbol.
            [
                "id": "briefing-selected-point",
                "type": "circle",
                "source": sourceName,
                "filter": ["all", ["==", ["geometry-type"], "Point"], ["any", ["==", ["get", "selected"], true], ["==", ["get", "is_selected"], true]]],
                "paint": [
                    "circle-radius": ["interpolate", ["linear"], ["zoom"], 5.0, 16.0, 11.0, 24.0],
                    "circle-color": "rgba(0,255,255,0.22)",
                    "circle-stroke-width": 3.0,
                    "circle-stroke-color": AvionicsColorSystem.commanded.hex,
                    "circle-pitch-scale": "viewport",
                    "circle-pitch-alignment": "viewport",
                ],
            ],
            // In-cluster sub-selected pulse highlights (METAR/UAS cluster pills without moving camera).
            [
                "id": "briefing-subselected-area",
                "type": "line",
                "source": sourceName,
                "filter": ["all", isArea, ["==", ["get", "sub_selected"], true]],
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "paint": [
                    "line-color": "#FFFFFF",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 5.0, 4.5, 11.0, 7.5],
                ],
            ],
            [
                "id": "briefing-subselected-point",
                "type": "circle",
                "source": sourceName,
                "filter": ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "sub_selected"], true]],
                "paint": [
                    "circle-radius": ["interpolate", ["linear"], ["zoom"], 5.0, 20.0, 11.0, 28.0],
                    "circle-color": "rgba(255,255,255,0.20)",
                    "circle-stroke-width": 3.5,
                    "circle-stroke-color": "#FFFFFF",
                    "circle-pitch-scale": "viewport",
                    "circle-pitch-alignment": "viewport",
                ],
            ],
            // METAR flight category: a coloured ring around the station.
            [
                "id": "briefing-metar-ring",
                "type": "circle",
                "source": sourceName,
                "filter": kindIs("metar_ring"),
                "minzoom": 6.0,
                "paint": [
                    "circle-radius": ["interpolate", ["linear"], ["zoom"], 6.0, 7.0, 11.0, 12.0],
                    "circle-color": "rgba(0,0,0,0)",
                    "circle-stroke-width": ["interpolate", ["linear"], ["zoom"], 6.0, 2.4, 11.0, 3.4],
                    "circle-stroke-color": flightCategoryColor,
                    "circle-pitch-scale": "viewport",
                    "circle-pitch-alignment": "viewport",
                ],
            ],
            // Obstacles / NAVAIDs / PIREPs: small diamonds, only when zoomed in.
            [
                "id": "briefing-hazard-diamond",
                "type": "symbol",
                "source": sourceName,
                "filter": kindIs("hazard_diamond"),
                "minzoom": 9.0,
                "layout": [
                    "icon-image": ["concat", "\(BriefingSpriteProvider.namespace):", ["get", "badge_id"]],
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 9.0, 0.7, 13.0, 1.0],
                    "icon-allow-overlap": true,
                    "symbol-sort-key": ["get", "sort"],
                ],
            ],
            // One badge per airport: count of its NOTAMs on the worst severity's colour, standing
            // on the airport, above runways and the route; the worst item as a readable line.
            [
                "id": "briefing-airport-badge",
                "type": "symbol",
                "source": sourceName,
                "filter": kindIs("airport_badge"),
                "layout": [
                    "icon-image": ["concat", "\(BriefingSpriteProvider.namespace):", ["get", "badge_id"]],
                    "icon-anchor": "bottom",
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": ["interpolate", ["linear"], ["zoom"], 4.0, 0.72, 8.0, 0.92, 12.0, 1.08],
                    "icon-allow-overlap": true,
                    "icon-ignore-placement": true,
                    "symbol-sort-key": ["get", "sort"],
                    "text-field": ["coalesce", ["get", "label"], ""],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 6.0, 11.5, 12.0, 13.5],
                    "text-anchor": "left",
                    "text-offset": [1.5, -1.1],
                    "text-max-width": 16.0,
                    "text-optional": true,
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": [
                        "match", ["get", "severity"],
                        "warning", "#ff8a80",
                        "caution", "#ffc857",
                        "#d6dbe3",
                    ],
                    "text-halo-color": casing,
                    "text-halo-width": 2.2,
                ],
            ],
        ]
    }

    private static func buildWeatherAdvisoryLayers(
        sourceName: String,
        config: PadLayerConfiguration
    ) -> [[String: Any]] {
        let casing = AvionicsColorSystem.background.hex
        let vis = (config.weatherMasterStub && config.airmetSigmetStub) ? "visible" : "none"
        let severityColor: [Any] = [
            "match", ["get", "severity"],
            "warning", AvionicsColorSystem.warning.hex,
            "caution", AvionicsColorSystem.caution.hex,
            "#8c99ad",
        ]
        return [
            [
                "id": "weather-advisory-fill",
                "type": "fill",
                "source": sourceName,
                "filter": ["==", ["geometry-type"], "Polygon"],
                "layout": ["visibility": vis],
                "paint": [
                    "fill-color": severityColor,
                    "fill-opacity": ["coalesce", ["get", "fill_opacity"], 0.16],
                ],
            ],
            [
                "id": "weather-advisory-outline",
                "type": "line",
                "source": sourceName,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": [
                    "line-join": "round",
                    "line-cap": "round",
                    "visibility": vis,
                ],
                "paint": [
                    "line-color": severityColor,
                    "line-width": ["interpolate", ["linear"], ["zoom"], 4.0, 1.8, 10.0, 3.0],
                    "line-opacity": ["case", ["==", ["get", "stale"], true], 0.45, 0.92],
                ],
            ],
            [
                "id": "weather-advisory-label",
                "type": "symbol",
                "source": sourceName,
                "minzoom": 5.5,
                "layout": [
                    "text-field": ["coalesce", ["get", "label"], ""],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": 11.0,
                    "text-optional": true,
                    "visibility": vis,
                ],
                "paint": [
                    "text-color": severityColor,
                    "text-halo-color": casing,
                    "text-halo-width": 2.0,
                ],
            ],
        ]
    }

    private static func buildWeatherStationLayers(
        sourceName: String,
        config: PadLayerConfiguration
    ) -> [[String: Any]] {
        let casing = AvionicsColorSystem.background.hex
        let vis = (config.weatherMasterStub && config.flightCategoryMetarStub) ? "visible" : "none"
        let flightCategoryColor: [Any] = [
            "match", ["get", "flight_cat"],
            "VFR", "#2fbf5b",
            "MVFR", "#3b82f6",
            "IFR", "#ef4444",
            "LIFR", "#d946ef",
            "#8c99ad",
        ]
        return [
            [
                "id": "weather-station-ring",
                "type": "circle",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "metar_ring"],
                "minzoom": 5.5,
                "layout": ["visibility": vis],
                "paint": [
                    "circle-radius": ["interpolate", ["linear"], ["zoom"], 5.5, 6.5, 11.0, 11.5],
                    "circle-color": "rgba(0,0,0,0)",
                    "circle-stroke-width": ["interpolate", ["linear"], ["zoom"], 5.5, 2.2, 11.0, 3.2],
                    "circle-stroke-color": flightCategoryColor,
                    "circle-stroke-opacity": ["case", ["==", ["get", "stale"], true], 0.45, 0.95],
                    "circle-pitch-scale": "viewport",
                    "circle-pitch-alignment": "viewport",
                ],
            ],
            [
                "id": "weather-station-pirep",
                "type": "circle",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "pirep_diamond"],
                "minzoom": 6.5,
                "layout": ["visibility": vis],
                "paint": [
                    "circle-radius": 5.0,
                    "circle-color": "#fbbf24",
                    "circle-stroke-color": casing,
                    "circle-stroke-width": 1.6,
                    "circle-opacity": ["case", ["==", ["get", "stale"], true], 0.45, 0.92],
                    "circle-pitch-scale": "viewport",
                    "circle-pitch-alignment": "viewport",
                ],
            ],
            [
                "id": "weather-station-label",
                "type": "symbol",
                "source": sourceName,
                "minzoom": 7.5,
                "layout": [
                    "text-field": ["coalesce", ["get", "label"], ""],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": 10.5,
                    "text-anchor": "top",
                    "text-offset": [0.0, 1.1],
                    "text-optional": true,
                    "visibility": vis,
                ],
                "paint": [
                    "text-color": flightCategoryColor,
                    "text-halo-color": casing,
                    "text-halo-width": 2.0,
                    "text-opacity": ["case", ["==", ["get", "stale"], true], 0.55, 0.95],
                ],
            ],
        ]
    }

    private static func buildEnrouteAirwaysLayers(
        sourceName: String,
        onPaperChart: Bool,
        minZoom: Double
    ) -> [[String: Any]] {
        let colorExpr: [Any] = [
            "match", ["get", "family"],
            "rnav_low", onPaperChart ? "#0e7490" : "#38a6d6",
            "jet", onPaperChart ? "#3f4c85" : "#6c7eb5",
            "rnav_high", onPaperChart ? "#0d7d8c" : "#2eb8c6",
            onPaperChart ? "#234a78" : "#5d83ab",
        ]
        return [
            [
                "id": "enroute-airways-line",
                "type": "line",
                "source": sourceName,
                "minzoom": minZoom,
                "metadata": ["maplibre-rs:terrain-structure": "overlay"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": colorExpr,
                    "line-width": ["interpolate", ["linear"], ["zoom"], 6.0, 0.9, 11.0, 1.45],
                    "line-opacity": onPaperChart ? 0.55 : 0.68,
                ],
            ],
            [
                "id": "enroute-airways-label",
                "type": "symbol",
                "source": sourceName,
                "minzoom": max(minZoom + 0.8, 7.2),
                "layout": [
                    "symbol-placement": "line",
                    "symbol-spacing": 260,
                    "text-field": ["get", "ident"],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": 10.0,
                    "text-rotation-alignment": "map",
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": colorExpr,
                    "text-halo-color": "#000000",
                    "text-halo-width": 1.8,
                    "text-opacity": onPaperChart ? 0.85 : 0.92,
                ],
            ],
        ]
    }

    // MARK: - Typed EFB / GCS Flight Plan Route & Airport Runway Style Layers

    private static func buildRouteLegStyleLayers(
        sourceName: String,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        let darkCasing = AvionicsColorSystem.background.hex
        let activePlan = AvionicsColorSystem.plan.hex
        let futureColor = AvionicsColorSystem.value.hex
        let pastMuted = AvionicsColorSystem.disabled.hex
        let cautionAmber = AvionicsColorSystem.caution.hex
        let missedColor = AvionicsColorSystem.value.hex
        let stepdownCyan = AvionicsColorSystem.commanded.hex
        let coreW = Double(scaleProfile.routeCoreWidth)
        let casingW = Double(scaleProfile.routeCasingWidth)

        let overlayMeta: [String: Any] = ["maplibre-rs:terrain-structure": "overlay"]

        return [
            [
                "id": "flight-plan-corridor-wall",
                "type": "fill-extrusion",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "corridor_wall"],
                "paint": [
                    "fill-extrusion-translucent": true,
                    "fill-extrusion-vertical-gradient": true,
                    "fill-extrusion-base": ["get", "base_m"],
                    "fill-extrusion-height": ["get", "height_m"],
                    "fill-extrusion-base-datum": "msl",
                    "fill-extrusion-height-datum": "msl",
                    "fill-extrusion-color": [
                        "match", ["get", "corridor_role"],
                        "stepdown", stepdownCyan,
                        activePlan,
                    ],
                    "fill-extrusion-opacity": 0.30,
                ],
            ],
            [
                "id": "flight-plan-corridor-post",
                "type": "fill-extrusion",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "corridor_post"],
                "paint": [
                    "fill-extrusion-translucent": true,
                    "fill-extrusion-base": ["get", "base_m"],
                    "fill-extrusion-height": ["get", "height_m"],
                    "fill-extrusion-base-datum": "msl",
                    "fill-extrusion-height-datum": "msl",
                    "fill-extrusion-color": [
                        "match", ["get", "corridor_role"],
                        "stepdown", stepdownCyan,
                        activePlan,
                    ],
                    "fill-extrusion-opacity": 0.55,
                ],
            ],
            [
                "id": "flight-plan-corridor-centerline",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "corridor_centerline"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-elevation": ["get", "elev_m"],
                    "line-elevation-datum": "msl",
                    "line-color": [
                        "match", ["get", "corridor_role"],
                        "stepdown", stepdownCyan,
                        activePlan,
                    ],
                    "line-width": 4.2,
                    "line-opacity": 0.95,
                ],
            ],
            [
                "id": "flight-plan-past-casing",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "past_leg"],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": darkCasing,
                    "line-width": casingW * 0.65,
                    "line-opacity": 0.55,
                ],
            ],
            [
                "id": "flight-plan-past-core",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "past_leg"],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": pastMuted,
                    "line-dasharray": [4, 3],
                    "line-width": coreW * 0.65,
                    "line-opacity": 0.75,
                ],
            ],
            [
                "id": "flight-plan-planned-casing",
                "type": "line",
                "source": sourceName,
                "filter": ["in", ["get", "kind"], ["literal", ["planned_leg", "kml_track"]]],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": darkCasing,
                    "line-width": casingW * 0.88,
                    "line-opacity": 0.88,
                ],
            ],
            [
                "id": "flight-plan-planned-core",
                "type": "line",
                "source": sourceName,
                "filter": ["in", ["get", "kind"], ["literal", ["planned_leg", "kml_track"]]],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": futureColor,
                    "line-width": coreW * 0.86,
                    "line-opacity": 0.96,
                ],
            ],
            [
                "id": "flight-plan-active-casing",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "active_leg"],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": darkCasing,
                    "line-width": casingW * 1.15,
                    "line-opacity": 0.94,
                ],
            ],
            [
                "id": "flight-plan-active-core",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "active_leg"],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": activePlan,
                    "line-width": coreW * 1.18,
                    "line-opacity": 0.98,
                ],
            ],
            [
                "id": "flight-plan-missed-leg",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "missed_leg"],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "butt"],
                "paint": [
                    "line-color": missedColor,
                    "line-dasharray": [5, 4],
                    "line-width": coreW * 0.72,
                    "line-opacity": 0.90,
                ],
            ],
            [
                "id": "flight-plan-preview-leg",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "preview_leg"],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "butt"],
                "paint": [
                    "line-color": cautionAmber,
                    "line-dasharray": [6, 4],
                    "line-width": coreW * 0.85,
                    "line-opacity": 0.94,
                ],
            ],
            [
                "id": "flight-plan-preview-missed-leg",
                "type": "line",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "preview_missed_leg"],
                "metadata": overlayMeta,
                "layout": ["line-join": "round", "line-cap": "butt"],
                "paint": [
                    "line-color": missedColor,
                    "line-dasharray": [4, 4],
                    "line-width": coreW * 0.65,
                    "line-opacity": 0.85,
                ],
            ],
        ]
    }

    private static func buildRouteWaypointHighlightLayers(
        sourceName: String,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        let darkCasing = AvionicsColorSystem.background.hex
        let activePlan = AvionicsColorSystem.plan.hex
        let cautionAmber = AvionicsColorSystem.caution.hex
        let futureColor = AvionicsColorSystem.value.hex
        let adaptive = Double(scaleProfile.adaptiveScale)
        return [
            [
                "id": "flight-plan-preview-dot",
                "type": "circle",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "preview_waypoint"],
                "paint": [
                    "circle-radius": 5.0 * adaptive,
                    "circle-color": cautionAmber,
                    "circle-stroke-width": 2.0 * adaptive,
                    "circle-stroke-color": darkCasing,
                    "circle-pitch-scale": "viewport",
                    "circle-pitch-alignment": "viewport",
                ],
            ],
            [
                "id": "flight-plan-waypoint-ring",
                "type": "circle",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "waypoint"],
                "paint": [
                    "circle-radius": 6.4 * adaptive,
                    "circle-color": "rgba(11, 13, 17, 0.08)",
                    "circle-stroke-width": 1.6 * adaptive,
                    "circle-stroke-color": futureColor,
                    "circle-stroke-opacity": 0.72,
                ],
            ],
            [
                "id": "flight-plan-waypoint-flyover",
                "type": "circle",
                "source": sourceName,
                "filter": ["all", ["==", ["get", "kind"], "waypoint"], ["==", ["get", "is_fly_over"], true]],
                "paint": [
                    "circle-radius": 9.2 * adaptive,
                    "circle-color": "rgba(11, 13, 17, 0.0)",
                    "circle-stroke-width": 1.7 * adaptive,
                    "circle-stroke-color": futureColor,
                    "circle-stroke-opacity": 0.9,
                ],
            ],
            [
                "id": "flight-plan-waypoint-active",
                "type": "circle",
                "source": sourceName,
                "filter": ["==", ["get", "kind"], "active_waypoint"],
                "paint": [
                    "circle-radius": 9.2 * adaptive,
                    "circle-color": "rgba(232, 80, 232, 0.12)",
                    "circle-stroke-width": 2.4 * adaptive,
                    "circle-stroke-color": activePlan,
                ],
            ],
        ]
    }

    private static func buildAirportRunwayStyleLayers(
        onPaperChart: Bool,
        suppressRedundantSurface: Bool,
        styleConfig: ResolvedMapStyleConfigModel
    ) -> [[String: Any]] {
        let surfaceDark = AvionicsColorSystem.surface.hex
        let controlDark = AvionicsColorSystem.control.hex
        let commandedCyan = AvionicsColorSystem.commanded.hex
        let valueWhite = AvionicsColorSystem.value.hex
        let labelGrey = AvionicsColorSystem.label.hex
        let overlayMeta: [String: Any] = ["maplibre-rs:terrain-structure": "overlay"]

        let toweredInk = onPaperChart ? "#1868c6" : "#3898f8"
        let nonToweredInk = onPaperChart ? "#b02078" : "#e84aa8"
        let casingColor: Any = ["case", ["==", ["get", "towered"], 1], toweredInk, nonToweredInk]

        if suppressRedundantSurface {
            let aptStyle = styleConfig.airport
            let crossoverZooms = aptStyle.crossoverZooms
            let fadeStart = aptStyle.casingFadeStart
            let fadeEnd = aptStyle.casingFadeEnd
            let casingMaxZ = fadeEnd + 0.1
            let casingAlpha = aptStyle.casingOpacity
            let haloAlphaRamp: [Any] = [
                "interpolate", ["linear"], ["zoom"],
                fadeStart, 0.90 * casingAlpha,
                fadeEnd, 0.0,
            ]
            let casingAlphaRamp: [Any] = [
                "interpolate", ["linear"], ["zoom"],
                fadeStart, casingAlpha,
                fadeEnd, 0.0,
            ]
            let baseW = aptStyle.casingCenterlineWidthPt
            let baseHaloW = aptStyle.casingHaloWidthPt
            let peakW = onPaperChart ? aptStyle.casingTacPeakWidthPt : min(aptStyle.casingTacPeakWidthPt, baseW * 1.35)
            let peakHaloW = onPaperChart ? aptStyle.casingTacPeakHaloWidthPt : min(aptStyle.casingTacPeakHaloWidthPt, baseHaloW * 1.35)
            let edgeW = aptStyle.casingEdgeWidthPt
            let edgeHaloW = aptStyle.casingEdgeHaloWidthPt
            let casingCenterWidthExpr: [Any] = [
                "interpolate", ["linear"], ["zoom"],
                8.5, baseW,
                9.8, baseW * 1.12,
                11.4, peakW,
                12.2, max(edgeW + 2.6, 7.6),
                12.7, edgeW,
            ]
            let haloCenterWidthExpr: [Any] = [
                "interpolate", ["linear"], ["zoom"],
                8.5, baseHaloW,
                9.8, baseHaloW * 1.12,
                11.4, peakHaloW,
                12.2, max(edgeHaloW + 2.6, 8.8),
                12.7, edgeHaloW,
            ]
            var layers: [[String: Any]] = []

            // 1. Dark contrast outer hairlines (strictly 2-point LineStrings, never Polygon line strokes).
            for (tier, crossZ) in crossoverZooms.enumerated() {
                layers.append([
                    "id": "airport-runway-iac-halo-t\(tier)",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": crossZ,
                    "maxzoom": casingMaxZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_centerline"], ["==", ["get", "rwy_tier"], tier]],
                    "layout": ["line-join": "round", "line-cap": "square"],
                    "paint": [
                        "line-color": "rgba(12, 16, 22, 0.90)",
                        "line-width": haloCenterWidthExpr,
                        "line-opacity": haloAlphaRamp,
                    ],
                ])
                layers.append([
                    "id": "airport-runway-iac-side-halo-t\(tier)",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": max(crossZ, 11.8),
                    "maxzoom": casingMaxZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_side"], ["==", ["get", "rwy_tier"], tier]],
                    "layout": ["line-join": "round", "line-cap": "square"],
                    "paint": [
                        "line-color": "rgba(12, 16, 22, 0.90)",
                        "line-width": edgeHaloW,
                        "line-opacity": haloAlphaRamp,
                    ],
                ])
                layers.append([
                    "id": "airport-runway-iac-end-halo-t\(tier)",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": max(crossZ, 11.8),
                    "maxzoom": casingMaxZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_end"], ["==", ["get", "rwy_tier"], tier]],
                    "layout": ["line-join": "round", "line-cap": "butt"],
                    "paint": [
                        "line-color": "rgba(12, 16, 22, 0.90)",
                        "line-width": edgeHaloW,
                        "line-opacity": haloAlphaRamp,
                    ],
                ])
            }
            // 2. Category-colored Sectional/TAC casings (smooth GPU-interpolated widths fading at detail zoom).
            for (tier, crossZ) in crossoverZooms.enumerated() {
                layers.append([
                    "id": "airport-runway-iac-casing-t\(tier)",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": crossZ,
                    "maxzoom": casingMaxZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_centerline"], ["==", ["get", "rwy_tier"], tier]],
                    "layout": ["line-join": "round", "line-cap": "square"],
                    "paint": [
                        "line-color": casingColor,
                        "line-width": casingCenterWidthExpr,
                        "line-opacity": casingAlphaRamp,
                    ],
                ])
                layers.append([
                    "id": "airport-runway-iac-side-casing-t\(tier)",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": max(crossZ, 11.8),
                    "maxzoom": casingMaxZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_side"], ["==", ["get", "rwy_tier"], tier]],
                    "layout": ["line-join": "round", "line-cap": "square"],
                    "paint": [
                        "line-color": casingColor,
                        "line-width": edgeW,
                        "line-opacity": casingAlphaRamp,
                    ],
                ])
                layers.append([
                    "id": "airport-runway-iac-end-casing-t\(tier)",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": max(crossZ, 11.8),
                    "maxzoom": casingMaxZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_end"], ["==", ["get", "rwy_tier"], tier]],
                    "layout": ["line-join": "round", "line-cap": "butt"],
                    "paint": [
                        "line-color": casingColor,
                        "line-width": edgeW,
                        "line-opacity": casingAlphaRamp,
                    ],
                ])
            }
            // 3. White interior bar floor.
            for (tier, crossZ) in crossoverZooms.enumerated() {
                layers.append([
                    "id": "airport-runway-iac-inner-t\(tier)",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": crossZ,
                    "maxzoom": fadeEnd,
                    "filter": ["all", ["==", ["get", "kind"], "iac_centerline"], ["==", ["get", "rwy_tier"], tier]],
                    "layout": ["line-join": "round", "line-cap": "butt"],
                    "paint": [
                        "line-color": "#f8fbff",
                        "line-width": aptStyle.innerWhiteWidthPt,
                        "line-opacity": [
                            "interpolate", ["linear"], ["zoom"],
                            fadeStart, 1.0,
                            fadeEnd - 0.15, 0.0,
                        ],
                    ],
                ])
            }
            // 4. True-scale pavement fills fading smoothly from IAC paper fill to dark asphalt.
            for (tier, crossZ) in crossoverZooms.enumerated() {
                layers.append([
                    "id": "airport-runway-iac-displaced-t\(tier)",
                    "type": "fill",
                    "source": "airport_runways",
                    "minzoom": crossZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_displaced"], ["==", ["get", "rwy_tier"], tier]],
                    "paint": [
                        "fill-color": [
                            "interpolate", ["linear"], ["zoom"],
                            fadeStart, "#c4d1e2",
                            fadeEnd, "#333c4a",
                        ],
                        "fill-opacity": 1.0,
                    ],
                ])
                layers.append([
                    "id": "airport-runway-iac-fill-t\(tier)",
                    "type": "fill",
                    "source": "airport_runways",
                    "minzoom": crossZ,
                    "filter": ["all", ["==", ["get", "kind"], "iac_fill"], ["==", ["get", "rwy_tier"], tier]],
                    "paint": [
                        "fill-color": [
                            "interpolate", ["linear"], ["zoom"],
                            fadeStart, "#f8fbff",
                            fadeEnd, "#262c36",
                        ],
                        "fill-opacity": 1.0,
                    ],
                ])
            }
            let markingFade: [Any] = [
                "interpolate", ["linear"], ["zoom"],
                fadeStart, 0.0,
                fadeEnd, 0.98,
            ]
            layers.append(contentsOf: [
                [
                    "id": "airport-runway-side-stripes-line",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": fadeStart,
                    "filter": ["==", ["get", "kind"], "rwy_side_stripe_line"],
                    "layout": ["line-cap": "butt"],
                    "paint": [
                        "line-color": "#f8fafc",
                        "line-width": ["interpolate", ["linear"], ["zoom"], 13.4, 0.85, 15.2, 1.35, 17.2, 2.4],
                        "line-opacity": [
                            "interpolate", ["linear"], ["zoom"],
                            fadeStart, 0.0,
                            fadeEnd, 0.92,
                        ],
                    ],
                ],
                [
                    "id": "airport-runway-markings",
                    "type": "fill",
                    "source": "airport_runways",
                    "minzoom": 13.8,
                    "filter": ["in", ["get", "kind"], ["literal", ["rwy_mark", "rwy_aim_mark", "rwy_tdz_mark", "rwy_side_stripe"]]],
                    "paint": [
                        "fill-color": "#f8fafc",
                        "fill-opacity": ["interpolate", ["linear"], ["zoom"], 13.8, 0.0, 14.4, 0.96],
                    ],
                ],
                [
                    "id": "airport-runway-designators",
                    "type": "fill",
                    "source": "airport_runways",
                    "minzoom": fadeStart,
                    "filter": ["==", ["get", "kind"], "rwy_designator"],
                    "paint": [
                        "fill-color": "#f8fafc",
                        "fill-opacity": markingFade,
                    ],
                ],
                [
                    "id": "airport-runway-disp-arrows",
                    "type": "fill",
                    "source": "airport_runways",
                    "minzoom": fadeStart,
                    "filter": ["==", ["get", "kind"], "rwy_disp_arrow"],
                    "paint": [
                        "fill-color": "#f8fafc",
                        "fill-opacity": markingFade,
                    ],
                ],
                [
                    "id": "airport-runway-iac-threshold",
                    "type": "fill",
                    "source": "airport_runways",
                    "minzoom": fadeStart,
                    "filter": ["==", ["get", "kind"], "iac_threshold_bar"],
                    "paint": [
                        "fill-color": ["case", ["==", ["get", "dest"], 1], commandedCyan, "#ffffff"],
                        "fill-opacity": markingFade,
                    ],
                ],
                [
                    "id": "airport-runway-center-stripes",
                    "type": "fill",
                    "source": "airport_runways",
                    "minzoom": 15.6,
                    "filter": ["==", ["get", "kind"], "rwy_center_stripe"],
                    "paint": [
                        "fill-color": "#ffffff",
                        "fill-opacity": ["interpolate", ["linear"], ["zoom"], 15.6, 0.0, 16.4, 0.98],
                    ],
                ],
                [
                    "id": "airport-runway-center-stripes-line",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": fadeStart,
                    "filter": ["==", ["get", "kind"], "rwy_center_stripe_line"],
                    "layout": ["line-cap": "butt"],
                    "paint": [
                        "line-color": "#ffffff",
                        "line-width": ["interpolate", ["linear"], ["zoom"], 13.4, 1.5, 14.5, 2.2, 16.0, 3.0, 17.5, 4.0],
                        "line-opacity": markingFade,
                    ],
                ],
                [
                    "id": "airport-runway-lead",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": 12.0,
                    "filter": ["all", ["==", ["get", "kind"], "lead"], ["==", ["get", "dest"], 1]],
                    "metadata": overlayMeta,
                    "paint": [
                        "line-color": commandedCyan,
                        "line-dasharray": [4, 3],
                        "line-width": 1.35,
                        "line-opacity": 0.45,
                    ],
                ],
            ])
            return layers
        }

        let stripOpacity: Any = onPaperChart
            ? ["case", ["==", ["get", "dest"], 1], 0.90, 0.70]
            : ["case", ["==", ["get", "dest"], 1], 0.30, 0.14]
        let stripColor: Any = onPaperChart
            ? ["case", ["==", ["get", "dest"], 1], surfaceDark, controlDark]
            : surfaceDark

        return [
            [
                "id": "airport-runway-strip",
                "type": "fill",
                "source": "airport_runways",
                "minzoom": 9.5,
                "filter": ["==", ["get", "kind"], "strip"],
                "paint": ["fill-color": stripColor, "fill-opacity": stripOpacity],
            ],
            [
                "id": "airport-runway-lead",
                "type": "line",
                "source": "airport_runways",
                "minzoom": 9.5,
                "filter": ["==", ["get", "kind"], "lead"],
                "metadata": overlayMeta,
                "paint": [
                    "line-color": ["case", ["==", ["get", "dest"], 1], commandedCyan, labelGrey],
                    "line-dasharray": [4, 3],
                    "line-width": ["case", ["==", ["get", "dest"], 1], 2.2, 1.2],
                    "line-opacity": 0.88,
                ],
            ],
            [
                "id": "airport-runway-outline",
                "type": "line",
                "source": "airport_runways",
                "minzoom": 9.5,
                "filter": ["==", ["get", "kind"], "outline"],
                "paint": [
                    "line-color": ["case", ["==", ["get", "dest"], 1], commandedCyan, valueWhite],
                    "line-width": ["case", ["==", ["get", "dest"], 1], 2.6, 1.4],
                    "line-opacity": 0.95,
                ],
            ],
            [
                "id": "airport-runway-centerline",
                "type": "line",
                "source": "airport_runways",
                "minzoom": 11.0,
                "filter": ["==", ["get", "kind"], "centerline"],
                "paint": [
                    "line-color": valueWhite,
                    "line-dasharray": [3, 3],
                    "line-width": 1.6,
                    "line-opacity": 0.92,
                ],
            ],
            [
                "id": "airport-runway-threshold",
                "type": "line",
                "source": "airport_runways",
                "minzoom": 10.5,
                "filter": ["==", ["get", "kind"], "threshold"],
                "paint": [
                    "line-color": ["case", ["==", ["get", "dest"], 1], commandedCyan, valueWhite],
                    "line-width": 3.4,
                    "line-opacity": 0.98,
                ],
            ],
        ]
    }

    /// Crisp native GPU vector runways (`maplibre-rs:terrain-structure = "overlay"`). All airport
    /// IAC true-to-scale vector runway layers compiled in Rust (`flightdeck-map`).
    static func buildAeroIacRunwayStyleLayers(
        sourceName: String,
        sourceLayer: String?,
        onPaperChart: Bool
    ) -> [[String: Any]] {
        FlightDeckAeroStyleLayers.iacRunwayLayers(
            sourceName: sourceName,
            sourceLayer: sourceLayer,
            onPaperChart: onPaperChart
        )
    }

    /// Stratified MapLibre symbol & label layers compiled in Rust (`flightdeck-map`).
    static func buildAeroNavStratifiedLayers(
        sourceName: String,
        sourceLayer: String?,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default,
        stylePreset: MapStylePreset = .vfr,
        styleOverrides: MapStyleOverridesModel = MapStyleOverridesModel()
    ) -> [[String: Any]] {
        FlightDeckAeroStyleLayers.symbolLayers(
            sourceName: sourceName,
            sourceLayer: sourceLayer,
            onPaperChart: onPaperChart,
            scaleProfile: scaleProfile,
            preset: stylePreset,
            overrides: styleOverrides
        )
    }

    /// Rotating beacon stars (`z >= 10.5`) compiled in Rust (`flightdeck-map`).
    static func buildPhysicalBeaconStyleLayers(
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        FlightDeckAeroStyleLayers.physicalBeaconLayers(
            sourceName: "airport_beacons",
            onPaperChart: onPaperChart,
            scaleProfile: scaleProfile
        )
    }

    // MARK: - Explicit Non-Earth Planetary Style (`Moon IAU`, `Mars IAU`)

    static func buildPlanetaryStyleJson(
        for body: CelestialBody,
        routeGeoJson _: String = "",
        aeroNavGeoJson: String = emptyFeatureCollection,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> String {
        let isMoon = (body == .moonIauSphere)
        let regolithHex = isMoon ? "#787d86" : "#a85d3c"
        let basinHex = isMoon ? "#4a4f58" : "#7c3f28"
        let graticuleHex = isMoon ? "#c8d2e6" : "#f2c6a8"

        var features: [[String: Any]] = []
        for lat in stride(from: -60, through: 60, by: 30) {
            let coords = stride(from: -180, through: 180, by: 5).map { [Double($0), Double(lat)] }
            features.append([
                "type": "Feature",
                "properties": ["kind": lat == 0 ? "equator" : "grid"],
                "geometry": ["type": "LineString", "coordinates": coords],
            ])
        }
        for lon in stride(from: -150, through: 180, by: 30) {
            let coords = stride(from: -85, through: 85, by: 5).map { [Double(lon), Double($0)] }
            features.append([
                "type": "Feature",
                "properties": ["kind": lon == 0 ? "prime" : "grid"],
                "geometry": ["type": "LineString", "coordinates": coords],
            ])
        }

        if isMoon {
            let maria: [(String, Double, Double, Double, Double)] = [
                ("Mare Imbrium", -15.6, 32.8, 18.0, 14.0),
                ("Oceanus Procellarum", -56.0, 18.4, 24.0, 28.0),
                ("Mare Serenitatis", 17.5, 28.0, 11.0, 10.0),
                ("Mare Tranquillitatis", 31.4, 8.5, 13.0, 9.5),
                ("Mare Crisium", 59.1, 17.0, 8.5, 7.0),
                ("Mare Fecunditatis", 53.7, -7.8, 10.0, 9.5),
                ("Mare Nubium", -16.6, -21.3, 11.0, 9.0),
            ]
            for (name, lonC, latC, rx, ry) in maria {
                let ring = stride(from: 0, through: 360, by: 15).map { deg -> [Double] in
                    let rad = Double(deg) * .pi / 180.0
                    return [lonC + rx * cos(rad), latC + ry * sin(rad)]
                }
                features.append([
                    "type": "Feature",
                    "properties": ["kind": "basin", "name": name],
                    "geometry": ["type": "Polygon", "coordinates": [ring]],
                ])
            }
            let landmarks: [(String, Double, Double)] = [
                ("Mare Tranquillitatis · Apollo 11", 23.473, 0.674),
                ("Mare Imbrium", -15.6, 32.8),
                ("Oceanus Procellarum", -54.0, 18.4),
                ("Mare Serenitatis", 17.5, 28.0),
                ("Tycho Crater", -11.36, -43.31),
                ("Copernicus Crater", -20.08, 9.62),
                ("Mare Crisium", 59.1, 17.0),
            ]
            for (name, lon, lat) in landmarks {
                features.append([
                    "type": "Feature",
                    "properties": ["kind": "label", "name": name],
                    "geometry": ["type": "Point", "coordinates": [lon, lat]],
                ])
            }
        } else {
            let landmarks: [(String, Double, Double)] = [
                ("Olympus Mons", -133.8, 18.65),
                ("Valles Marineris", -59.2, -13.9),
                ("Jezero Crater", 77.45, 18.44),
                ("Hellas Planitia", 70.0, -42.4),
                ("Gale Crater", 137.8, -5.4),
            ]
            for (name, lon, lat) in landmarks {
                features.append([
                    "type": "Feature",
                    "properties": ["kind": "label", "name": name],
                    "geometry": ["type": "Point", "coordinates": [lon, lat]],
                ])
            }
        }

        let aeroNavObj = (aeroNavGeoJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        let sources: [String: Any] = [
            "planetary_features": [
                "type": "geojson",
                "data": ["type": "FeatureCollection", "features": features],
            ],
            "aero_nav_points": [
                "type": "geojson",
                "maxzoom": 16,
                "buffer": 128,
                "data": aeroNavObj,
            ],
        ]

        var layers: [[String: Any]] = [
            [
                "id": "regolith-base",
                "type": "background",
                "paint": ["background-color": regolithHex],
            ],
            [
                "id": "planetary-basins",
                "type": "fill",
                "source": "planetary_features",
                "filter": ["==", ["get", "kind"], "basin"],
                "paint": ["fill-color": basinHex, "fill-opacity": 0.72],
            ],
            [
                "id": "planetary-graticule",
                "type": "line",
                "source": "planetary_features",
                "filter": ["in", ["get", "kind"], ["literal", ["grid", "equator", "prime"]]],
                "paint": [
                    "line-color": graticuleHex,
                    "line-opacity": ["match", ["get", "kind"], ["equator", "prime"], 0.55, 0.26],
                    "line-width": ["match", ["get", "kind"], ["equator", "prime"], 1.4, 0.8],
                ],
            ],
        ]
        layers.append(contentsOf: buildAeroNavStratifiedLayers(
            sourceName: "aero_nav_points",
            sourceLayer: nil,
            onPaperChart: false,
            scaleProfile: scaleProfile
        ))

        let root: [String: Any] = [
            "version": 8,
            "name": body.badgeLabel,
            "projection": ["type": "vertical-perspective"],
            "glyphs": AeroChartTileProxy.shared.glyphsTemplateUrl()
                ?? "https://tiles.openfreemap.org/fonts/{fontstack}/{range}.pbf",
            "sources": sources,
            "layers": layers,
            "center": [0.0, 0.0],
            "zoom": 1.1,
            "pitch": 0,
            "bearing": 0,
        ]

        guard let data = try? JSONSerialization.data(withJSONObject: root),
              let str = String(data: data, encoding: .utf8) else {
            return fallbackEmptyStyle
        }
        return str
    }

    private static let fallbackEmptyStyle =
        "{\"version\":8,\"projection\":{\"type\":\"vertical-perspective\"},\"sources\":{},\"layers\":[]}"
}
