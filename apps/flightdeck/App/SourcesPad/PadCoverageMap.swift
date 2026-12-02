import MapKit
import SwiftUI
import FlightDeckKit

/// How a published item stands on this iPad, for colouring its coverage.
enum PadCoverageState: Equatable {
    case available
    case downloading
    case installed
    case failed

    var fill: Color {
        switch self {
        case .available: .white.opacity(0.10)
        case .downloading: .blue.opacity(0.35)
        case .installed: .green.opacity(0.35)
        case .failed: .red.opacity(0.35)
        }
    }

    var stroke: Color {
        switch self {
        case .available: .white.opacity(0.55)
        case .downloading: .blue
        case .installed: .green
        case .failed: .red
        }
    }
}

/// One item drawn on a coverage map.
struct PadCoverageItem: Identifiable, Equatable {
    let area: CoverageArea
    let state: PadCoverageState
    var id: String { area.id }
}

/// A globe showing where each item of a set is, coloured by what this iPad holds. A tap selects
/// the smallest item under it.
struct PadCoverageMap: View {
    let items: [PadCoverageItem]
    @Binding var selection: String?
    @State private var position: MapCameraPosition = .automatic

    var body: some View {
        MapReader { proxy in
            Map(position: $position, interactionModes: [.pan, .zoom, .rotate]) {
                ForEach(outlines) { outline in
                    MapPolygon(coordinates: outline.coordinates)
                        .foregroundStyle(outline.selected ? outline.state.stroke.opacity(0.45) : outline.state.fill)
                        .stroke(outline.selected ? Color.yellow : outline.state.stroke,
                                lineWidth: outline.selected ? 3 : 1)
                }
            }
            .mapStyle(.imagery(elevation: .realistic))
            .mapControls { MapCompass() }
            .onTapGesture { point in
                guard let coordinate = proxy.convert(point, from: .local) else { return }
                let hit = CoverageArea.hit(items.map(\.area), latitude: coordinate.latitude,
                                           longitude: coordinate.longitude)
                selection = hit == selection ? nil : hit
            }
        }
        .onAppear { position = Self.camera(fitting: items.map(\.area)) }
        .onChange(of: selection) { _, id in
            guard let id, let area = items.first(where: { $0.id == id })?.area else { return }
            withAnimation(.easeInOut(duration: 0.6)) { position = Self.camera(fitting: [area], minimum: 1_500_000) }
        }
    }

    private var outlines: [PadCoverageOutline] {
        items.flatMap { item in
            item.area.boxes.enumerated().map { index, box in
                PadCoverageOutline(
                    id: "\(item.id)#\(index)",
                    coordinates: box.ring().map { CLLocationCoordinate2D(latitude: $0.latitude, longitude: $0.longitude) },
                    state: item.state,
                    selected: item.id == selection
                )
            }
        }
        // Selected last, so its outline draws over its neighbours'.
        .sorted { !$0.selected && $1.selected }
    }

    /// A camera looking straight down on the areas from far enough away to see all of them; a
    /// world-wide set shows the whole globe.
    static func camera(fitting areas: [CoverageArea], minimum: Double = 800_000) -> MapCameraPosition {
        guard let frame = CoverageArea.frame(of: areas.flatMap(\.boxes)) else { return .automatic }
        let center = CLLocationCoordinate2D(latitude: frame.latitude, longitude: frame.longitude)
        let spanDegrees = max(frame.longitudeSpan, frame.latitudeSpan * 1.4)
        let distance = min(max(spanDegrees * 111_000 * 2.4, minimum), 26_000_000)
        return .camera(MapCamera(centerCoordinate: center, distance: distance, heading: 0, pitch: 0))
    }
}

private struct PadCoverageOutline: Identifiable {
    let id: String
    let coordinates: [CLLocationCoordinate2D]
    let state: PadCoverageState
    let selected: Bool
}

/// A small still map of where items are, for a list row. Shows `fallback` until the map is
/// drawn, and when the items say nothing about where they are.
struct PadCoverageThumbnail<Fallback: View>: View {
    let items: [PadCoverageItem]
    @ViewBuilder let fallback: () -> Fallback
    @State private var image: UIImage?
    @Environment(\.displayScale) private var scale

    private static var size: CGSize { CGSize(width: 54, height: 38) }

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image)
                    .resizable()
                    .frame(width: Self.size.width, height: Self.size.height)
                    .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(.white.opacity(0.15)))
            } else {
                fallback().frame(width: Self.size.width, height: Self.size.height)
            }
        }
        .task(id: items) {
            let telling = items.count == 1 || CoverageArea.distinguish(items.map(\.area))
            image = telling && items.contains(where: { $0.area.isLocalized })
                ? await Self.render(items.filter(\.area.isLocalized), scale: scale)
                : nil
        }
    }

    private static func render(_ items: [PadCoverageItem], scale: CGFloat) async -> UIImage? {
        guard let frame = CoverageArea.frame(of: items.flatMap(\.area.boxes)) else { return nil }
        let options = MKMapSnapshotter.Options()
        options.region = MKCoordinateRegion(
            center: CLLocationCoordinate2D(latitude: frame.latitude, longitude: frame.longitude),
            span: MKCoordinateSpan(latitudeDelta: min(frame.latitudeSpan * 1.3 + 2, 170),
                                   longitudeDelta: min(frame.longitudeSpan * 1.3 + 2, 359))
        )
        options.size = size
        options.scale = scale
        options.mapType = .mutedStandard
        options.pointOfInterestFilter = .excludingAll
        options.traitCollection = UITraitCollection(userInterfaceStyle: .dark)
        guard let snapshot = try? await MKMapSnapshotter(options: options).start() else { return nil }
        return UIGraphicsImageRenderer(size: size).image { context in
            snapshot.image.draw(at: .zero)
            for item in items {
                for box in item.area.boxes {
                    let path = UIBezierPath()
                    for (index, point) in box.ring().enumerated() {
                        let p = snapshot.point(for: CLLocationCoordinate2D(latitude: point.latitude, longitude: point.longitude))
                        if index == 0 { path.move(to: p) } else { path.addLine(to: p) }
                    }
                    path.close()
                    UIColor(item.state.fill).setFill()
                    path.fill()
                    UIColor(item.state.stroke).setStroke()
                    path.lineWidth = 1 / max(scale, 1) * 1.5
                    path.stroke()
                }
            }
            _ = context
        }
    }
}
