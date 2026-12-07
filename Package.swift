// swift-tools-version: 5.9

// External Swift packages for the monorepo. Bazel reads this file and Package.resolved
// through rules_swift_package_manager (`swift_deps.from_package` in MODULE.bazel), and
// each dependency becomes a `@swiftpkg_<name>` repository.
//
// To add a dependency: add it below, run `swift package resolve`, then add its
// `swiftpkg_<name>` repo to the `use_repo(swift_deps, ...)` call in MODULE.bazel.
// First-party Swift code is built with Bazel (`swift_library`), not SwiftPM targets.

import PackageDescription

let package = Package(
    name: "monorepo",
    dependencies: [
        .package(url: "https://github.com/apple/swift-log", from: "1.6.0"),
    ]
)
