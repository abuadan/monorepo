# M5-03 Generated core kind numbers

Type: task
Status: resolved
Blocked by: chronicle-m05-simplify/01

## Goal

Core `SyntaxKind` numbers are hand-written and the dialect boundary 1024 is defined twice (`PRIVATE_KIND_BASE`, `CORE_END`). Numbers need not be stable (no serialised tree), so derive them and define the boundary once before dialect hooks (M6-03) allocate private kinds.

## Slice

Adding a core kind is one line; no number is typed by hand.

## Touches

- `chronicle-syntax`
- `chronicle-dialect` private-kind allocation

## Done when

Tests first (conventions.md).

- a test asserts every core kind is below the single boundary constant and names round-trip
- hand-written numbers and the duplicate boundary constant are deleted

## Out of scope

- typed private kinds for hooks (M6-03)

## Docs

- design.md: answer to "how is a core kind's number decided"

## Answer

Core kinds are declared once by name in the `core_kinds!` list in `chronicle-syntax`; a private `#[repr(u16)] enum` supplies the numbers, so a kind's number is its position and adding one is one line. `SyntaxKind::CORE_END` is now the length of that list, the single definition of the boundary. `chronicle-dialect` depends on `chronicle-syntax` (no cycle: it depends only on `rowan`) and allocates private kinds from `SyntaxKind::CORE_END`; `PRIVATE_KIND_BASE`, the literal `1024` and the parser's drift test are deleted. No name-lookup functions were added: `Debug` reads the generated name table directly, callers name any kind with `Parse::kind_name` (which also names dialect kinds), and the round-trip test checks `Debug` output. Private kinds now start at 88 instead of 1024; tests use `CORE_END`, never a literal.

Tests first: `every_core_kind_is_below_the_boundary_and_its_name_round_trips` failed to compile before the change. After: `cargo test --locked` over the 12 Chronicle crates, 268 tests in 28 binaries pass (one test added, the drift test removed); `cargo clippy --locked --all-targets ... -- -D warnings` is clean; `bazel test //rust/crates/...` passes (see below).
