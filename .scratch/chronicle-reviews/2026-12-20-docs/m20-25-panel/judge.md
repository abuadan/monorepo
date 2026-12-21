# Judge's ruling: M20-25 (Unicode escapes as a declared content kind)

## What I ran

- `cargo test --locked --workspace --exclude chronicle-benchmark`: 553 passed, 0 failed.
- `cargo clippy --locked --all-targets --workspace --exclude chronicle-benchmark -- -D warnings`: clean. The only warnings are unrelated manifest warnings.
- `cargo doc --locked --no-deps -p chronicle-lexer -p chronicle-parser -p chronicle-ast`: clean.
- I also built a probe crate in the scratchpad, outside the repo (`/private/tmp/claude-501/s/259155431502/scratchpad/probe`). It has path dependencies on the working tree, parses and lowers with a `UE`/`U&`-as-`Text` dialect like the new test's, and also tries a `UnicodeEscapes` prefix declared with `DoubledOrBackslash`. Results are below.
- I did not run Bazel. No targets or files were added, so no `BUILD.bazel` change is needed. I could not see whether a red test run came first ("Tests first").

All four "Done when" items hold. There are no spelling comparisons left in `chronicle-parser` or `chronicle-ast`. The only `eq_ignore_ascii_case` hits are keyword matches in `input.rs:70` and `parser.rs:322`. Both reviewers missed one real defect (J1).

## Rulings on the reviewers' findings

| # | Finding (who) | Ruling | Severity |
|---|---|---|---|
| 1 | D91 "only the `U&` prefix is lexical" contradicts the new sentence in the same bullet (A3, B2) | **UPHELD** | **must-fix** |
| 2 | Over-long doc lines in `unicode.rs` (A4, B4) | **UPHELD**, but only lines 6 and 133 | should-fix |
| 3 | No lowering test with a non-`U&` spelling (A2) | **UPHELD**, raised, and A's proposed assertion is **wrong** (see J1) | must-fix, as part of J1 |
| 4 | No continued-string `UE` test (A1) | **UPHELD**, lowered | optional |
| 5 | `lexical_config_tests` declares string `U&` as `Text` and identifier `U&` as `UnicodeEscapes` (A5, B5) | **UPHELD** | optional |
| 6 | `identifier_content` defaults an unmatched head to `Text` (B1) | **DISMISSED** as a defect | optional at most |
| 7 | Glossary needs a "Content kind" entry (B3) | **DISMISSED** as required | optional |
| 8 | `UnicodeEscapes` with `Escapes::DoubledOrBackslash` (A7) | **UPHELD**, raised, but predates this change | should-fix as a recorded follow-up, not in this change |
| 9 | `IdentifierContent` duplicates two `StringContent` variants (A6) | **Keep as written** | none |
| 10 | Kind gate only in `unicode_rest` (B6) | Observation, correct | none |
| 11 | Duplicate declared spellings resolve to the first one (A8) | **DISMISSED**: existed before, same as `string_head` | none |
| 12 | Ticket still says `Status: open` (B7) | **DISMISSED**: matches the M20-24 precedent (the status changes when it is archived at commit) | none |

### Reasons

**1. D91 contradiction: must-fix.** `decisions.md:68` now says "A prefix's meaning is its declared content, with no exception … `U&` is an ordinary prefix". Two sentences later it says "only the `U&` prefix is lexical". decisions.md is "every standing decision, stated as it is true now", and the change's whole purpose is to remove this exception, so the decision record must not keep it. Fix: "Settled with M20-22: `UESCAPE` is grammar; the parser checks a Unicode literal's escapes …", dropping "and only the `U&` prefix is lexical". B's point about mixing history with the rule ("Settled with M20-22") is fair under D44, but it is optional: the bullet already cites tickets this way.

**2. Doc line length: should-fix.** The new lines `unicode.rs:6` (about 170 characters) and `unicode.rs:133` were joined by hand and never rewrapped. rustfmt does not wrap comments. A's "line 104" is a pre-existing context line, not part of this change.

