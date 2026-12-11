import Foundation

/// Swift side of the map's GPU chart-pack layer (`maplibre_visionos_*chartpack*`).
enum ChartpackLayerFFI {
    /// Draws every pack at `paths` as one chart set in the style's custom layer `layerId`.
    /// Returns false if a pack cannot be opened.
    static func add(map: OpaquePointer, layerId: String, paths: [String]) -> Bool {
        // C strings must stay alive for the whole call, so they are duplicated and freed after.
        let cStrings: [UnsafeMutablePointer<CChar>?] = paths.map { strdup($0) }
        defer { cStrings.forEach { free($0) } }
        guard !cStrings.contains(where: { $0 == nil }) else { return false }
        let pointers: [UnsafePointer<CChar>?] = cStrings.map { $0.map { UnsafePointer($0) } }
        return layerId.withCString { layerCStr in
            pointers.withUnsafeBufferPointer { buffer in
                maplibre_visionos_add_chartpack_layer(map, layerCStr, buffer.baseAddress, buffer.count)
            }
        }
    }
}
