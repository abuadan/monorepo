# M20-16 Harden the hook API: end of input, no hangs, no silent kinds, nesting depth

Type: task
Status: open
Blocked by: none (10 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`)

## Goal

Every guarantee design.md claims for hooks holds against a hook written carelessly (D90; design.md, "The parser engine"). Found by the review panel on 14 December 2026:

- **A hook can hang the parser.** `bump` does nothing at end of input (`ParserApi::bump` in `chronicle-parser/src/hook.rs`, which forwards to `Parser::bump` in `chronicle-parser/src/parser.rs`), and `ParserApi` has no `at_end` and `Terminal` no end-of-input variant, so an ordinary "skip to `)`" loop spins forever. Progress is checked only after the hook returns, so hook.rs's "a broken hook cannot stall the parse" overclaims.
- **`node::<H>()` silently returns `SyntaxKind::Error`** for a type that is not registered (`ParserApi::node` in `hook.rs`).
- **Hooks skip nesting accounting**, so once 11 adds recursive places (`p.expr()` inside an expression hook) a hook can recurse past `MAX_DEPTH` and overflow the stack.
- **Kind numbering saturates** instead of failing the build when kinds run out.
- **A word's kind is guessed** (D91). `Input::syntax_kind` gives a word `Keyword` or `Identifier` from the dialect's reserved list, plain `bump()` keeps that guess (44 calls outside tests), and the grammar overrides it only where it calls `bump_name` or `bump_keyword`. `FoundToken::describe` reports the guess.

## Slice

A test hook whose loop is `while !p.at(")") { p.bump()?; }` on unclosed input ends with an `Expectation` error at the end of input, instead of hanging.

## Touches

- `ParserApi`: `at_end()`; `bump` at end of input fails with a `Reported` (an `Expectation` at the zero-width end span, R8), so the `?` ends the loop; `bump` and the other consuming calls become `#[must_use]` results where they can fail
- a no-progress budget: after a bounded number of `ParserApi` calls at the same position, every call fails with `HookMadeNoProgress`, so a loop that never consumes ends too
- `node::<H>()` for an unregistered type: an error the build or the call reports, never a silent `Error` kind (prefer making it impossible: the hook's own kind is passed in, `p.node_self()`, and other hooks' kinds are reached only through registered types)
- `wrap` counts nesting depth against `MAX_DEPTH`, with the same typed error as the core grammar
- kind allocation fails the build with a typed `DialectError` when kinds run out (R4)
- **no guessed word kinds** (D91):
  - `Input::syntax_kind` loses its word arm; the input answers language facts only (`is_reserved_as_name`, `keyword_class`);
  - every word is consumed with `bump_keyword()` or `bump_name()`;
  - `bump()` on a word fails the way the other hook misuse above fails, never with a silent kind;
  - convert the plain `bump()` calls that consume words;
  - `FoundToken::describe` reads the dialect's word data directly

## Notes

- Blocked by 10 so the code is changed once, after the hook API has moved into the parser.

## Done when

Tests first (conventions.md).

- the slice's hook ends with an error at the end of input; a hook that loops calling `at` without consuming ends with `HookMadeNoProgress`; both within a time bound in the test
- `node::<Other>()` for an unregistered `Other` is an error, tested by kind
- a self-recursive test hook on deeply nested input gives the nesting error, not an overflow
- a dialect with more hook kinds than fit fails `build()` with its error variant
- `bump()` on a word is an error, tested by kind, and no word reaches the tree without the grammar choosing `Keyword` or `Identifier`; tree snapshots change only where the old guess was wrong, each listed in the Answer
- design.md's guarantees paragraph claims only what these tests show

## Out of scope

- new places for hooks (11)

## Docs

- design.md "The parser engine" (the guarantees); `hook.rs` module docs
- `chronicle-lexer/LEXING.md` "Where the code is today" (remove the keyword-or-name line); `chronicle-parser/README.md` (the pipeline line: `Input` no longer classifies words)

## Comments

- 18 December 2026: D91 now says only the grammar decides a word's tree kind. The "no guessed word kinds" work is added here, because it belongs with "no silent kinds".
