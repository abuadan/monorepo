# M20-05 Source set and mapped spans

Type: task
Status: open
Blocked by: chronicle-m20-base/01 (01 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/01-rename-standard-to-ansi.md`)

## Goal

The base reads text through one source-set interface, never straight from disk, and any text produced from other text points back to the original (D38, D72). Binding a project (M22), migrations as one logical source (M27), dynamic SQL and SQL inside strings (M31) all build on this.

## Slice

`chronicle --check` reads files through the disk source set, and tests run the same check over an in-memory source set. A source produced by joining two files reports an error in the second file at that file's own path, line and column.

## Touches

- `chronicle-source`: a `SourceSet` interface (list sources, read one) with a disk implementation and an in-memory one; editor buffers over disk come with the language server (M30)
- `chronicle-source`: mapped spans: a produced source keeps, per piece, the original `FileId` and byte range it came from; mapping a half-open UTF-8 byte span back gives the original location, or the produced location where text was generated (a placeholder value)
- `chronicle-diagnostics`: rendering through the mapping, with the snippet from the original file
- `chronicle-cli`: `--check` and `--project` read through the source set

## Notes

- No git anywhere (D38): a commit is a plain string supplied by whoever produced a file.
- A span that crosses a piece boundary maps to the start of its first piece plus a note; it never panics (R4).

## Done when

Tests first (conventions.md).

- the CLI's existing tests pass unchanged through the disk source set
- the same checks run over an in-memory source set in a test, with no file system
- a source built from `a.sql` and `b.sql` reports a syntax error in `b.sql` at `b.sql`'s line and column, with `b.sql`'s snippet
- generated input checks that every mapped span lands inside its original file, on character boundaries

## Out of scope

- reading `chronicle.toml` or choosing files by folder rules (M21)
- migrations ordering and placeholders (M27)

## Docs

- design.md crate map (`chronicle-source` status), `chronicle-source` `//!` docs
