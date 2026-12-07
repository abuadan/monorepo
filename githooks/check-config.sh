#!/usr/bin/env bash
# Bazel workspace status command (see .bazelrc). Prints nothing on stdout, so
# it adds no stamp keys; it only reminds developers to enable githooks/.
if [[ -z "${CI:-}" ]] && [[ "$(git rev-parse --is-inside-work-tree 2>/dev/null)" == "true" ]] &&
  [[ -z "$(git config core.hooksPath)" ]]; then
  cat >&2 <<'MSG'
This repository formats and lints commits with hooks in githooks/.
Enable them with:

  git config core.hooksPath githooks

To silence this reminder instead: echo "build --workspace_status_command=" >> ~/.bazelrc
MSG
fi
