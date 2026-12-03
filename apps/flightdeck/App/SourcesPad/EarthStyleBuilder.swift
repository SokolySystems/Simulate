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
        routeGeoJson: String,
        trafficGeoJson: String = emptyFeatureCollection,
        aeroNavGeoJson: String = emptyFeatureCollection,
        airportBeaconsGeoJson: String = emptyFeatureCollection,
        enrouteAirwaysGeoJson: String = emptyFeatureCollection,
        drapedSectionalManifestUrl: String? = nil,
        pinnedPlate: PinnedMapPlate? = nil,
        pinnedPlateVisible: Bool = true,
        pinnedPlateOpacity: Double = 0.84,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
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
            routeGeoJson: routeGeoJson,
            trafficGeoJson: trafficGeoJson,
            aeroNavGeoJson: aeroNavGeoJson,
            airportBeaconsGeoJson: airportBeaconsGeoJson,
            enrouteAirwaysGeoJson: enrouteAirwaysGeoJson,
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
            scaleProfile: scaleProfile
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
        routeGeoJson: String,
        trafficGeoJson: String,
        aeroNavGeoJson: String,
        airportBeaconsGeoJson: String,
        enrouteAirwaysGeoJson: String,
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

        let desiredMaxZoom = (config.baseSurface == .aeronautical && !opaquePaperChart) ? 14 : 7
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
                    "tileSize": 512,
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

        let effectiveRunwayJson = (config.runwaysAndRoute && config.airportRunways)
            ? runwaysGeoJson
            : emptyFeatureCollection
        let rwyObj = (effectiveRunwayJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources["airport_runways"] = [
            "type": "geojson",
            "maxzoom": 16,
            "buffer": 128,
            "data": rwyObj,
        ]

        let effectiveRouteJson = (config.runwaysAndRoute && config.fplRouteOverlay)
            ? routeGeoJson
            : emptyFeatureCollection
        let routeObj = (effectiveRouteJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        sources["flight_plan_route"] = [
            "type": "geojson",
            "maxzoom": 16,
            "buffer": 128,
            "data": routeObj,
        ]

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
        // 2D direct Retina (`terrain3D == false`): `tileSize: 128` maps `256px` chart tiles at `128 CSS pt`
        // (exact 1:1 physical Retina pixels on 2x iPadOS displays: loads `z10` at `z~7.9`, `z11` at `8.5`,
        // full native `z12` at `9.5+` directly to framebuffer without a terrain drape intermediate).
        // 3D terrain drape (`terrain3D == true`): `tileSize: 512` selects `4x4 = 16` `256px` tiles matching
        // each `1024x1024` terrain drape texture 1:1 at `z_terrain + 2` without overflowing drape/flight budgets.
        let tileSize = terrain3D ? 512 : 128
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
        scaleProfile: MapSymbologyScaleProfile
    ) -> [[String: Any]] {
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
                    "hillshade-exaggeration": config.baseSurface == .terrain ? 0.55 : (isAeroDark ? 0.22 : 0.25),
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
            out.append(contentsOf: buildAirspaceLayers(config: config, chartRendered: chartRendered))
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

        // 5. Crisp vector IAC runways -> runway centerline/threshold details
        //    -> flight-plan leg segments & hollow focus rings
        //    -> FAA/IAC airport, navaid & waypoint symbols (STRICTLY ABOVE leg segments)
        //    -> ForeFlight-style crisp identifier & airport name labels (above route & symbols).
        let hasAeroWaypoints = config.aeroNavOverlay && resolvedPacks.waypoints != nil
        if hasAeroWaypoints {
            out.append(contentsOf: buildAeroIacRunwayStyleLayers(
                sourceName: "aero_nav_points",
                sourceLayer: nil,
                onPaperChart: chartRendered
            ))
        }
        if config.runwaysAndRoute && config.airportRunways {
            out.append(contentsOf: buildAirportRunwayStyleLayers(
                onPaperChart: chartRendered,
                suppressRedundantSurface: hasAeroWaypoints
            ))
        }
        if config.runwaysAndRoute && config.fplRouteOverlay {
            out.append(contentsOf: buildRouteLegStyleLayers(
                sourceName: "flight_plan_route",
                onPaperChart: chartRendered,
                scaleProfile: scaleProfile
            ))
            out.append(contentsOf: buildRouteWaypointHighlightLayers(
                sourceName: "flight_plan_route",
                onPaperChart: chartRendered,
                scaleProfile: scaleProfile
            ))
        }
        if hasAeroWaypoints {
            out.append(contentsOf: buildAeroNavPointSymbolLayers(
                sourceName: "aero_nav_points",
                sourceLayer: nil,
                onPaperChart: chartRendered,
                scaleProfile: scaleProfile
            ))
            out.append(contentsOf: buildAeroNavLabelStyleLayers(
                sourceName: "aero_nav_points",
                sourceLayer: nil,
                onPaperChart: chartRendered,
                scaleProfile: scaleProfile
            ))
            out.append(contentsOf: buildPhysicalBeaconStyleLayers(
                onPaperChart: chartRendered,
                scaleProfile: scaleProfile
            ))
        }

        // 5b. Ownship & traffic are rendered synchronously at 60 Hz by `PadSvsTrafficOverlay`.

        // 6. Global ocean & progressive country overview labels (`z1.0..6.5`) with overlap suppressed so zoomed-out views stay clean.
        for var layer in rawLayers {
            let id = (layer["id"] as? String) ?? ""
            if id == "ocean-labels" {
                var layout = (layer["layout"] as? [String: Any]) ?? [:]
                layout["text-allow-overlap"] = false
                layout["text-ignore-placement"] = false
                layout["text-padding"] = 18
                layer["layout"] = layout
                if isAeroDark, var paint = layer["paint"] as? [String: Any] {
                    paint["text-color"] = "#4d7aa8"
                    paint["text-halo-color"] = "#060d18"
                    layer["paint"] = paint
                }
                out.append(layer)
            } else if id == "country-labels" {
                if isAeroDark, var paint = layer["paint"] as? [String: Any] {
                    paint["text-color"] = "#94acc4"
                    paint["text-halo-color"] = "#0a1019"
                    layer["paint"] = paint
                }
                let baseLayout = (layer["layout"] as? [String: Any]) ?? [:]

                var majorLayer = layer
                majorLayer["id"] = "country-labels-major"
                majorLayer["minzoom"] = 1.0
                majorLayer["maxzoom"] = 3.2
                majorLayer["filter"] = [
                    "all",
                    ["==", ["get", "class"], "country"],
                    ["<=", ["coalesce", ["get", "rank"], 4], 2],
                ]
                var majorLayout = baseLayout
                majorLayout["text-allow-overlap"] = false
                majorLayout["text-ignore-placement"] = false
                majorLayout["text-padding"] = 16
                majorLayout["symbol-sort-key"] = ["coalesce", ["get", "rank"], 6]
                majorLayout["text-size"] = ["interpolate", ["linear"], ["zoom"], 1.0, 10.5, 3.2, 13.0]
                majorLayer["layout"] = majorLayout
                out.append(majorLayer)

                var fullLayer = layer
                fullLayer["minzoom"] = 3.2
                fullLayer["maxzoom"] = 6.5
                fullLayer["filter"] = [
                    "all",
                    ["==", ["get", "class"], "country"],
                    ["<=", ["coalesce", ["get", "rank"], 4], 4],
                ]
                var fullLayout = baseLayout
                fullLayout["text-allow-overlap"] = false
                fullLayout["text-ignore-placement"] = false
                fullLayout["text-padding"] = 10
                fullLayout["symbol-sort-key"] = ["coalesce", ["get", "rank"], 6]
                fullLayer["layout"] = fullLayout
                out.append(fullLayer)
            }
        }

        return out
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
                    "minzoom": 9.6,
                    "paint": [
                        "raster-opacity": clampedAlpha,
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
        chartRendered: Bool
    ) -> [[String: Any]] {
        let isIfr = config.resolvedAirspaceIsIfr
        let isIfrHigh = (config.aeroChart == .ifrHigh && config.airspacePolicy == .autoChart)

        var filterClauses: [Any] = [
            "all",
            ["!", ["get", "is_enroute_blanket"]],
        ]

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

        if !isIfrHigh {
            let textHaloColor = isPaperChart ? "#f6f1e7" : "#070d16"
            let labelOpacity = isPaperChart ? 0.86 : 0.96
            let classBColor = isPaperChart ? "#004c99" : "#5cb3ff"
            let classCColor = isPaperChart ? "#881d69" : "#ef72cc"
            let classDColor = isPaperChart ? "#004c99" : "#5ea4ff"

            // FAA IAC 2 §3.9.4 & Appendix 7 (A-26):
            // - Place sector altitude callouts inside airspace polygons (`pole_of_inaccessibility`),
            //   not straddling perimeter boundary lines.
            // - Show values in hundreds of feet MSL, zero-padded to at least 2 digits (`700' -> 07`).
            // - Prefix `-` ONLY for "to, but not including" (`upper_exclusive`) and `+` ONLY for
            //   "above, not including" (`lower_exclusive`). Surface floor is `SFC`.
            let upperFtExpr: [Any] = [
                "coalesce",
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
                    ["match", ["get", "part"], ["full", "roof"], true, false],
                ],
                "layout": [
                    "symbol-placement": "point",
                    "text-field": ["concat", "[", ceilingTag, "]"],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 8.8, 10.5, 12.0, 12.5],
                    "text-justify": "center",
                    "text-rotation-alignment": "viewport",
                    "text-pitch-alignment": "viewport",
                    "text-padding": 6,
                ],
                "paint": [
                    "text-color": classDColor,
                    "text-halo-color": textHaloColor,
                    "text-halo-width": 1.6,
                    "text-opacity": ["interpolate", ["linear"], ["zoom"], 8.8, 0.0, 9.5, labelOpacity],
                ],
            ])

            layers.append([
                "id": "airspace-label-class-b-top",
                "type": "symbol",
                "source": "airspace",
                "source-layer": "airspace",
                "minzoom": 7.4,
                "filter": [
                    "all",
                    filterClauses,
                    ["==", ["get", "class"], "B"],
                    ["match", ["get", "part"], ["full", "roof"], true, false],
                ],
                "layout": [
                    "symbol-placement": "point",
                    "text-field": ["concat", ceilingTag, "\n\u{2014}\u{2014}\n", bcFloorTag],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 7.4, 10.5, 12.0, 13.0],
                    "text-line-height": 0.90,
                    "text-justify": "center",
                    "text-rotation-alignment": "viewport",
                    "text-pitch-alignment": "viewport",
                    "text-padding": 6,
                ],
                "paint": [
                    "text-color": classBColor,
                    "text-halo-color": textHaloColor,
                    "text-halo-width": 1.6,
                    "text-opacity": ["interpolate", ["linear"], ["zoom"], 7.4, 0.0, 8.2, labelOpacity],
                ],
            ])

            layers.append([
                "id": "airspace-label-class-c-top",
                "type": "symbol",
                "source": "airspace",
                "source-layer": "airspace",
                "minzoom": 8.0,
                "filter": [
                    "all",
                    filterClauses,
                    ["==", ["get", "class"], "C"],
                    ["match", ["get", "part"], ["full", "roof"], true, false],
                ],
                "layout": [
                    "symbol-placement": "point",
                    "text-field": ["concat", ceilingTag, "\n\u{2014}\u{2014}\n", bcFloorTag],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 8.0, 10.5, 12.0, 13.0],
                    "text-line-height": 0.90,
                    "text-justify": "center",
                    "text-rotation-alignment": "viewport",
                    "text-pitch-alignment": "viewport",
                    "text-padding": 6,
                ],
                "paint": [
                    "text-color": classCColor,
                    "text-halo-color": textHaloColor,
                    "text-halo-width": 1.6,
                    "text-opacity": ["interpolate", ["linear"], ["zoom"], 8.0, 0.0, 8.8, labelOpacity],
                ],
            ])

            layers.append([
                "id": "airspace-label-class-bc-shelf",
                "type": "symbol",
                "source": "airspace",
                "source-layer": "airspace",
                "minzoom": 8.4,
                "filter": [
                    "all",
                    filterClauses,
                    ["match", ["get", "class"], ["B", "C"], true, false],
                    [
                        "any",
                        ["==", ["get", "part"], "floor"],
                        [
                            "all",
                            ["==", ["get", "part"], "walls"],
                            ["<=", ["coalesce", ["get", "lower_ft"], 1], 0],
                        ],
                    ],
                ],
                "layout": [
                    "symbol-placement": "point",
                    "text-field": ["concat", ["get", "class"], "\n\u{2014}\u{2014}\n", bcFloorTag],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 8.4, 9.5, 12.0, 11.5],
                    "text-line-height": 0.90,
                    "text-justify": "center",
                    "text-rotation-alignment": "viewport",
                    "text-pitch-alignment": "viewport",
                    "text-padding": 6,
                ],
                "paint": [
                    "text-color": ["match", ["get", "class"], "B", classBColor, classCColor],
                    "text-halo-color": textHaloColor,
                    "text-halo-width": 1.5,
                    "text-opacity": ["interpolate", ["linear"], ["zoom"], 8.4, 0.0, 9.1, labelOpacity],
                ],
            ])

            let suaColor: [Any] = [
                "match", ["get", "class"],
                "P", isPaperChart ? "#a80f2b" : "#ff6b81",
                ["R", "W"], isPaperChart ? "#223b8a" : "#7b9cff",
                isPaperChart ? "#881d69" : "#e07ac4",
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
        }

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
                "id": "aero-dark-aeroway-area",
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 10.5,
                "filter": ["==", ["get", "class"], "aerodrome"],
                "paint": [
                    "fill-color": "#141e2b",
                    "fill-opacity": 0.72,
                ],
            ],
            [
                "id": "aero-dark-apron-fill",
                "type": "fill",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 11.5,
                "filter": ["==", ["get", "class"], "apron"],
                "paint": [
                    "fill-color": "#212d3f",
                    "fill-opacity": 0.84,
                ],
            ],
            [
                "id": "aero-dark-apron-outline",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 11.8,
                "filter": ["==", ["get", "class"], "apron"],
                "paint": [
                    "line-color": "#3a4d68",
                    "line-width": 0.85,
                    "line-opacity": 0.75,
                ],
            ],
            [
                "id": "aero-dark-taxiway-surface",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 11.5,
                "filter": ["==", ["get", "class"], "taxiway"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": "#2d3c52",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 11.5, 1.5, 13.0, 3.6, 15.0, 9.0],
                    "line-opacity": 0.90,
                ],
            ],
            [
                "id": "aero-dark-taxiway-centerline",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 13.2,
                "filter": ["==", ["get", "class"], "taxiway"],
                "layout": ["line-join": "round", "line-cap": "round"],
                "paint": [
                    "line-color": "#d4a843",
                    "line-width": 0.85,
                    "line-opacity": 0.82,
                ],
            ],
            [
                "id": "aero-dark-runway-casing",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 10.5,
                "filter": ["==", ["get", "class"], "runway"],
                "layout": ["line-join": "miter", "line-cap": "butt"],
                "paint": [
                    "line-color": "#5f7896",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 10.5, 2.6, 13.0, 7.5, 15.0, 18.0],
                    "line-opacity": 0.90,
                ],
            ],
            [
                "id": "aero-dark-runway-surface",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 10.5,
                "filter": ["==", ["get", "class"], "runway"],
                "layout": ["line-join": "miter", "line-cap": "butt"],
                "paint": [
                    "line-color": "#16202e",
                    "line-width": ["interpolate", ["linear"], ["zoom"], 10.5, 1.8, 13.0, 5.8, 15.0, 15.0],
                    "line-opacity": 0.95,
                ],
            ],
            [
                "id": "aero-dark-helipad",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 12.5,
                "filter": ["==", ["get", "class"], "helipad"],
                "paint": [
                    "line-color": "#38bdf8",
                    "line-width": 1.4,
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
                "id": "aero-dark-taxiway-labels",
                "type": "symbol",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 13.0,
                "filter": ["all", ["==", ["get", "class"], "taxiway"], ["has", "ref"]],
                "layout": [
                    "symbol-placement": "line",
                    "symbol-spacing": 140,
                    "text-field": ["get", "ref"],
                    "text-font": ["Noto Sans Bold"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 13.0, 9.5, 15.0, 12.5],
                    "text-keep-upright": true,
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#f5c85b",
                    "text-halo-color": "#090e16",
                    "text-halo-width": 1.6,
                ],
            ],
            [
                "id": "aero-dark-gate-labels",
                "type": "symbol",
                "source": "openmaptiles",
                "source-layer": "aeroway",
                "minzoom": 14.2,
                "filter": ["all", ["==", ["get", "class"], "gate"], ["has", "ref"]],
                "layout": [
                    "text-field": ["get", "ref"],
                    "text-font": ["Noto Sans Regular"],
                    "text-size": 9.0,
                    "text-allow-overlap": false,
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#9bb3cf",
                    "text-halo-color": "#090e16",
                    "text-halo-width": 1.3,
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
                "minzoom": 4.0,
                "maxzoom": 8.0,
                "filter": ["==", ["get", "class"], "state"],
                "layout": [
                    "text-field": nameEnExpr,
                    "text-font": ["Noto Sans Bold"],
                    "text-transform": "uppercase",
                    "text-size": ["interpolate", ["linear"], ["zoom"], 4, 9.5, 7.5, 12],
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#566e8c",
                    "text-halo-color": "#09101a",
                    "text-halo-width": 1.4,
                ],
            ],
            [
                "id": "aero-dark-city-labels",
                "type": "symbol",
                "source": "openmaptiles",
                "source-layer": "place",
                "minzoom": 5.5,
                "filter": [
                    "all",
                    ["match", ["get", "class"], ["city", "town"], true, false],
                    ["<=", ["coalesce", ["get", "rank"], 8], 7],
                ],
                "layout": [
                    "text-field": nameEnExpr,
                    "text-font": ["Noto Sans Regular"],
                    "text-size": ["interpolate", ["linear"], ["zoom"], 5.5, 10, 11, 12.5],
                    "text-padding": 8,
                    "text-pitch-alignment": "viewport",
                ],
                "paint": [
                    "text-color": "#7388a3",
                    "text-halo-color": "#0a1019",
                    "text-halo-width": 1.4,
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
        let futureColor = onPaperChart ? AvionicsColorSystem.commanded.hex : AvionicsColorSystem.value.hex
        let pastMuted = AvionicsColorSystem.disabled.hex
        let coreW = Double(scaleProfile.routeCoreWidth)
        let casingW = Double(scaleProfile.routeCasingWidth)

        let overlayMeta: [String: Any] = ["maplibre-rs:terrain-structure": "overlay"]

        return [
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
        ]
    }

    private static func buildRouteWaypointHighlightLayers(
        sourceName: String,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        let activePlan = AvionicsColorSystem.plan.hex
        let futureColor = onPaperChart ? AvionicsColorSystem.commanded.hex : AvionicsColorSystem.value.hex
        let adaptive = Double(scaleProfile.adaptiveScale)
        return [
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
        suppressRedundantSurface: Bool
    ) -> [[String: Any]] {
        let surfaceDark = AvionicsColorSystem.surface.hex
        let controlDark = AvionicsColorSystem.control.hex
        let commandedCyan = AvionicsColorSystem.commanded.hex
        let valueWhite = AvionicsColorSystem.value.hex
        let labelGrey = AvionicsColorSystem.label.hex
        let overlayMeta: [String: Any] = ["maplibre-rs:terrain-structure": "overlay"]

        if suppressRedundantSurface {
            // IAC vector runways (`aero-iac-runway-*`) follow the GPU terrain surface (`overlay`);
            // keep subtle coplanar centerlines and muted destination leads aligned on the same surface.
            return [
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
                [
                    "id": "airport-runway-centerline",
                    "type": "line",
                    "source": "airport_runways",
                    "minzoom": 13.0,
                    "filter": ["==", ["get", "kind"], "centerline"],
                    "metadata": overlayMeta,
                    "paint": [
                        "line-color": "#3b4e66",
                        "line-dasharray": [3, 3],
                        "line-width": 1.1,
                        "line-opacity": 0.55,
                    ],
                ],
            ]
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
                "metadata": overlayMeta,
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
                "metadata": overlayMeta,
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
                "metadata": overlayMeta,
                "paint": [
                    "line-color": ["case", ["==", ["get", "dest"], 1], commandedCyan, valueWhite],
                    "line-width": 3.4,
                    "line-opacity": 0.98,
                ],
            ],
        ]
    }

    /// Crisp native GPU vector runways (`maplibre-rs:terrain-structure = "overlay"`). All airport
    /// casings render before all white runway interiors following the rendered GPU terrain surface
    /// with feature-constant widths so intersecting runways merge cleanly with zero terrain depth
    /// clipping on plateau or sloped fields (e.g. KSKX).
    static func buildAeroIacRunwayStyleLayers(
        sourceName: String,
        sourceLayer: String?,
        onPaperChart: Bool
    ) -> [[String: Any]] {
        let overlayMeta: [String: Any] = [
            "maplibre-rs:terrain-structure": "overlay",
        ]
        let inkColor: [Any] = [
            "case",
            ["==", ["get", "towered"], true],
            onPaperChart ? "#1868c6" : "#3898f8",
            onPaperChart ? "#b02078" : "#e84aa8",
        ]
        var iacRunwayCasing: [String: Any] = [
            "id": "aero-iac-runway-casing",
            "type": "line",
            "source": sourceName,
            "minzoom": 8.0,
            "filter": ["==", ["get", "kind"], "iac_runway_line"],
            "metadata": overlayMeta,
            "layout": ["line-join": "miter", "line-cap": "square"],
            "paint": [
                "line-color": inkColor,
                "line-width": [
                    "interpolate", ["exponential", 2], ["zoom"],
                    8.0, 5.4,
                    10.5, 6.6,
                    12.0, 7.8,
                    13.0, 9.8,
                    14.0, 15.6,
                    15.0, 25.8,
                    16.0, 40.0,
                    17.0, 52.0,
                ],
                "line-opacity": onPaperChart ? 0.90 : 0.98,
            ],
        ]
        var iacRunwayLine: [String: Any] = [
            "id": "aero-iac-runway-line",
            "type": "line",
            "source": sourceName,
            "minzoom": 8.0,
            "filter": ["==", ["get", "kind"], "iac_runway_line"],
            "metadata": overlayMeta,
            "layout": ["line-join": "miter", "line-cap": "square"],
            "paint": [
                "line-color": "#f8fbff",
                "line-width": [
                    "interpolate", ["exponential", 2], ["zoom"],
                    8.0, 2.6,
                    10.5, 3.4,
                    12.0, 4.4,
                    13.0, 6.2,
                    14.0, 11.8,
                    15.0, 21.8,
                    16.0, 35.8,
                    17.0, 47.6,
                ],
                "line-opacity": 0.99,
            ],
        ]
        if let sourceLayer, !sourceLayer.isEmpty {
            iacRunwayCasing["source-layer"] = sourceLayer
            iacRunwayLine["source-layer"] = sourceLayer
        }
        return [iacRunwayCasing, iacRunwayLine]
    }

    /// Unified MapLibre symbol layers for airports, navaids, magnetic roses, and fixes/waypoints
    /// (drawn below active flight plan route lines in planetary view; above legs on Earth).
    static func buildAeroNavPointSymbolLayers(
        sourceName: String,
        sourceLayer: String?,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        let iconAlpha = onPaperChart ? 0.88 : 0.98
        let adaptive = Double(scaleProfile.adaptiveScale)
        var out: [[String: Any]] = []

        if !onPaperChart {
            var magRoseLayer: [String: Any] = [
                "id": "aero-navaid-mag-rose",
                "type": "symbol",
                "source": sourceName,
                "minzoom": 7.5,
                "filter": ["==", ["get", "has_mag_rose"], true],
                "layout": [
                    "icon-image": "aero:nav_mag_rose",
                    "icon-rotate": ["get", "mag_var_deg"],
                    "icon-rotation-alignment": "map",
                    "icon-pitch-alignment": "viewport",
                    "icon-size": [
                        "interpolate", ["linear"], ["zoom"],
                        7.5, 0.72 * adaptive,
                        10.5, 0.95 * adaptive,
                        13.0, 1.10 * adaptive,
                    ],
                    "icon-allow-overlap": true,
                    "icon-ignore-placement": true,
                ],
                "paint": [
                    "icon-opacity": 0.48,
                ],
            ]
            if let sourceLayer, !sourceLayer.isEmpty {
                magRoseLayer["source-layer"] = sourceLayer
            }
            out.append(magRoseLayer)
        }

        let perspectiveMeta: [String: Any] = [
            "maplibre-rs:perspective-density": true,
        ]
        let sortKeyExpr: [Any] = ["coalesce", ["get", "priority"], 500]
        let iconSizeExpr: [Any] = [
            "interpolate", ["linear"], ["zoom"],
            4.0, Double(scaleProfile.aeroIconZ4),
            7.0, Double(scaleProfile.aeroIconZ7),
            10.0, Double(scaleProfile.aeroIconZ10),
            13.0, Double(scaleProfile.aeroIconZ13),
        ]

        let majorFilter: [Any] = [
            "any",
            ["!=", ["get", "kind"], "airport"],
            ["<=", ["coalesce", ["get", "tier"], 2], 2],
        ]
        let localFilter: [Any] = [
            "all",
            ["==", ["get", "kind"], "airport"],
            ["==", ["get", "tier"], 3],
        ]
        let minorFilter: [Any] = [
            "all",
            ["in", ["get", "kind"], ["literal", ["airport", "heliport", "seaplane"]]],
            [">=", ["coalesce", ["get", "tier"], 4], 4],
        ]

        struct TierSpec {
            let suffix: String
            let minZoom: Double
            let fadeStart: Double
            let fadeEnd: Double
            let extraFilter: [Any]
        }
        let tiers: [TierSpec] = [
            TierSpec(suffix: "major", minZoom: 2.0, fadeStart: 3.5, fadeEnd: 4.1, extraFilter: majorFilter),
            TierSpec(suffix: "local", minZoom: 6.5, fadeStart: 6.5, fadeEnd: 7.0, extraFilter: localFilter),
            TierSpec(suffix: "minor", minZoom: 8.2, fadeStart: 8.2, fadeEnd: 8.7, extraFilter: minorFilter),
        ]

        for tier in tiers {
            var rotatedLayer: [String: Any] = [
                "id": "aero-point-map-aligned-\(tier.suffix)",
                "type": "symbol",
                "source": sourceName,
                "minzoom": tier.minZoom,
                "metadata": perspectiveMeta,
                "filter": [
                    "all",
                    ["has", "icon_id"],
                    ["==", ["get", "map_aligned"], true],
                    ["!=", ["get", "use_true_runway"], true],
                    tier.extraFilter,
                ],
                "layout": [
                    "symbol-sort-key": sortKeyExpr,
                    "icon-image": ["get", "icon_id"],
                    "icon-size": iconSizeExpr,
                    "icon-rotation-alignment": "map",
                    "icon-pitch-alignment": "viewport",
                    "icon-allow-overlap": false,
                    "icon-ignore-placement": false,
                    "icon-padding": 3.5,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], tier.fadeStart, 0.0, tier.fadeEnd, iconAlpha],
                ],
            ]
            var uprightLayer: [String: Any] = [
                "id": "aero-point-symbol-upright-\(tier.suffix)",
                "type": "symbol",
                "source": sourceName,
                "minzoom": tier.minZoom,
                "metadata": perspectiveMeta,
                "filter": [
                    "all",
                    ["has", "icon_id"],
                    ["!=", ["get", "map_aligned"], true],
                    ["!=", ["get", "use_true_runway"], true],
                    tier.extraFilter,
                ],
                "layout": [
                    "symbol-sort-key": sortKeyExpr,
                    "icon-image": ["get", "icon_id"],
                    "icon-size": iconSizeExpr,
                    "icon-rotation-alignment": "viewport",
                    "icon-pitch-alignment": "viewport",
                    "icon-allow-overlap": false,
                    "icon-ignore-placement": false,
                    "icon-padding": 3.5,
                ],
                "paint": [
                    "icon-opacity": ["interpolate", ["linear"], ["zoom"], tier.fadeStart, 0.0, tier.fadeEnd, iconAlpha],
                ],
            ]
            if let sourceLayer, !sourceLayer.isEmpty {
                rotatedLayer["source-layer"] = sourceLayer
                uprightLayer["source-layer"] = sourceLayer
            }
            out.append(rotatedLayer)
            out.append(uprightLayer)
        }
        return out
    }

    /// ForeFlight-style crisp native SDF vector text labels:
    /// zoomed out -> airport code only above icon; zoomed in -> airport code + uppercase multi-line name
    /// below + compact runway end numbers at thresholds + crisp navaid/fix tags with pure black halo.
    static func buildAeroNavLabelStyleLayers(
        sourceName: String,
        sourceLayer: String?,
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        let adaptive = Double(scaleProfile.adaptiveScale)
        let haloColor = "#000000"
        let identColor = "#ffffff"
        let airportKinds: [Any] = ["match", ["get", "kind"], ["airport", "heliport", "seaplane"], true, false]
        let nonLabelFeatureKinds: [Any] = [
            "match",
            ["get", "kind"],
            ["airport", "heliport", "seaplane", "iac_runway_line", "iac_runway_poly", "iac_runway_end"],
            true,
            false,
        ]

        var rwyEndLayer: [String: Any] = [
            "id": "aero-runway-end-label",
            "type": "symbol",
            "source": sourceName,
            "minzoom": 12.0,
            "filter": ["==", ["get", "kind"], "iac_runway_end"],
            "layout": [
                "text-field": ["get", "desig"],
                "text-font": ["Noto Sans Bold"],
                "text-size": [
                    "interpolate", ["linear"], ["zoom"],
                    12.0, 10.5 * adaptive,
                    14.0, 12.5 * adaptive,
                ],
                "text-anchor": "center",
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": true,
                "text-ignore-placement": true,
            ],
            "paint": [
                "text-color": "#ffffff",
                "text-halo-color": haloColor,
                "text-halo-width": 2.0,
            ],
        ]

        let aptIdentMinZoom = onPaperChart ? 6.8 : 4.5
        var aptIdentLayer: [String: Any] = [
            "id": "aero-airport-ident-label",
            "type": "symbol",
            "source": sourceName,
            "minzoom": aptIdentMinZoom,
            "metadata": [
                "maplibre-rs:perspective-density": true,
            ],
            "filter": airportKinds,
            "layout": [
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "text-field": ["get", "ident"],
                "text-font": ["Noto Sans Bold"],
                "text-size": [
                    "interpolate", ["linear"], ["zoom"],
                    4.5, 10.2 * adaptive,
                    9.5, 12.0 * adaptive,
                    13.0, 13.5 * adaptive,
                ],
                "text-anchor": "bottom",
                "text-offset": [0, -0.85],
                "text-padding": 3.0,
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": false,
                "text-ignore-placement": false,
            ],
            "paint": [
                "text-color": identColor,
                "text-halo-color": haloColor,
                "text-halo-width": 2.0,
                "text-opacity": [
                    "interpolate", ["linear"], ["zoom"],
                    aptIdentMinZoom, 0.0,
                    aptIdentMinZoom + 0.5, 1.0,
                ],
            ],
        ]

        var aptNameLayer: [String: Any] = [
            "id": "aero-airport-name-label",
            "type": "symbol",
            "source": sourceName,
            "minzoom": 9.2,
            "filter": ["all", airportKinds, ["has", "display_name"]],
            "layout": [
                "text-field": ["get", "display_name"],
                "text-font": ["Noto Sans Bold"],
                "text-size": [
                    "interpolate", ["linear"], ["zoom"],
                    9.2, 9.4 * adaptive,
                    12.5, 11.2 * adaptive,
                ],
                "text-max-width": 9.5,
                "text-justify": "center",
                "text-anchor": "top",
                "text-offset": [0, 0.85],
                "text-padding": 3,
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": false,
                "text-ignore-placement": false,
            ],
            "paint": [
                "text-color": "#eef4fc",
                "text-halo-color": haloColor,
                "text-halo-width": 2.0,
            ],
        ]

        let navFixColor: [Any] = [
            "match",
            ["get", "kind"],
            ["vor", "vortac", "vor_dme", "tacan", "dme"], "#7cc4ff",
            ["ndb", "ndb_dme", "vfr"], "#ff8cd4",
            "site", "#ffffff",
            "#e8f1fa",
        ]
        var navaidFixLayer: [String: Any] = [
            "id": "aero-navaid-fix-label",
            "type": "symbol",
            "source": sourceName,
            "minzoom": onPaperChart ? 8.0 : 5.8,
            "filter": ["all", ["has", "ident"], ["!", nonLabelFeatureKinds]],
            "layout": [
                "text-field": ["coalesce", ["get", "tag_label"], ["get", "ident"]],
                "text-font": ["Noto Sans Bold"],
                "text-size": 10.2 * adaptive,
                "text-anchor": "top",
                "text-offset": [0, 0.9],
                "text-padding": 2,
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": false,
                "text-ignore-placement": false,
            ],
            "paint": [
                "text-color": navFixColor,
                "text-halo-color": haloColor,
                "text-halo-width": 1.8,
            ],
        ]

        if let sourceLayer, !sourceLayer.isEmpty {
            rwyEndLayer["source-layer"] = sourceLayer
            aptIdentLayer["source-layer"] = sourceLayer
            aptNameLayer["source-layer"] = sourceLayer
            navaidFixLayer["source-layer"] = sourceLayer
        }
        return [navaidFixLayer, rwyEndLayer, aptNameLayer, aptIdentLayer]
    }

    /// Rotating beacon stars (`z >= 8.0`) rendered at surveyed `AM_Beacon` coordinates or IAC 2
    /// §3.9.8.2 north-limit positions when true-to-scale runways render, never smaller than Sectional/TAC.
    static func buildPhysicalBeaconStyleLayers(
        onPaperChart: Bool,
        scaleProfile: MapSymbologyScaleProfile = .ipadPro11Default
    ) -> [[String: Any]] {
        let adaptive = Double(scaleProfile.adaptiveScale)
        let minBeaconScale = max(1.0, adaptive)
        let midBeaconScale = max(1.08, 1.08 * adaptive)
        let maxBeaconScale = max(1.24, 1.24 * adaptive)
        let starLayer: [String: Any] = [
            "id": "aero-airport-beacon-physical",
            "type": "symbol",
            "source": "airport_beacons",
            "minzoom": 8.0,
            "layout": [
                "icon-image": ["get", "icon_id"],
                "icon-size": [
                    "interpolate", ["linear"], ["zoom"],
                    8.0, minBeaconScale,
                    12.0, midBeaconScale,
                    15.0, maxBeaconScale,
                ],
                "icon-rotation-alignment": "viewport",
                "icon-pitch-alignment": "viewport",
                "icon-allow-overlap": true,
                "icon-ignore-placement": true,
            ],
            "paint": [
                "icon-opacity": onPaperChart ? 0.92 : 0.98,
            ],
        ]
        let labelLayer: [String: Any] = [
            "id": "aero-airport-beacon-label",
            "type": "symbol",
            "source": "airport_beacons",
            "minzoom": 13.0,
            "layout": [
                "text-field": "BCN",
                "text-font": ["Noto Sans Bold"],
                "text-size": 9.5,
                "text-anchor": "top",
                "text-offset": [0, 0.85],
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": true,
                "text-ignore-placement": true,
            ],
            "paint": [
                "text-color": "#7cc4ff",
                "text-halo-color": "#000000",
                "text-halo-width": 1.8,
            ],
        ]
        return [starLayer, labelLayer]
    }

    // MARK: - Explicit Non-Earth Planetary Style (`Moon IAU`, `Mars IAU`)

    static func buildPlanetaryStyleJson(
        for body: CelestialBody,
        routeGeoJson: String = "",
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

        let routeObj = (routeGeoJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        let aeroNavObj = (aeroNavGeoJson.data(using: .utf8).flatMap { try? JSONSerialization.jsonObject(with: $0) })
            ?? ["type": "FeatureCollection", "features": []]
        let sources: [String: Any] = [
            "planetary_features": [
                "type": "geojson",
                "data": ["type": "FeatureCollection", "features": features],
            ],
            "flight_plan_route": [
                "type": "geojson",
                "maxzoom": 16,
                "buffer": 128,
                "data": routeObj,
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
        layers.append(contentsOf: buildRouteLegStyleLayers(
            sourceName: "flight_plan_route",
            onPaperChart: false,
            scaleProfile: scaleProfile
        ))
        layers.append(contentsOf: buildRouteWaypointHighlightLayers(
            sourceName: "flight_plan_route",
            onPaperChart: false,
            scaleProfile: scaleProfile
        ))
        layers.append(contentsOf: buildAeroNavPointSymbolLayers(
            sourceName: "aero_nav_points",
            sourceLayer: nil,
            onPaperChart: false,
            scaleProfile: scaleProfile
        ))
        layers.append(contentsOf: buildAeroNavLabelStyleLayers(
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