**3/J1. See J1 below.** A was right that nothing tests lowering with a non-`U&` spelling. But A proposed asserting that `U&"x"` declared `Text` "lowers to its raw quoted text", and that output is the bug. B accepted it ("worth a `UE` lowering test") without checking. The test must assert the correct value.

**4. Continued-string test: optional.** A's claim that "the ticket's slice … names continued strings" is false: the Slice names `UE'\0061'`, `UE'\00zz'` and `U&` not declared. The new path in `unicode_rest` is spelling-agnostic, and `string_parts` is unchanged and covered by the existing `U&` tests. A `UE'a'\n'\00zz'` case is cheap and welcome, but nothing requires it.

**5. Mixed `U&` in `lexical_config_tests`: optional.** It is harmless, since those tests check extent, but it contradicts what the change teaches. Declare the string `U&` as `UnicodeEscapes` unless a test there depends on `Text`. The `Text` at about line 1282 predates this change and may stay.

**6. `identifier_content` → `Text`: dismissed as a defect.** I checked `Quoted::of` (lib.rs about 478) and `scanner.rs:393`: a non-empty head reaches `Quoting::Identifier` only when it is a declared identifier prefix. So the non-matching, non-empty case cannot happen. An empty head is not a guess either: `IdentifierContent::Text` is documented as "Characters, as in an unprefixed quoted identifier", so `Text` is what an unprefixed name is. The Fallback "say so rather than default" is about gaps in what the dialect declares, not internal invariants. A `head.is_empty()` branch would document the invariant more plainly, so it is optional. A was also right that B's analogy to `string_head` is weaker than it looks: there `Text` for an undeclared head is the charset-introducer case, by design.

**7. Glossary: optional.** The conventions say "GLOSSARY.md for a new or changed term", and the ticket says "GLOSSARY.md if a term changes". "Content kind" already existed from M20-24 and was not redefined. Its scope widened to identifier prefixes, and the change did update the one entry that uses it ("Token shape"). `IdentifierContent` is a type, and it is listed in LEXING.md's Types table, which is where types go. A separate entry would help, because D91 now leans on "declared content", but no rule requires it. A ruled this correctly.

**8. `UnicodeEscapes` with `DoubledOrBackslash`: real, existed before, record it.** My probe settles it beyond either review. With a `UE` prefix declared `UnicodeEscapes` with `DoubledOrBackslash`:

- `SELECT UE'a\'b' UESCAPE '!'` and `SELECT UE'it\'s!0061' UESCAPE '!'` parse with **no error**.
- `UnicodeLiteral::decode` takes the `'` in `\'` for the first quote of a doubled pair, so it swallows the next character: `it\'s!0061` decodes to `it\'a`, and the `s` is lost. If the swallowed character were the escape character, a bad escape would go unreported.

The value is wrong with no error, and an error can be hidden. Neither reviewer showed the effect. It is not new to M20-25: since M20-24, `U&` could be declared `Text` with `DoubledOrBackslash`, and the old spelling check would then decode it the same way. B's reason is wrong, though: `Hex` and `Bits` do not have "the same gap". `check_content` reads parts through `string_parts`, which follows the shape's escapes, so there is no extent mismatch there. No built-in dialect is affected. Record it as a ticket, or as a row in the roadmap's known-gaps table ("only the roadmap and tickets say what is open"). The likely fix is to fail the dialect's build for the incoherent pair, as word-prefix conflicts already do, or to make `decode` follow the shape's escapes.

**9. `IdentifierContent` as its own enum: keep.** A shared `PrefixContent` would let an identifier be `Hex` or `Bits`, a state the code would have to call impossible (R14: such a type "is split, not guarded"). The ticket allowed either. Both reviewers agree, and so do I.

## J1: missed by both reviewers. A `Text`-declared identifier prefix lowers to a wrong name (must-fix)

This change adds a public, documented state: `IdentifierPrefix::new("U&", IdentifierContent::Text)`, "Characters, as in an unprefixed quoted identifier". The new parser test uses exactly that dialect. But `chronicle-ast/src/lower.rs::unquoted` (about line 666) handles it in only two ways:

- `unquote_identifier(text)`, which fails because the text starts with the prefix, not a quote;
- `UnicodeLiteral::identifier`, which correctly returns `None` for `Text`.

