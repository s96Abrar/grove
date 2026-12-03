// swift-tools-version: 6.0
import PackageDescription
let package = Package(name: "st", dependencies: [.package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.2")], targets: [.executableTarget(name: "st", dependencies: [.product(name: "SwiftTerm", package: "SwiftTerm")])], swiftLanguageModes: [.v5])
