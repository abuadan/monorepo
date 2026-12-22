# M20-05 Source set and mapped spans

Type: task
Status: resolved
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
- A span that crosses a piece boundary maps to the part of the span inside its first piece, plus a note; it never panics (R4).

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

## Answer

**Source set** (`chronicle-source`, `set.rs`). `SourceSet` has `list` (every path, sorted) and `read` (one text). `DiskSources` reads a file or a directory, `InMemorySources` holds texts given to it. Failures are `SourceSetError`. The set lists every file and does not know which are SQL (its crate-map row): the CLI's `sql_files` chooses. It can be shared between threads, so M21-01 can read and parse in parallel. `DiskSources` reads only its root and what is written below it: `chronicle.toml` is read through a set rooted at the folder that holds it, as that root joined with the name. `list` names it too, and the CLI's choice of `.sql` files leaves it out.

**Mapped spans** (`chronicle-source`, `mapped.rs`). `SourceMap::produce` registers a source made of `Piece`s, `Original` or `Generated`; the map copies the original text itself, so a piece cannot disagree with where it came from. A piece of a produced source is stored as the pieces that source was made of, cut to size, so `SourceMap::resolve` maps a span back in one look and never leaves the piece. Text that was generated keeps its place in the produced source it was generated for. An empty span between two pieces belongs to the original that ends there, because a missing token sits at the end of the last one (R8). A span past the end or inside a character is moved, never a panic.

**Rendering** (`chronicle-diagnostics`, `mapped.rs`). `render_mapped` and `render_mapped_short` show each label in its original file, the primary label's file first and others under `:::`. A cut label adds a note. A fix shows its resulting line only when every edit fits the source and one copy of an original file takes them all. For a file that was not produced, the output is that of `render` and `render_short`, except for a label that starts or ends inside a character: it is widened to the whole character, where `render` panics or `render_short` gives the column inside it.

**CLI.** `--check`, `--project` and `--compile` read through `DiskSources`; `--check` and `--project` render through the `SourceMap`.

**Deviations**

- A file over 4 GiB cannot enter a `SourceMap`, so `--check` and `--project` report it as unreadable, with the reason, instead of as a `chronicle::source::too_large` diagnostic. Not tested: it needs a 4 GiB file.
- One line of an existing unit test changed, `display_names_the_path_and_leaves_the_cause_to_the_caller` in `error.rs`: it builds its error from a `SourceSetError`, because `CliError::read_file` is gone. Its assertions are unchanged, and so are `tests/check_command.rs` and `tests/project_command.rs`.
- The Notes line on a span that crosses pieces was reworded by ruling (22 December 2026): the start of the first piece would point away from the error (R8).
- `chronicle-diagnostics` and `chronicle-cli` now depend on `chronicle-source` (approved the same day).
