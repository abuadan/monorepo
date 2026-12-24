# Doc review: surrogate pairs (Hardening-16, part 3)

Change review of the uncommitted change on `4151d66`: decisions.md (D91), GLOSSARY.md ("Content kind"), roadmap.md, `chronicle-lexer/LEXING.md`, the hardening spec and the Hardening-16 ticket.

## Findings

1. **Stale reference.** Fixed in the same change.
   - The hardening spec, "Rulings still needed": "surrogate pairs in `U&` strings, which D91 calls an error (16)".
   - decisions.md, D91, "Declared choices": the pair is a declared choice.

## Checked, nothing found

- D91, LEXING.md, the glossary and the two declarations (`ansi`, `postgres`) agree.
- The "Known gaps" row about surrogate pairs is gone. Archived tickets (M20-22, M20-26) keep the old ruling as history.
