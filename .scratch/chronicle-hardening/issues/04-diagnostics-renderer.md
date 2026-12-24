# Hardening-04 The renderer never panics and points at the right column

Type: task
Status: resolved
Blocked by: none

## Goal

Any span over any source renders, and the caret stands under the text it names (R4, R8).

## Touches

- `underline` (`chronicle-diagnostics/src/render.rs`): a span inside a multi-byte character panics. Reproduced: a label at `1..2` over `日本`. Snap to character boundaries and slice with `get`
- reproduced: a span past the end of the source is moved to the end without notice. Decide between clamping and a typed error, and document it
- `position` counts bytes while `underline` counts characters, and wide characters misalign. One documented column rule, with `unicode-width` (needs approval)
- line indexing (`line_text`, `position`) repeats `chronicle_source::LineIndex`. Reuse it
- `let _ = writeln!` throughout. Implement `Display` and use `?`
- `distance` in `suggest.rs`: the docs allow two edits for words longer than four letters, the code allows one at five. Pick one and test the boundary
- `Diagnostic` does not require a primary label, and `Label` has no file, which blocks findings over several files (M21). The constructor requires the label; the label names its file

## Parts

1. The panic, the span past the end and the column rule
2. `Display`, `LineIndex` and the distance rule
3. The primary label and the label's file

## Done when

Tests first (conventions.md).

- every span over sources with multi-byte, wide and combining characters renders without a panic
- existing ASCII snapshots are unchanged

## Answer

**Part 1.** Real: a span inside a character panicked, and carets stood in the wrong column after wide characters and in a `\r\n`. Any span over any text now renders. A span past the end is clamped to the end, because a finding with a wrong span must still reach the reader; a span inside a character takes the whole character. The number in `line:column` counts UTF-8 bytes, as `LineCol` does; the caret counts terminal cells (`unicode-width`). Every control character is drawn as one space, not only a tab. The rule is in the module documentation of `render.rs`.

**Part 2.** The renderer writes through `Display` with `?`, and reads lines from `chronicle_source::LineIndex`. The distance rule was wrong in the documentation only: up to five characters allow one edit, longer words two, one character none. No suggestion changed.

**Part 3.** Built on 24 December 2026. `Diagnostic` holds a `primary` label, which its constructors take, and a list of `secondary` ones, so no finding lacks a place and none has two. `LabelRole` is gone: a label's place in the diagnostic says what it is. The renderer's fallbacks for a diagnostic without a label are gone too. No rendered output changed.

**Left for `chronicle-m22-binding/03`** ("defined twice", labels in two files), its first user: `Label` and `Edit` hold a `chronicle_source::Span`, which names its file. M21 does not need that: it checks one file at a time.

**Checks** of parts 1 and 2, with 05 on top of `2524c0d`: 887 Cargo tests, clippy, docs and formatting clean, 41 of 41 Bazel targets.

**Known limit.** Some terminals draw joined emoji wider than `unicode-width` counts them.
