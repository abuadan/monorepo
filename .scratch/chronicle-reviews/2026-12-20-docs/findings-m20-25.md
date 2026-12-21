# Doc review: M20-25 (Unicode escapes are a declared content kind)

Scope: the uncommitted diff against `HEAD` (517f316): `decisions.md` (D91 *Declared choices*, *A token carries its shape*), `LEXING.md`, `GLOSSARY.md` (Shape), `design.md` (`chronicle-parser` row), `roadmap.md` (M20 state), and the archiving of M20-24 (`spec.md`, the ticket's status). Each was checked against `conventions.md`, the open tickets, M23's spec and the code.

## Found and fixed during the review

1. **Claims match the code.** `chronicle-parser/src/error.rs:96` said "`Text` takes any character, so only these can be wrong", but with M20-25 the `UnicodeEscapes` content can also be wrong: it is checked in `unicode.rs` with its `UESCAPE` clause. The doc comment now says that, and `CheckedContent::of` says it returns `None` for Unicode escapes too. M20-25 says "`CheckedContent` gains no variant unless the parser checks the escapes by it", so no variant was added.

## Checked, nothing failed

- Decision against decision: D91's new sentence ("a prefix's meaning is its declared content, with no exception") agrees with *A token carries its shape* (M20-24) and with "only the `U&` prefix is lexical; `UESCAPE` is grammar".
- Docs against D91: `LEXING.md:63` no longer says the parser finds `U&` by its spelling. `LEXING.md:105`, `design.md` and `GLOSSARY.md` now say the parser reads the content kind from the shape.
- Fallbacks: no stage reads a prefix's spelling (*declared or common*). A grep of `chronicle-parser` and `chronicle-ast` finds `eq_ignore_ascii_case` only on keywords and symbols.
- Stale references: `.scratch/chronicle-m23-types/spec.md:29` names `U&` escapes as a value to decode later, which is still true. `research-q2-sql-clause-5.md` is a dated research record, so it was left as it is.