The function then returns `None`, and the name is lowered as **unquoted with its raw text**. The probe, in the new test's dialect, gives:

```
SELECT a FROM U&"x"   →  Ident { value: "U&\"x\"", quote: Unquoted, .. }
SELECT a FROM "x"     →  Ident { value: "x", quote: Delimited(DoubleQuote), .. }
SELECT a FROM UE"d\0061t" → Ident { value: "dat", quote: Delimited(DoubleQuote), .. }   (correct)
```

A quoted-identifier token became an unquoted name whose value includes the prefix and the quotes. That contradicts the `IdentifierContent::Text` doc, and it contradicts the new D91 sentence "a prefix's meaning is its declared content, with no exception" ("Claims match the code"). It is also a silent pass-through to a later stage, which the Fallbacks rule out. Strictly, the gap already existed for any non-`U&` identifier prefix. But this change is what makes `Text` a declared meaning and what adds a test dialect that reaches it, so it belongs here.

Fix: in `unquoted`, read the token's shape first. For `Shape::QuotedIdentifier(name)` with `content() == Text`, unquote the text after `name.prefix(text)` and use `name.quote()`. For `UnicodeEscapes`, keep the current path. Alternatively, give the lexer an unquote function that takes the shape. Test first, in `lower.rs`:

- in the `UE` dialect, `U&"x"` lowers to `x` with `Delimited(DoubleQuote)`;
- `UE"d\0061t"` lowers to `dat` (this covers A2).

While there, update the `unquoted` doc comment, which still says "A `U&".."` name is decoded …". It should say "a name whose prefix declared `UnicodeEscapes`".

## Other small notes (optional)

- `name.rs` EBNF still reads `unicode_literal = U&-string-or-name …`. Something like `unicode-escapes-literal` would match the new reading, though the prose above it already explains it.

## The reviewers

**Reviewer A** (correctness, tests) did the stronger review. A ran the whole workspace with clippy, checked each "Done when" item with a mutation argument ("reverting to the spelling check would fail …"), found the lowering test gap and the escapes pairing, and argued the type split correctly from R14. A missed that the lowering gap hides a real bug, and recommended asserting the buggy output. A misquoted the ticket (continued strings are not in the Slice) and counted a pre-existing line (104) as new. A's marks of B were fair and well reasoned (the `string_head` analogy, the glossary call).

**Reviewer B** (design, conventions, docs) checked the docs carefully against the code, ran `cargo doc` (which A did not), and found the D91 contradiction independently. B did not open `lower.rs`, which is where the real defect is, and admitted it. B's own finding 1 overstated a fallback concern about an unreachable path. B's marks of A were mostly fair, but B accepted A's wrong lowering assertion without checking it, and dismissed the escapes pairing with a wrong reason (the `Hex`/`Bits` analogy).

Neither reviewer ran a probe of behaviour outside the test suite, and that is how both J1 and the size of finding 8 were missed. Their agreement on "no important findings" was wrong.

## Verdict

**Ready after the named fixes.** In order:

1. **(must-fix)** J1: lower a `Text`-declared prefixed identifier as a delimited name with its body. Write the failing test first: `U&"x"` lowers to `x` (`Delimited`) and `UE"d\0061t"` lowers to `dat`, in the `UE` dialect. Fix the `unquoted` doc comment at the same time.
2. **(must-fix)** D91, `decisions.md:68`: drop "and only the `U&` prefix is lexical".
3. **(should-fix)** Rewrap `chronicle-parser/src/unicode.rs:6` and `:133`.
4. **(should-fix, follow-up)** Record the `UnicodeEscapes` + `DoubledOrBackslash` gap (wrong decoded value with no error, and an error that can be hidden) as a ticket or a roadmap known-gap row. Do not fix it in this change.
5. **(optional)** Declare the string `U&` as `UnicodeEscapes` in `lexical_config_tests` (`lib.rs` about 1587).
6. **(optional)** Add a continued `UE` string test with the bad escape in the second part.
7. **(optional)** Add a glossary entry for "Content kind", and split `identifier_content` on `head.is_empty()` so the invariant reads plainly.
