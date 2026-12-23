#!/usr/bin/env bash
# Counts the signs of tech debt that a pattern can find, in the shipped code of Chronicle's crates.
#
#   signals.sh [COMMIT]         one count per sign, at COMMIT (default: the files as they are)
#   signals.sh --sites SIGN     where a sign stands now, as file:line: text
#
# Shipped code is crates/*/src without test files and without what follows `#[cfg(test)] mod x {`.
# Comments are not counted, except for the signs that are comments. A count is a place to look, not a
# finding.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

sites=""
commit=""
if [[ "${1:-}" == "--sites" ]]; then
	sites="${2:?which sign?}"
elif [[ -n "${1:-}" ]]; then
	commit="$(git rev-parse --verify "$1^{commit}")"
fi

# Every shipped line as "file<TAB>text".
lines() {
	if [[ -n "$commit" ]]; then
		git grep -h --full-name --break --heading -e '' "$commit" -- 'rust/crates/*/src/*.rs' |
			awk -v commit="$commit:" 'index($0, commit) == 1 { file = substr($0, length(commit) + 1); next } { print file "\t" $0 }'
	else
		git ls-files -co --exclude-standard 'rust/crates/*/src/*.rs' | while IFS= read -r file; do
			if [[ -f "$file" ]]; then awk -v file="$file" '{ print file "\t" $0 }' "$file"; fi
		done
	fi
}

lines | awk -v sites="$sites" '
  function sign(name, pattern) { names[++n] = name; patterns[name] = pattern }
  function hit(name) {
    count[name]++
    if (sites == name) print file ":" line ": " text
  }
  BEGIN {
    sign("invented-value", "unwrap_or_default\\(|unwrap_or\\(|unwrap_or_else\\(\\|\\|")
    sign("saturating", "saturating_|wrapping_|::MAX\\)")
    sign("lost-error", "\\.ok\\(\\)|let _ =|map_err\\(\\|_\\||if let Ok\\(")
    sign("debug-only-check", "debug_assert")
    sign("hidden-panic", "unreachable!|panic!\\(|todo!|unimplemented!")
    # A message has a space in it. `expect("(")` of the parser and of lowering has none.
    sign("expect", "\\.expect\\(\"[^\"]* |\\.unwrap\\(\\)")
    sign("allow", "#!?\\[allow\\(|clippy::expect_used,|clippy::unwrap_used,")
    sign("value-with-flag", "-> (Option<|Result<)?\\(.*(bool|Option<[A-Za-z]*Error[A-Za-z]*>)\\)")
    sign("bool-argument", "^ *(pub(\\([a-z]+\\))? )?(const )?fn .*: bool[,)]")
    sign("text-compare", "to_(ascii_)?uppercase\\(\\)|to_(ascii_)?lowercase\\(\\)|eq_ignore_ascii_case")
    sign("string-in-error-or-type", "^ *(pub )?[a-z_]+: String,")
    sign("glob-export", "^ *pub use .*::\\*;")
    sign("clone", "\\.clone\\(\\)")
    sign("scaffold", "SCAFFOLD")
    sign("todo", "TODO|FIXME|HACK|XXX")
    sign("file-over-800-lines", "")
    sign("function-over-80-lines", "")
    for (i = 1; i <= n; i++) known[names[i]] = 1
    if (sites != "" && !(sites in known)) { print "no such sign: " sites > "/dev/stderr"; exit_code = 2; exit 2 }
  }
  function end_file() {
    if (file != "" && line > 800) { text = line " lines"; hit("file-over-800-lines") }
  }
  {
    tab = index($0, "\t"); path = substr($0, 1, tab - 1); text = substr($0, tab + 1)
    if (path != file) {
      end_file(); file = path; line = 0; in_tests = 0; pending = 0; fn_start = 0
      skip = (path ~ /(\/|_)tests?(\.rs|\/)/ || path ~ /\/test_[a-z_]+\.rs$/)
    }
    if (skip || in_tests) { if (skip) line = 0; next }
    line++
    if (pending && text ~ /^ *(pub )?mod [a-z_]+ \{/) { in_tests = 1; next }
    pending = (text ~ /^#\[cfg\(test\)\]/)
    # rustfmt closes a function at the indent it opened at.
    if (text ~ /^ *(pub(\([a-z]+\))? )?(const )?fn / && text !~ /[;}]$/) {
      match(text, /^ */); fn_indent = RLENGTH; fn_start = line; fn_text = text
    } else if (fn_start && text ~ /^ *\}$/) {
      match(text, /^ */)
      if (RLENGTH == fn_indent) {
        if (line - fn_start > 80) { t = line; line = fn_start; text = (t - fn_start) " lines: " fn_text; hit("function-over-80-lines"); line = t; text = "}" }
        fn_start = 0
      }
    }
    comment = (text ~ /^ *\/\//)
    for (i = 1; i <= n; i++) {
      name = names[i]
      if (patterns[name] == "") continue
      if (comment != (name == "scaffold" || name == "todo") && comment) continue
      if (text ~ patterns[name]) hit(name)
    }
  }
  END {
    if (exit_code) exit exit_code
    end_file()
    if (sites == "") for (i = 1; i <= n; i++) printf "%-26s %d\n", names[i], count[names[i]]
  }
'
