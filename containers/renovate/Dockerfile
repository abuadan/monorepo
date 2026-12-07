# syntax=docker/dockerfile:1.29

# ==============================================================================
# Stage 1: Toolchain Builder Stage
# Downloads and prepares toolchains required for monorepo lockfile updates:
# - Bazelisk & Bazel launcher
# - Buildifier (Bazel formatting)
# - Astral uv (Python package management)
# - Rust & Cargo (minimal stable toolchain)
# - Go SDK
# ==============================================================================
FROM ubuntu:26.04 AS toolchain-builder

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

ARG TARGETARCH

# Install essential fetch dependencies
# Keep these on the current Ubuntu security pocket so builds receive security updates.
# hadolint ignore=DL3008
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    tar \
    xz-utils \
    && rm -rf /var/lib/apt/lists/*

# 1. Install Bazelisk & symlink to bazel
RUN case "${TARGETARCH:-amd64}" in \
      "amd64") BAZELISK_ARCH="amd64" ;; \
      "arm64") BAZELISK_ARCH="arm64" ;; \
      *) echo "Unsupported target architecture: ${TARGETARCH}" && exit 1 ;; \
    esac && \
    curl -fsSL -o /usr/local/bin/bazelisk "https://github.com/bazelbuild/bazelisk/releases/latest/download/bazelisk-linux-${BAZELISK_ARCH}" && \
    chmod +x /usr/local/bin/bazelisk && \
    ln -s /usr/local/bin/bazelisk /usr/local/bin/bazel

# 2. Install Buildifier (Bazel Starlark formatter)
RUN case "${TARGETARCH:-amd64}" in \
      "amd64") BUILDIFIER_ARCH="amd64" ;; \
      "arm64") BUILDIFIER_ARCH="arm64" ;; \
      *) echo "Unsupported target architecture: ${TARGETARCH}" && exit 1 ;; \
    esac && \
    curl -fsSL -o /usr/local/bin/buildifier "https://github.com/bazelbuild/buildtools/releases/latest/download/buildifier-linux-${BUILDIFIER_ARCH}" && \
    chmod +x /usr/local/bin/buildifier

# 3. Install Astral uv for Python
RUN curl -fsSL https://astral.sh/uv/install.sh | env UV_INSTALL_DIR="/usr/local/bin" sh

# 4. Install Rust & Cargo (minimal profile)
ENV RUSTUP_HOME=/opt/rust/rustup \
    CARGO_HOME=/opt/rust/cargo
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y \
    --profile minimal \
    --default-toolchain stable \
    --no-modify-path && \
    chmod -R a+rwx /opt/rust

# 5. Install Go
ENV GO_VERSION=1.23.4
RUN case "${TARGETARCH:-amd64}" in \
      "amd64") GO_ARCH="amd64" ;; \
      "arm64") GO_ARCH="arm64" ;; \
      *) echo "Unsupported target architecture: ${TARGETARCH}" && exit 1 ;; \
    esac && \
    curl -fsSL "https://go.dev/dl/go${GO_VERSION}.linux-${GO_ARCH}.tar.gz" | tar -C /usr/local -xz

# ==============================================================================
# Stage 2: Final Runtime Stage
# Based on the official Renovate image with all monorepo toolchains integrated
# ==============================================================================
FROM renovate/renovate:45.20.1 AS runtime

USER root

# Copy Bazelisk, Bazel, Buildifier, uv
COPY --from=toolchain-builder /usr/local/bin/bazelisk /usr/local/bin/bazelisk
COPY --from=toolchain-builder /usr/local/bin/bazel /usr/local/bin/bazel
COPY --from=toolchain-builder /usr/local/bin/buildifier /usr/local/bin/buildifier
COPY --from=toolchain-builder /usr/local/bin/uv /usr/local/bin/uv
COPY --from=toolchain-builder /usr/local/bin/uvx /usr/local/bin/uvx

# Copy Go
COPY --from=toolchain-builder /usr/local/go /usr/local/go
ENV PATH="/usr/local/go/bin:${PATH}"

# Copy Rust
COPY --from=toolchain-builder /opt/rust /opt/rust
ENV RUSTUP_HOME=/opt/rust/rustup \
    CARGO_HOME=/opt/rust/cargo \
    PATH="/opt/rust/cargo/bin:${PATH}"

# Copy configuration and entrypoint helper
COPY entrypoint.sh /usr/local/bin/renovate-entrypoint.sh
COPY config.js /usr/src/app/config.js
RUN chmod +x /usr/local/bin/renovate-entrypoint.sh

# Switch back to the base image's non-root user, "ubuntu" (UID 12021).
# Numeric so the runtime need not resolve the name (hadolint DL3066).
USER 12021

ENTRYPOINT ["/usr/local/bin/renovate-entrypoint.sh"]
CMD ["renovate"]
