module.exports = {
  // Allow Renovate to run post-upgrade commands for lockfile and format synchronization
  allowedPostUpgradeCommands: [
    "^buildifier -mode=fix",
    "^bazel run //:buildifier.fix$",
    "^cargo update",
    "^pnpm",
    "^uv",
  ],

  // Platform defaults (can be overridden by environment variables)
  platform: process.env.RENOVATE_PLATFORM || "local",
  onboarding: false,
  requireConfig: "optional",

  // Base configuration
  extends: ["config:recommended"],

  // ---------------------------------------------------------------------------
  // Bazel Central Registry (BCR) & Bzlmod Configuration
  // ---------------------------------------------------------------------------
  "bazel-module": {
    enabled: true,
    fileMatch: ["(^|/)MODULE\\.bazel$"],
  },

  // Semantic commits configuration
  semanticCommits: "enabled",
  semanticCommitType: "chore",
  semanticCommitScope: "deps",

  // Custom managers to track toolchains declared in MODULE.bazel
  customManagers: [
    {
      customType: "regex",
      description: "Update Go SDK version in MODULE.bazel",
      fileMatch: ["(^|/)MODULE\\.bazel$"],
      matchStrings: [
        'go_sdk\\.download\\(\\s*name\\s*=\\s*"go_sdk",\\s*version\\s*=\\s*"(?<currentValue>[^"]+)"',
      ],
      datasourceTemplate: "golang-version",
      depNameTemplate: "golang",
    },
    {
      customType: "regex",
      description: "Update NodeJS toolchain version in MODULE.bazel",
      fileMatch: ["(^|/)MODULE\\.bazel$"],
      matchStrings: [
        'node\\.toolchain\\([\\s\\S]*?node_version\\s*=\\s*"(?<currentValue>[^"]+)"',
      ],
      datasourceTemplate: "node-version",
      depNameTemplate: "node",
    },
  ],

  // Package grouping and automation rules
  packageRules: [
    {
      description: "Group Bazel rulesets from BCR",
      matchManagers: ["bazel-module"],
      matchPackagePatterns: ["^rules_", "^aspect_rules_"],
      groupName: "bazel-rules",
    },
    {
      description: "Group C/C++ libraries from BCR",
      matchManagers: ["bazel-module"],
      matchPackagePatterns: [
        "^zlib$",
        "^libpng$",
        "^freetype$",
        "^libexpat$",
        "^libjpeg_turbo$",
        "^libffi$",
        "^glib$",
        "^harfbuzz$",
        "^pixman$",
        "^cairo$",
      ],
      groupName: "bcr-c-cpp-libraries",
    },
    {
      description: "Group Rust crates",
      matchManagers: ["cargo"],
      groupName: "rust-crates",
    },
    {
      description: "Auto-format MODULE.bazel with Buildifier after BCR updates",
      matchManagers: ["bazel-module"],
      postUpgradeTasks: {
        commands: ["buildifier -mode=fix MODULE.bazel"],
        fileFilters: ["MODULE.bazel"],
        executionMode: "update",
      },
    },
  ],
};
