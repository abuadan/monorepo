# Doc review, 20 December 2026: M20-24 and the archiving of 22 and 23

Scope: the uncommitted diff against `HEAD`:

- `decisions.md` (D91, the new bullet "A token carries its shape");
- `GLOSSARY.md` ("Token shape");
- `roadmap.md` (the M20 state and three known-gap rows);
- `chronicle-lexer/LEXING.md` (prefixed literals and the Types table);
- `.scratch/chronicle-m20-base/spec.md`;
- tickets 24 and 25 (new);
- `.scratch/chronicle-m23-types/spec.md` (Notes);
- the moves of 22 and 23 to the archive, and `outcome.md`.

Checked against D90, D91, conventions.md "Fallbacks", design.md's crate map, and the code in `chronicle-lexer` and `chronicle-parser`.

No decision contradicts another decision. Ticket 25 lists the D91 edit it needs. Every link to the archived 22 and 23 resolves.

## Findings, most serious first

### 1. "Token shape" now names two different things

**Check:** doc against decision; one term, one meaning (GLOSSARY).

- `GLOSSARY.md:73`: "**Token shape**: A lexical pattern a dialect declares and the lexer runs, named for its behaviour: a word prefix ... A token also carries the shape the lexer matched as data beside its kind (`Token::shape`): which number form, which string prefix ..., which quoting, which parameter style."
- `decisions.md:71` (D91, *Token shapes, not token forms*): "The lexer runs token shapes a dialect declares. A shape is named for its behaviour, such as a word prefix".
- `decisions.md:72` (D91, *A token carries its shape*): "The shape of a token (which number form, which string prefix ..., which quoting, which parameter style) is typed data".
- Code: `chronicle-lexer/src/shape.rs` has `Shape::Plain` and `NumberShape::Decimal`. These come from the common lexical set, not from a dialect's declaration.

The first sense is a pattern a dialect declares. The second is what any token matched, including common-set forms nobody declares (`Plain`, `Decimal`). One entry's opening sentence ("a dialect declares") is false for the second sense.

**Proposed fix:** make the second sense the definition and the first a kind of it.

- GLOSSARY: "**Token shape**: the form the lexer matched for a token, carried as data beside its kind (`Token::shape`): which number form, string prefix (with its declared content kind and escape rule), quoting or parameter style. Some shapes are in the common lexical set; the rest a dialect declares, such as a word prefix (`@stage`). A shape says what a token is, never what it means."
- D91's first bullet: "The lexer runs the token shapes in the common set and those a dialect declares".

### 2. A known-gap row points at the wrong row

**Check:** stale reference.

- `roadmap.md:148`: "... Postgres and Snowflake accept `BLOB` ... | M20 (the row below: a dialect cannot remove an ANSI form) |"
- The row directly below is the size-argument row (`roadmap.md:149`). The "cannot remove an ANSI form" row is three rows further down (`roadmap.md:151`).

**Proposed fix:** name it instead of pointing at it: "M20 (with 'A dialect cannot remove an ANSI expression form')". Or move the `BLOB` row directly above that row.

### 3. The Types table says `Parse::shape` re-reads text, beside the sentence that only the lexer reads it

**Check:** doc against decision (wording).

- `LEXING.md:101`, in the `Shape` row: "A token's shape is read only by the lexer; everyone else asks it (D91)".
- `LEXING.md:104`, in the `Parse::shape` row: "the one place outside the lexer that re-reads a token's text".
- `decisions.md:72`: "A token's shape is read only by the lexer; everyone else asks it."

The code agrees with D91: `Parse::shape` runs the public `Lexer` over the token, and has no reading of its own. The judge ruled the same way. Row 104's wording, though, says a place outside the lexer reads the text.

**Proposed fix:** in row 104, write "asks the lexer to re-lex the token with the dialect it was parsed with: the one place outside the lexer that recomputes a shape".

### 4. design.md's crate map leaves out the shape

**Check:** claims match the code (an omission).

- `design.md:30`, `chronicle-lexer` Owns: "scanner, `Token`, `TokenKind`, lexical errors, `LexicalConfig`, the common lexical set (D91)".
- Code: the new public module `chronicle-lexer/src/shape.rs` (`Shape` and its parts), stored on `Token`. Prefixes now declare a content kind and an escape rule (`StringPrefix`, `StringContent`, `IdentifierPrefix`).

**Proposed fix:** add "`Shape` (the form each token matched, D91)" to the lexer's Owns. Optionally add `Parse::shape` to the `chronicle-parser` row (`design.md:35`).

### 5. LEXING.md's parameter styles leave out `?2` (this predates the change)

**Check:** claims match the code.

- `LEXING.md:65`: "parameter styles: `?`, `$1`, `:name`".
- `chronicle-lexer/src/config.rs:334`: "`?` and `?2`". The new `ParameterStyle::QuestionNumber` (`shape.rs:161`) names it.

**Proposed fix:** "parameter styles: `?` and `?2`, `$1`, `:name`".

## Checked, no finding

- **Fallbacks:**
  - *Separation:* one reading of a number, `number_scan`; one scan of a string, `StringScan`.
  - *Handed a dialect:* the lexer names no prefix. The `BLOB` leak is recorded as a known gap.
  - *Declared or common:* `E` is declared by Postgres. A prefix's content and escape rule have no default.
  - *Flag the unknown:* `Parse::shape` returns `Option`.
- **One purpose per document:**
  - decoding string values is open work, in M23's Notes;
  - the `U&` follow-up is ticket 25, in the M20 spec;
  - no decision is recorded outside decisions.md.
- **The M20 order note in spec.md** matches `Blocked by` in 24 (archived 23) and 25 (24).

## Outcome

20 December 2026: the user accepted all five fixes, and they are applied as proposed.
