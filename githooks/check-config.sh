#!/usr/bin/env bash
# Bazel workspace status command (see .bazelrc). Prints nothing on stdout, so
# it adds no stamp keys; it only reminds developers to enable githooks/.

# Bazel runs this with bash (the line above). Started by hand from another shell
# (zsh, dash, or macOS `sh`, which is bash in POSIX mode without process
# substitution), hand it to bash before any bash-only syntax is read.
if [ -z "${BASH_VERSION:-}" ] || shopt -oq posix 2>/dev/null; then exec bash "$0" "$@"; fi
if [[ -z "${CI:-}" ]] && [[ "$(git rev-parse --is-inside-work-tree 2>/dev/null)" == "true" ]] &&
  [[ -z "$(git config core.hooksPath)" ]]; then
  cat >&2 <<'MSG'
This repository formats and lints commits with hooks in githooks/.
Enable them with:

  git config core.hooksPath githooks

To silence this reminder instead: echo "build --workspace_status_command=" >> ~/.bazelrc
MSG
fi
