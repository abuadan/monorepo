# Containers (`containers/`)

This directory houses container definitions, OCI images, and tooling images managed by and used within this monorepo.

## Structure

```text
containers/
├── README.md               # Overview and container standards
└── renovate/               # Multi-stage Renovate OCI image with monorepo toolchains
    ├── BUILD.bazel         # Bazel runner target (//containers/renovate:run_local)
    ├── Dockerfile          # Multi-stage builder & runtime OCI definition
    ├── config.js           # Default Renovate configuration
    ├── entrypoint.sh       # Smart entrypoint for local and CI environments
    ├── run-local.sh        # Local runner script
    └── README.md           # Usage documentation
```

## Standards & Best Practices

1. **Tooling & Platform Containers**:
   * Auxiliary tools, CI runners, and local developer containers live in `containers/<tool-name>/`.
2. **Application Containers**:
   * Services (Python, Rust, Go) that are deployable products should keep their container specifications co-located with their code (e.g. `rust/crates/<service>/Dockerfile` or via Bazel `rules_oci`).
3. **Multi-Stage Builds**:
   * All container definitions should leverage multi-stage builds (`ARG TARGETARCH`, builder stages, and minimal runtime distroless/unprivileged user bases).
