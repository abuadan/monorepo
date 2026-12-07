"""Helpers for Swift targets, which only build under `--config=swift`."""

# Set as `target_compatible_with` on every Swift target. Without `--config=swift` the target
# is incompatible, so `bazel test //...` skips it instead of reaching for the host Xcode.
SWIFT_COMPATIBLE = select({
    "//swift:is_enabled": [],
    "//conditions:default": ["@platforms//:incompatible"],
})
