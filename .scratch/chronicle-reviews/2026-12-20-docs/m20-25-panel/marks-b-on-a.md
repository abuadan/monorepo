# B's marks on review A (M20-25)

Checked against the tree (tests.rs 4132-4201, ast/src/lower.rs, config.rs, unicode.rs) and my earlier review.

1. Continued-string test gap (minor): AGREE. The `UE` test (tests.rs 4156-4200) has no multi-part string and no `UESCAPE` after a continued string; only older `U&` tests cover `string_parts` joining. The ticket's "decodes / escape error at the escape" is met, so minor is right. Fix is sound.
2. No lowering test with a non-`U&` spelling (minor): AGREE. lower.rs tests (733-758) use only `U&"..."`; `unquoted` follows the shape but a spelling regression there would pass every test. Worth a `UE` lowering test. I did not look at lower.rs when reviewing, so this is a real miss of mine.
3. D91 "only the `U&` prefix is lexical" (minor): AGREE. Same as my finding 2 (decisions.md:68). A says it read only the diff; I read the full bullet and the stale phrase is there verbatim.
4. Over-long doc lines (nit): AGREE. Same as my 4 (unicode.rs:6, 133). A's extra line 104 is also long.
5. Lexer test config `U&` string as `Text` (nit): AGREE. Same as my 5 (lib.rs:1587).
6. `IdentifierContent` duplicating `StringContent` variants (nit/design): AGREE, keep it. A splitting type is what R14 asks ("a type that admits a state the code calls impossible is split"), and the ticket allowed either. Naming matches `StringContent`, which was my check.
7. `UnicodeEscapes` + `Escapes::DoubledOrBackslash` (nit): PARTLY. The mismatch is real: `closed_body_len` only knows doubled quotes while the lexer would take `\'` as an escaped quote. But it is not new to M20-25 (any `Hex`/`Bits` prefix with backslash escapes has the same gap) and the ticket does not ask for it. It is a fair "flag the unknown" point: the dialect declares an incoherent pair and nothing says so. Keep as a note or follow-up ticket, not a change here.
8. Duplicate declared spellings resolve to the first (nit): AGREE as stated, pre-existing, same as `string_head`. I did not find duplicate-prefix validation in config.rs. Skip.

## A's "checked out" claims

Confirmed: no spelling comparison left in parser/ast (my grep agrees); `CheckedContent::of` doc accurate; shape constructors are `pub(crate)` so a shape cannot carry `UnicodeEscapes` without the lexer. A ran full clippy and the whole workspace tests, which I did not; I ran a subset plus `cargo doc` and fmt.

## What A missed (from my review)

- My 1: `identifier_content` defaults to `Text` for a non-empty head that matches no declared prefix (silent default, "flag the unknown"). A reads this as correct ("returns `Text` when no declared prefix matches") and does not treat it as a fit issue. Still minor, unreachable today.
- My 3: glossary has no "content kind" / "declared prefix" entry although it is now the load-bearing term (conventions: GLOSSARY.md "for a new or changed term").
- My 7: ticket file `Status: open` vs roadmap "built; in review" (likely fine, matches M20-24 handling).

## Revisions to my own review

- Add A's findings 1, 2 and 7 (test breadth in parser and ast; the Escapes pairing) to my list. No change to my severities; none of mine is contradicted.
