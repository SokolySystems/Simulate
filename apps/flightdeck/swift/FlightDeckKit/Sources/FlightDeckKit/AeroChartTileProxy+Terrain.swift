import Foundation
import Network

/// Terrain tiles on loopback: an installed offline pack first, the online Mapterhorn source when
/// no pack holds the tile and the network is up, and otherwise the nearest held ancestor
/// upsampled, so a region's edge or a zoom past the packs shows no hole or step. All are
/// Terrarium tiles, so the map uses one raster-dem source whichever answers.
extension AeroChartTileProxy {
    /// The loopback template of the terrain source (`http://127.0.0.1:<port>/terrain/{z}/{x}/{y}.webp`).
    public func terrainTileTemplateUrl() -> String? {
        guard let port = startIfNeeded() else { return nil }
        return "http://127.0.0.1:\(port)/terrain/{z}/{x}/{y}.webp"
    }

    /// The highest zoom the terrain source can serve now: the online source's while the network
    /// is up, otherwise the most detailed installed pack's, so the map overzooms instead of asking
    /// for tiles nothing can serve.
    public func terrainMaxZoom() -> Int {
        isNetworkReachable
            ? min(max(TerrainTiles.onlineMaxZoom, terrainTiles.maxZoom ?? 0), 12)
            : (terrainTiles.maxZoom ?? 0)
    }

    func handleTerrainTileRequest(
        segments: [String],
        headOnly: Bool,
        keepAlive: Bool,
        remainingBuffer: Data,
        on connection: NWConnection
    ) {
        let respond = { [weak self] (status: String, body: Data, tier: String) in
            let type = body.isEmpty ? "text/plain" : (body.starts(with: [0x89, 0x50, 0x4E, 0x47]) ? "image/png" : "image/webp")
            self?.sendHttpResponse(
                on: connection,
                status: status,
                contentType: type,
                cacheControl: "no-store",
                extraHeaders: ["X-Sokoly-Tile-Tier": tier],
                body: body,
                headOnly: headOnly,
                keepAlive: keepAlive,
                remainingBuffer: remainingBuffer
            )
        }
        let yText = segments.count == 3 ? (segments[2] as NSString).deletingPathExtension : ""
        guard segments.count == 3, let z = Int(segments[0]), let x = Int(segments[1]), let y = Int(yText),
              (0...22).contains(z), x >= 0, y >= 0, x < (1 << z), y < (1 << z) else {
            respond("404 Not Found", Data(), "bad-request")
            return
        }
        if let local = terrainTiles.tileData(z: z, x: x, y: y) {
            respond("200 OK", local, "offline-terrain")
            return
        }
        let tiles = terrainTiles
        let fallBack = { (tier: String) in
            if let upsampled = tiles.upsampledTile(z: z, x: x, y: y) {
                respond("200 OK", upsampled, "upsampled-terrain")
            } else {
                respond((tier == "offline" || tier == "upstream-miss") ? "404 Not Found" : "503 Service Unavailable", Data(), tier)
            }
        }
        guard isNetworkReachable, z <= TerrainTiles.onlineMaxZoom, let url = TerrainTiles.onlineUrl(z: z, x: x, y: y) else {
            fallBack("offline")
            return
        }
        urlSession.dataTask(with: url) { data, response, _ in
            let status = (response as? HTTPURLResponse)?.statusCode
            if status == 200, let data, !data.isEmpty {
                respond("200 OK", data, "upstream-terrain")
            } else if status == 404 {
                fallBack("upstream-miss")
            } else {
                fallBack("upstream-error")
            }
        }.resume()
    }
}
