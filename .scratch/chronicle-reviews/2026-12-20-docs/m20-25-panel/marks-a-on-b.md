# Marks: reviewer A on reviewer B

I checked each finding of B against the code and docs.

1. **PARTLY.** `scanner.rs:453-461`: `identifier_content` defaults a non-matching head to `Text`.
   - B is right that nothing enforces the "joined only where declared" invariant, so a future change could read an undeclared prefix as `Text`. I raised the same function as my nit 8, from the duplicate-spelling side.
   - B's analogy is weaker than it looks. In `string_head` (scanner.rs:440-451), `Text` for an undeclared head is intended: that text is a character-set introducer, and the doc says so. Nothing is guessed there. For identifiers there is no introducer analogue, so the default is only ever the empty-head case.
   - Splitting on `head.is_empty()` and stating the invariant is a reasonable hardening, and it fits the Fallbacks' "don't default" rule. But it is not a defect in this change, so I keep it at minor-to-nit, not minor.
2. **AGREE.** `decisions.md:68`: "only the `U&` prefix is lexical" now contradicts the new sentence in the same bullet. This is my finding 3. I confirmed it in the diff. B adds a fair point that history ("Settled with M20-22") and the current rule are now interleaved, which fits the "Rewrite, don't patch" rule (D44).
3. **PARTLY.** `GLOSSARY.md`: no "Content kind" entry.
   - I confirmed that `grep -i 'content kind'` finds it only inside the "Token shape" entry at line 74. That entry was updated in this change to cover identifier prefixes, so the term is not unrecorded or stale.
   - Whether it needs its own entry is a judgment call, and B says so. The ticket says "GLOSSARY.md if a term changes", and no term was introduced here: "content kind" already existed from M20-24. I would not require it. A new entry is optional polish.
4. **AGREE.** `unicode.rs:6` and `:133-134`: over-long doc lines. This is my nit 4. I confirmed it with `awk 'length>100'`. Rustfmt does not wrap comments, so `cargo fmt --check` stays silent.
5. **AGREE.** `lib.rs:1587`: string `U&` is declared `Text` while the identifier `U&` is `UnicodeEscapes`. This is my nit 5. B's note about the pre-existing `Text` declaration near line 1282 is correct: it is in the `parts("U&'a' -- c\n'b'")` helper, which only tests continuation extent, so it may legitimately stay `Text`.
6. **AGREE, no change needed.** The kind gate sits in `unicode_rest` alone, and `unicode_escapes` gets `None` from the `UnicodeLiteral` constructors. I confirmed it in `name.rs` and `unicode.rs:247-263`. B and I reached the same conclusion about the no-prefix case.
7. **PARTLY.** The ticket still says `Status: open`. I confirmed it with `sed`. B notes it matches the M20-24 precedent, where the ticket was moved on commit. Nothing is wrong with the code, so I treat this as an observation, not a finding.

## What B missed (from my review)

- No continued-string test with a non-`U&` spelling (my finding 1). B calls the test covering, but it covers strings and names only without continuation.
- No lowering test for a non-`U&` spelling in `chronicle-ast/src/lower.rs` (my finding 2). B did not look at `lower.rs`, although the task named it.
- A dialect can declare `UnicodeEscapes` with `Escapes::DoubledOrBackslash`, while `decode` assumes doubled quotes (my nit 7).
- My review also covered the type-design question (`IdentifierContent` against a shared type), which B only touched as "naming is consistent". I argued the split is right by R14.

## What B's work makes me revise

- B ran `cargo doc` and I did not. Its clean result supports the doc links in the new comments. I ran clippy over the whole workspace and B did not, so together the verification is complete.
- B's point about D91 mixing history and rule (its 2) strengthens my finding 3. I would raise it from minor-and-nit to a clear minor.
- Nothing in B's review contradicts my findings, and neither of us found an important issue.
