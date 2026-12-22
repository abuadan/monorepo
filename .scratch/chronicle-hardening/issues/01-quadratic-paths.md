# Hardening-01 Time grows with the input, not its square

Type: task
Status: resolved
Blocked by: none

## Goal

Doubling the input roughly doubles the time of every command.

## Touches

- `error_owner` (`chronicle-ast/src/lower.rs`) walks every root token for each error. Reproduced with `--project`: 1,000 errors take 0.44 s, 4,000 take 4.82 s. One merged pass over the sorted errors and statements replaces it
- `chronicle-binder/src/suggest.rs` and `distance` (`chronicle-diagnostics/src/suggest.rs`) compare each unknown table with every known one. Reproduced: 1,000 misspelled names take 0.52 s, 2,000 take 2.14 s, 4,000 take 8.68 s, while `bind` itself takes 4 ms. Build the candidates once, skip by length, stop a comparison once it passes the allowed distance, and cap the suggestions
- `dispatch_keys_of` (`chronicle-parser/src/spec.rs`) is exponential in optional parts. Reproduced: 14 parts take 2.9 ms, 20 take 276 ms; it also runs while parsing (`alternatives` in `grammar/engine.rs`). M20-03 deletes the `Rule` interpreter this belongs to, so it is left to `chronicle-m20-base/03` unless a dialect can reach it before then

Reproduction: a file with N lines `CREATE TABLE tab<i> (a int);` followed by N lines `SELECT 1 FROM tbb<i>;`, N = 1,000, 2,000 and 4,000.

## Done when

Tests first (conventions.md).

- a scaling test over many errors, and one over many misspelled names, fails before the fix and shows about double the time (or work) for double the input after it
- which name is suggested, and which statement owns an error, are unchanged

## Out of scope

- constant-factor speed (28)

## Answer

Both live items were real and are fixed, each with a failing test first. A third quadratic path was found on the way and fixed too.

- **Error ownership.** `broken_statements` (`chronicle-ast/src/lower/ownership.rs`) replaces `error_owner`: it reads the tokens once, and not at all when there are no errors, then finds each error's statement by binary search. The rule of D78 is unchanged.
- **Suggestions.** `Spellings` (`chronicle-diagnostics/src/suggest.rs`) holds the known names sorted, and passes over every name with a start that is already too far away. The binder builds it at the first unknown table (`Tables`), and reads the catalog's list once instead of once per unknown name. `closest_match` stops a comparison early too. The allowed distance is unchanged (04 owns its mismatch with the documentation).
- **Not in the ticket: `render_suggestion`** (`chronicle-diagnostics/src/render.rs`) copied the whole source for every suggested fix, to show one line. Without this fix the ticket's own reproduction stayed quadratic. It now fixes only the lines the edits touch.

**Red run.** Each test counts work, not time; twice the input was four times the work: tokens read 750,500 then 3,001,000; characters compared 1,445,000 then 5,890,000; relations read 5,000 then 20,000; bytes built 110,100 then 440,200.

**Time**, `--project`, release build, best of 3 on a loaded machine:

| N | misspelled names, before | after | syntax errors, before | after |
|---|---|---|---|---|
| 1,000 | 0.548 s | 0.016 s | 0.338 s | 0.007 s |
| 2,000 | 2.327 s | 0.028 s | 1.339 s | 0.009 s |
| 4,000 | 9.421 s | 0.055 s | 5.337 s | 0.015 s |

**What is not linear.** The lookup is close to linear for names like these. For random 12-character names the total grows about 2.5 times per doubling. One table name in N schemas, misspelled N times, still has a cheap scan (0.31 s at N = 4,000, 17 s before), and D77's list of same-named tables makes the output itself quadratic there. Capping that list would change output and needs a decision.

**Same output.** 3,600 generated files, 2,400 through `--project` and 1,200 through `--check`, over the four built-in dialects, gave no difference between the old and new binaries.

**Deviations.** There is no cap on suggestions (an error has at most one) and no separate skip by length (stopping early covers it). `Catalog::candidates` is now called only for a catalog that does not list its tables; its documentation says that a listing catalog returns the same from both.

**`dispatch_keys_of`** is left to `chronicle-m20-base/03`: no dialect in the repository reaches it with optional parts. One outside it could, with `spec::opt`.

**Checks**, with 02 on top of `9c308f9`, every crate: `cargo test --locked` 824 passed, clippy, docs and formatting clean, `bazel test //rust/crates/...` 40 of 40 pass.
