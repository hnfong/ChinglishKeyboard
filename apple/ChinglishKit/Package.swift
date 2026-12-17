// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "ChinglishKit",
    platforms: [
        .macOS(.v13),
        .iOS(.v15),
    ],
    products: [
        .library(name: "ChinglishKit", targets: ["ChinglishKit"]),
    ],
    targets: [
        .target(
            name: "CChinglish",
            path: "Sources/CChinglish",
            publicHeadersPath: "include"
        ),
        .target(
            name: "ChinglishKit",
            dependencies: ["CChinglish"],
            path: "Sources/ChinglishKit"
        ),
    ]
)
