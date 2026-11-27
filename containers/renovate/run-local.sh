#!/usr/bin/env bash
set -euo pipefail

# Determine workspace root (supports both direct execution and 'bazel run')
WORKSPACE_ROOT="${BUILD_WORKSPACE_DIRECTORY:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE_NAME="monorepo-renovate:latest"

# Locate container runtime (docker or podman)
CONTAINER_CLI=""
if command -v docker &>/dev/null; then
  CONTAINER_CLI="docker"
elif command -v podman &>/dev/null; then
  CONTAINER_CLI="podman"
else
  echo "Error: Neither docker nor podman was found on your system."
  echo "Please install Docker Desktop, OrbStack, Colima, or Podman to run containers locally."
  exit 1
fi

# Load image built via Bazel rules_oci if present, else build via Dockerfile
LOAD_SCRIPT="${SCRIPT_DIR}/load.sh"
if [[ -f "${LOAD_SCRIPT}" ]]; then
  echo "==> Loading OCI image built hermetically by Bazel rules_oci..."
  "${LOAD_SCRIPT}"
elif ! "${CONTAINER_CLI}" image inspect "${IMAGE_NAME}" &>/dev/null; then
  echo "==> Building Renovate OCI image via Dockerfile (${IMAGE_NAME})..."
  "${CONTAINER_CLI}" build -t "${IMAGE_NAME}" -f "${SCRIPT_DIR}/Dockerfile" "${SCRIPT_DIR}"
fi

echo "==> Running Renovate locally against workspace: ${WORKSPACE_ROOT}"
exec "${CONTAINER_CLI}" run --rm -it \
  -v "${WORKSPACE_ROOT}":/usr/src/app \
  -w /usr/src/app \
  -e RENOVATE_PLATFORM="local" \
  "${IMAGE_NAME}" \
  renovate --platform=local "$@"
