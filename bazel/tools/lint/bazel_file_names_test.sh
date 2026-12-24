#!/usr/bin/env bash
# Tests of bazel_file_names.sh, whose path is the first argument.
set -euo pipefail

check=$PWD/$1
failures=0

accepts() {
	"$check" "$@" >/dev/null 2>&1 || {
		echo "rejected, but correct: $*" >&2
		failures=$((failures + 1))
	}
}

# The path and the right name must both be in the message.
rejects() {
	local path=$1 name=$2 message
	if message=$("$check" "$path" 2>&1); then
		echo "accepted, but wrong: $path" >&2
		failures=$((failures + 1))
	elif [[ "$message" != *"$path"*"$name"* ]]; then
		echo "$path: the message does not say $name: $message" >&2
		failures=$((failures + 1))
	fi
}

accepts BUILD BUILD.bazel a/BUILD "a b/BUILD.bazel" MODULE.bazel WORKSPACE WORKSPACE.bazel \
	WORKSPACE.bzlmod REPO.bazel
# Names that only look like one of Bazel's, and folders.
accepts build.rs build/main.rs Build/a.txt rust/BUILD.md BUILD.bootlin.bazel builds a/module.rs

rejects a/Build.bazel BUILD.bazel
rejects build.bazel BUILD.bazel
rejects a/BUILD.Bazel BUILD.bazel
rejects a/build BUILD
rejects "a b/Build" BUILD
rejects Module.bazel MODULE.bazel
rejects workspace WORKSPACE
rejects Workspace.bzlmod WORKSPACE.bzlmod
rejects repo.bazel REPO.bazel

# Every wrong name is reported, not only the first.
message=$("$check" a/Build BUILD b/Build.bazel 2>&1) && failures=$((failures + 1))
[[ "$message" == *a/Build*b/Build.bazel* ]] || {
	echo "not every name is reported: $message" >&2
	failures=$((failures + 1))
}

# With a file of the workspace's root, it checks what git tracks there, in git's spelling.
repository=$(mktemp -d)
trap 'rm -rf "$repository"' EXIT
git init --quiet "$repository"
touch "$repository/MODULE.bazel" "$repository/BUILD.bazel"
git -C "$repository" add .
"$check" --workspace "$repository/MODULE.bazel" || {
	echo "rejected a repository without a wrong name" >&2
	failures=$((failures + 1))
}
mkdir "$repository/a"
touch "$repository/a/Build.bazel"
git -C "$repository" add .
if "$check" --workspace "$repository/MODULE.bazel" 2>/dev/null; then
	echo "accepted a repository with a wrong name" >&2
	failures=$((failures + 1))
fi
if "$check" --workspace "$repository/missing/MODULE.bazel" 2>/dev/null; then
	echo "accepted a workspace that is not there" >&2
	failures=$((failures + 1))
fi

((failures == 0)) || {
	echo "$failures failed" >&2
	exit 1
}
