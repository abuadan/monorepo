# Doc review: a validated `LexicalConfig` (Hardening-16, part 2)

Change review of the uncommitted change on `0432b6b`: decisions.md (D91), design.md (crate map), roadmap.md, `chronicle-lexer/LEXING.md` and the Hardening-16 ticket.

## Findings

1. **A decision recorded outside decisions.md** (one purpose per document). Fixed: the user approved the sentence on 24 December 2026, and D91 has it.
   - LEXING.md, "Declared by the dialect": "A dialect that quotes names with `[ ]` declares no symbol that starts with `[`: `[` would have two readings, so the dialect's build fails".
   - decisions.md, D91, "Declared choices": stated the refusals of a string prefix and of an undeclared symbol, and said nothing about brackets.
   - Fix: one sentence in D91, "Declared choices": "A dialect that quotes names with `[ ]` declares no symbol that starts with `[`, since `[` would have two readings: declaring both is an error when the dialect is built (Hardening-16)."

## Checked, nothing found

- D91's sentence on `UnicodeEscapes` with backslash escapes, LEXING.md and `StringPrefix::new` agree: the prefix cannot be created.
- `LexicalConfig::check` and `StringPrefixConflict` are named in no current document. Dated reviews and the part 2 answer keep them as history.
- The "Known gaps" row about `[` is gone, and nothing else describes the lexer's guess.
