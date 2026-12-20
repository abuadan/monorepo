# Outcome (18 December 2026)

Proposals A, B and C, and the two judgements, are **superseded**. The question was reframed first. D91 defines a common lexical set and requires every other lexical choice to be declared by the dialect. With that in place, the answer is:

- `@stage` is one token, built by the **lexer** from a shape the dialect declares (a word prefix: `@` directly followed by a word). The lexer knows the shape, never the form.
- What the token means, and its tree kind, is **grammar**, decided at a grammar position. So two forms with the same prefix in different positions do not collide. This was B's main insight.
- An undeclared character is an error token. `TokenKind::Punctuation` and `TokenKind::Custom` are deleted.

Recorded in D91 (decisions.md). Work: `.scratch/chronicle-archive/chronicle-m20-base/issues/22-common-lexical-set.md` and `23-token-shapes-in-the-lexer.md`.
