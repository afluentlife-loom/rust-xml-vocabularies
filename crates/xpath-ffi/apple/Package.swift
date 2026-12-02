// swift-tools-version:6.0
// cl plan-0221: xpath-ffi as a SwiftPM package — the xcframework of static
// libraries (macOS, iOS, iOS simulator) and the Swift binding uniffi
// generates for it. Assembled by apple/build.sh into target/apple/XPathFFI;
// README.md says how an app takes it.
import PackageDescription

let package = Package(
    name: "XPathFFI",
    platforms: [.macOS(.v12), .iOS(.v15)],
    products: [
        .library(name: "XPathFFI", targets: ["XPathFFI"]),
    ],
    targets: [
        // the Rust library and uniffi's C header; the module map is named
        // module.modulemap so the clang module xpath_ffiFFI is found
        .binaryTarget(name: "xpath_ffiFFI", path: "xpath_ffiFFI.xcframework"),
        // the generated binding, as uniffi wrote it (it compiles clean in
        // the Swift 6 language mode)
        .target(name: "XPathFFI", dependencies: ["xpath_ffiFFI"]),
        // plan-0213's harness, unchanged, run by `swift run Harness' (macOS);
        // Swift 5 mode: its top-level `failures' is mutated from a
        // concurrently executing closure, an error in Swift 6
        .executableTarget(
            name: "Harness",
            dependencies: ["XPathFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        // the same checks as an XCTest, for the iOS simulator
        .testTarget(name: "XPathFFITests", dependencies: ["XPathFFI"]),
    ]
)
