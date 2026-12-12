// swift-tools-version: 6.1

import PackageDescription

let package = Package(
    name: "FlightDeckKit",
    platforms: [
        .visionOS(.v2),
        .iOS(.v17),
        .macOS(.v14),
    ],
    products: [
        .library(name: "FlightDeckKit", targets: ["FlightDeckKit"]),
        .library(name: "FlightDeckAuth", targets: ["FlightDeckAuth"]),
    ],
    dependencies: [
        .package(
            url: "https://github.com/luofang34/IndicateAppleDisplay.git",
            revision: "e3f3207c00230f383899386e97e6e0840ba9b9c8"
        ),
    ],
    targets: [
        .binaryTarget(
            name: "FlightDeckFFI",
            path: "../../../target/flightdeck-ffi/FlightDeckFFI.xcframework"
        ),
        .target(
            name: "flightdeck_ffiFFI",
            dependencies: ["FlightDeckFFI"]
        ),
        // aerocred device authentication (Secure Enclave key, Keychain credential,
        // per-request presentation). Depends only on the C module, never on FlightDeckKit.
        .target(
            name: "FlightDeckAuth",
            dependencies: ["flightdeck_ffiFFI"]
        ),
        .target(
            name: "FlightDeckKit",
            dependencies: [
                "FlightDeckAuth",
                "flightdeck_ffiFFI",
                .product(name: "IndicateAppleDisplay", package: "IndicateAppleDisplay"),
            ]
        ),
        .testTarget(
            name: "FlightDeckKitTests",
            dependencies: [
                "FlightDeckKit",
                "FlightDeckAuth",
                .product(name: "IndicateAppleDisplay", package: "IndicateAppleDisplay"),
            ]
        ),
    ]
)
