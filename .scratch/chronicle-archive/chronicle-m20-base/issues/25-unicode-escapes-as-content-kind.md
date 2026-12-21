# M20-25 Unicode escapes are a declared content kind

Type: task
Status: resolved
Blocked by: none (24 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/24-token-shape-data.md`)

## Goal

No prefix is found by its spelling. After 24, a string prefix declares its content kind (`Text`, `Hex`, `Bits`) and the parser checks `Hex` and `Bits` by that kind, never by the prefix's spelling. `U&` is the one prefix left that the parser finds by spelling: `unicode_rest` in `chronicle-parser/src/unicode.rs` compares the shape's prefix to `"U&"`. A dialect that spelled it otherwise, or declared `U&` with another meaning, would get the wrong reading, and the identifier prefix (`IdentifierPrefix`) declares no content at all.

After this ticket, Unicode escapes are a declared content kind, so `U&` is an ordinary declared prefix whose content says "Unicode escapes", and the parser keys on the kind. D91 and LEXING.md can then say, with no exception, that a prefix's meaning is its declared content.

## Slice

A test dialect declares `UE'..'` with `StringContent::UnicodeEscapes` and `UE".."` as an identifier prefix with the same content; `SELECT UE'\0061'` decodes, `SELECT UE'\00zz'` gives the escape error at the escape, and `U&'\0061'` in that dialect is not read as Unicode escapes where it is not declared so.

## Touches

- **Lexer** (`config.rs`): `StringContent::UnicodeEscapes`; `IdentifierPrefix` gains a content (a content kind for names, or a shared `PrefixContent`), with no default, so every dialect that declares `U&"x"` states it.
- **Built-in dialects:** `ansi` and Postgres declare `U&` with `UnicodeEscapes` for strings and for identifiers.
- **Parser** (`unicode.rs`, `grammar/name.rs`): `unicode_rest` and `check_content` read the shape's content kind, never the prefix spelling; `UESCAPE` stays grammar. `CheckedContent` gains no variant unless the parser checks the escapes by it.
- **Shape:** `QuotedIdentifierShape` carries the content like `StringShape`.
- **Docs:** D91's sentence about `U&`; LEXING.md ("`U&` escapes are grammar, which finds the prefix by its spelling" goes); GLOSSARY.md if a term changes.

## Done when

Tests first (conventions.md).

- every built-in dialect: each declared string and identifier prefix states its content kind
- a dialect that spells the Unicode prefix `UE` decodes `UE'\0061'` and reports a bad escape at the escape (R8); `U&` in a dialect that does not declare it as `UnicodeEscapes` is not decoded
- `grep` finds no comparison of a prefix's spelling in `chronicle-parser` or `chronicle-ast`
- the existing `U&` tests, fixtures, conformance harness and corpus accepted-lists are unchanged

## Out of scope

- decoding string values (owned by the ticket that first lowers string literals, see M23's notes)
