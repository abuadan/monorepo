#!/usr/bin/env bash
# Check that Bazel's own files have the exact name Bazel looks for. macOS takes `Build.bazel` for
# `BUILD.bazel`; Linux does not, and there the package does not exist. Buildifier reads what is in
# these files, not what they are called.
#
#   bazel_file_names.sh PATH...           check these paths (githooks/pre-commit: the staged files)
#   bazel_file_names.sh --workspace FILE  check every file git tracks in the folder of FILE
#
# The paths must be spelled as git has them: on macOS the disk does not show the mistake.
set -euo pipefail

names=(BUILD BUILD.bazel MODULE.bazel WORKSPACE WORKSPACE.bazel WORKSPACE.bzlmod REPO.bazel)

if [[ "${1:-}" == --workspace ]]; then
	root=$(dirname "$(readlink -f "$2")")
	paths=()
	while IFS= read -r -d '' path; do
		paths+=("$path")
	done < <(git -C "$root" ls-files -z)
	# Also when git failed: a check that read nothing must not pass.
	if [[ ${#paths[@]} -eq 0 ]]; then
		echo "bazel_file_names: git tracks no file in $root" >&2
		exit 1
	fi
	set -- "${paths[@]}"
fi

status=0
for path in "$@"; do
	file=${path##*/}
	for name in "${names[@]}"; do
		[[ "$file" == "$name" ]] && continue
		shopt -s nocasematch
		if [[ "$file" == "$name" ]]; then
			echo "$path: Bazel reads this file only when it is called $name" >&2
			status=1
		fi
		shopt -u nocasematch
	done
done

if [[ $status -ne 0 ]]; then
	echo "Rename each in two steps, because macOS sees one name: git mv Build.bazel x && git mv x BUILD.bazel" >&2
fi
exit "$status"
