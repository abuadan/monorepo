# Swift

Swift code in this monorepo is built with Bazel ([rules_swift](https://github.com/bazelbuild/rules_swift)).
External Swift packages come from SwiftPM through
[rules_swift_package_manager](https://github.com/cgrindel/rules_swift_package_manager).

## Current setup

- **Swift is opt-in.** The default `bazel test //...` uses only hermetic toolchains (LLVM, Rust, Go,
  and so on) and **skips every Swift target**. Swift builds only with `--config=swift`:

  ```sh
  bazel test --config=swift //swift/...
  ```

- `--config=swift` (see `.bazelrc`) turns on the `//swift:enabled` flag, adds the Apple C/C++
  toolchain (Xcode's clang) for that invocation only, and sets the macOS deployment target.
- Every Swift target must set `target_compatible_with = SWIFT_COMPATIBLE` (from
  `//swift:defs.bzl`), so the default build skips it instead of reaching for Xcode.
- External packages: list them in `/Package.swift`, run `swift package resolve`, then add the
  `swiftpkg_<name>` repository to `use_repo(swift_deps, ...)` in `MODULE.bazel`. Depend on them as
  `@swiftpkg_<name>//:<Product>`.
- `greeter/` is a smoke test for the toolchain and the SwiftPM path. It uses `swift-log`.

## Shortcoming: Swift builds are not hermetic

`--config=swift` uses the Xcode installed on the host. Builds therefore depend on machine state:

- **Which Xcode is selected.** Bazel builds with whatever `xcode-select -p` points at. If Xcode
  was never selected explicitly, tests fail to launch with `Library not loaded:
  @rpath/libXCTestSwiftSupport.dylib`. Fix it once per machine:

  ```sh
  sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
  ```

- **The Apple SDKs.** Building for macOS or iOS needs Apple's SDKs (Darwin headers, `libSystem`,
  the frameworks). Apple's license allows them only inside Xcode or the Command Line Tools, so
  Bazel cannot download and pin them the way it does other toolchains. **No Bazel setup that
  targets Apple platforms is fully hermetic.** This applies to iOS apps too.

## What happens when Xcode, macOS or iOS is upgraded

**Upgrading Xcode** (which brings new iOS and macOS SDKs):

1. **Bazel keeps a stale description of Xcode.** It records the installed Xcode once in the cached
   `local_config_xcode` repository and does not notice upgrades. The symptom is an error like
   `configurable attribute "actual" in @@rules_swift++system_sdk+system_sdk//:... doesn't match
   this configuration`. Refresh it after every Xcode upgrade:

   ```sh
   bazel fetch --force --repo=@@bazel_tools+xcode_configure_extension+local_config_xcode
   ```

2. **Every Swift target rebuilds**, because the compiler changed. This happens once.
3. **New deprecation warnings can fail the build.** Fix them, or the build stays red.
4. **Old deployment targets can be dropped.** If the new Xcode no longer supports the minimum in
   `.bazelrc` (`--macos_minimum_os`), raise it.
5. **Simulator runtimes** may need downloading before iOS tests run (once iOS tests exist).
6. **The `xcode-select` choice** may need setting again if Xcode moved or the selection was lost.

**Upgrading macOS** is usually harmless for Bazel itself. It can force an Xcode upgrade (then
everything above applies), and it can reset the Command Line Tools or the `xcode-select` choice.

**Upgrading iOS on a device** does not affect the build. Installing and debugging on that device
needs an Xcode that supports its iOS version, so it can push you into an Xcode upgrade.

## Possible solutions

None of these are in place yet.

1. **Pin the Xcode version in the repo.** Declare the expected Xcode with apple_support's
   `xcode_version` / `xcode_config` rules and select it in `.bazelrc`. A build on a different
   Xcode then fails immediately with a clear "Xcode X required" error, instead of drifting or
   failing later with confusing errors. An Xcode upgrade becomes a deliberate commit: install,
   update the pin, fix warnings and deployment targets, commit. This makes Apple builds
   reproducible, though still not hermetic.
2. **Pin the iOS deployment target** in `.bazelrc` (`--ios_minimum_os`) alongside the macOS one,
   once iOS code exists.
3. **Add [rules_apple](https://github.com/bazelbuild/rules_apple)** for iOS apps:
   `ios_application`, simulator test runners and code signing. iOS builds always need Xcode, so
   they stay under `--config=swift`.
4. **Build platform-independent Swift libraries hermetically on Linux.** rules_swift can download
   a SHA-pinned toolchain from swift.org (`swift.toolchain(...)`, see rules_swift's
   `doc/standalone_toolchain.md`). For Linux targets it also downloads an Ubuntu sysroot, so
   nothing comes from the host. Caveats:
   - It builds on Linux hosts only. On a Mac, run it in a pinned container or in CI.
   - On Linux, Foundation is swift-corelibs-foundation, and UIKit, SwiftUI and other Apple-only
     frameworks don't exist. Libraries that import them can only be tested with Xcode.
   - The macOS flavour of that toolchain pins the compiler but still uses the host's macOS SDK,
     so it is not hermetic either.
5. **Remote execution on macOS workers with a pinned Xcode** is the closest Apple builds get to
   hermetic: every build uses the same Xcode, whatever is installed on the developer's machine.

A sensible order: (1) and (2) when the first real Swift code lands, (3) with the first iOS app,
and (4) with the first library meant to be shared, plus a CI job that builds and tests it on
Linux.
