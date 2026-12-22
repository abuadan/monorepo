# Hardening-04 The renderer never panics and points at the right column

Type: task
Status: open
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
