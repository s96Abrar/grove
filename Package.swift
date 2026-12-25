// swift-tools-version: 6.2
import PackageDescription
let package = Package(name: "Stirro", platforms: [.macOS(.v14)], products: [.executable(name: "Stirro", targets: ["Stirro"])], dependencies: [.package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.2")], targets: [.executableTarget(name: "Stirro", dependencies: [.product(name: "SwiftTerm", package: "SwiftTerm")]), .testTarget(name: "StirroTests", dependencies: ["Stirro"])], swiftLanguageModes: [.v5])
