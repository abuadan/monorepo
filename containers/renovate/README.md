# Monorepo Renovate OCI Image

A multi-stage OCI container image packaging [Renovate](https://github.com/renovatebot/renovate) with the complete toolchain required by this monorepo to synchronize dependencies and lockfiles.

## Features & Architecture

* **Bazel Native (`rules_oci`)**:
  * Assembles OCI image layers hermetically in Bazel using `oci_image` and `pkg_tar`.
  * Loads directly into any OCI container runtime (Docker, Podman) using `oci_load`.
* **Multi-Stage Build (`Dockerfile`)**:
  * **Stage 1 (`toolchain-builder`)**: Fetches and prepares hermetic developer toolchains:
    * **Bazel / Bazelisk**: For `MODULE.bazel` Bzlmod resolution and lockfile maintenance.
    * **Buildifier**: For auto-formatting `MODULE.bazel` and `BUILD.bazel` files after updates.
    * **Astral uv**: High-performance Python package management for `requirements.lock`.
    * **Rust & Cargo**: Stable toolchain for updating `rust/Cargo.lock`.
    * **Go SDK**: For `go.mod` and `go.sum` resolution.
  * **Stage 2 (`runtime`)**: Minimal runtime based on a pinned official Renovate release, with the above toolchains injected into `/usr/local/bin` and non-root execution.
* **Dual Execution Modes**:
  * **Local Mode**: Inspects and runs directly against your local workspace disk without needing cloud accounts.
  * **GitHub Actions Mode**: Seamlessly plugs into GitHub Actions CI workflows.

---

## Running with Bazel & rules_oci

### 1. Build and Load the OCI Image into Local Docker/Podman

```bash
bazel run //containers/renovate:load
```

This builds the OCI image layers using `rules_oci` (without needing Docker for the build step) and loads the resulting image into your local container daemon as `monorepo-renovate:latest`.

### 2. Run Renovate Locally

```bash
bazel run //containers/renovate:run
```

This mounts the workspace root into the container at `/usr/src/app` and runs Renovate in local analysis mode (`--platform=local`).

---

## Deploying in GitHub Actions

You can use this exact image in a scheduled GitHub Actions workflow:

```yaml
name: Renovate

on:
  schedule:
    - cron: '0 4 * * 1' # Runs weekly on Mondays at 4:00 AM UTC
  workflow_dispatch:

jobs:
  renovate:
    runs-on: ubuntu-latest
    steps:
      - name: Checkout repository
        uses: actions/checkout@v4

      - name: Setup Bazel
        uses: bazel-contrib/setup-bazel@0.8.5
        with:
          bazelisk-version: latest

      - name: Build and Load OCI Image via rules_oci
        run: bazel run //containers/renovate:load

      - name: Run Renovate
        env:
          RENOVATE_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          GITHUB_ACTIONS: "true"
        run: |
          docker run --rm \
            -v "${{ github.workspace }}":/usr/src/app \
            -w /usr/src/app \
            -e GITHUB_ACTIONS="true" \
            -e GITHUB_REPOSITORY="${{ github.repository }}" \
            -e RENOVATE_TOKEN="${{ secrets.GITHUB_TOKEN }}" \
            monorepo-renovate:latest
```
