#!/usr/bin/env bash
set -euo pipefail

# Allow git operations in mounted workspace directory
git config --global --add safe.directory /usr/src/app || true

# If running in GitHub Actions, automatically wire up repository and token defaults
if [[ "${GITHUB_ACTIONS:-}" == "true" ]]; then
  export RENOVATE_PLATFORM="${RENOVATE_PLATFORM:-github}"
  if [[ -n "${GITHUB_REPOSITORY:-}" ]]; then
    export RENOVATE_REPOSITORIES="${RENOVATE_REPOSITORIES:-${GITHUB_REPOSITORY}}"
  fi
  if [[ -z "${RENOVATE_TOKEN:-}" && -n "${GITHUB_TOKEN:-}" ]]; then
    export RENOVATE_TOKEN="${GITHUB_TOKEN}"
  fi
fi

# If invoked without arguments, run renovate with default configuration
if [[ $# -eq 0 ]]; then
  exec renovate
fi

# Otherwise pass all arguments through
exec "$@"
