# Reviewer A marks Reviewer B

Each B finding was checked against the code. Read-only.

| B | Verdict | Severity right? | Overlaps my A finding |
|---|---|---|---|
| B1 "however carelessly" overclaims; `node`/`expected` do not spend the budget | AGREE | Yes (doc). | A2 (same overclaim, other surface) |
| B2 one `HookMadeNoProgress` for two causes, help wrong for the budget | AGREE | Yes. A had it as a nit (A9). B's ruling point is better. | A9 (fourth bullet) |
| B3 core-grammar "no unchosen word" rests on `debug_assert` | PARTLY | Fine as a convention note. | A9 (second bullet) |
| B4 boxed `ParseError` has no pinned test | AGREE | Yes. | A4 |
| B5 15's "Deviation: none" and the boxing attribution | AGREE | Yes. | A6 |
| B6 Postgres ratchet guards one case, ids only | PARTLY | Nit, not a defect. | None |
| B7 `ParserApi::expected` doc says "records" | AGREE | Yes (nit). | None |
| B8 `leave_nesting_by` uses `saturating_sub` | AGREE | Understated. | A3 |
| B9 `AnyWord` reads "a word" for `bump_name` | AGREE | Yes (nit). | A9 (first bullet) |
| B10 benchmark "file is gone" test vacuous under Bazel | AGREE | Yes (nit). | A8 |

## Details

- **B1, AGREE.** `spend` is called from `at`, `at_end`, `at_bare_word`, `bump*`, `name_path`, `wrap`, `expect_number`. `node`, `node_self` and `expected` do not call it (`hook.rs`). So a loop made only of those calls is not stopped. My A2 is the extension twin: `ExtensionContext` has no budget at all. Taken together, "however carelessly" is false on both surfaces. B's wording fix is right. Spending in `expected` is cheap, but `expected` ends the hook when returned, so I would not bother.
- **B2, AGREE.** `spend` builds the same `hook_made_no_progress` error, and the help says "consume the words it was chosen by". That is wrong for a peeking loop. I put this under nits in A9. I now think B is right that it is a real error-design point (R9, the `rust-error-handling` lens): a caller matching the kind cannot tell the two causes apart. B correctly notes the Done-when names `HookMadeNoProgress` for the peeking hook, so a second variant needs a ruling. The cheap route (own help string for the budget case) needs none, though the pinned test fixes only the first cause's wording.
- **B3, PARTLY.** The facts are right: `Parser::bump` has `debug_assert!(false, ..)` and falls back to `Error` in release; `build_tree` maps `TreeKind::Word` to `Error`. I agree the design.md sentence should say which guard the core grammar has and which a hook has. The proposed split (`bump_symbol` and `bump_literal` that cannot take a word) is a good idea, but "10-line change" is optimistic: about 40 call sites would need classifying, and `bump_as` callers differ. I would call it optional and ruled by the user. R4 is not broken: a debug panic for our own grammar bug is allowed.
- **B4, AGREE (= A4).** I checked the profile. `rust/Cargo.toml` has `[profile.dev] opt-level = 1`, so B is right that Cargo cannot show the `opt-level = 0` problem. B adds a useful second test: a fixed small-stack thread at `MAX_DEPTH`. Both are worth doing; my `size_of` check is the cheaper of the two.
- **B5, AGREE (= A6).** B reads the same contradiction. A6 adds that `::` chains stay nested, which B did not list as a deviation. B ran 200,000 `::int` and `[1][2]` inputs and found only typed errors, consistent with my run.
- **B6, PARTLY.** Correct that the list holds one case and compares ids only. That is how the upstream ratchet works too, and the ticket asks only for this. I did not find the `var_os(..).is_some()` point in the code review; B is right that `=0` also rewrites. A one-line README note is fine. Not a defect of 08.
- **B7, AGREE.** `expected` is `Reported::new(self.parser.error(what))`, and `Parser::error` builds a value without recording. The doc is pre-existing but sits next to lines the diff rewrote. Nit.
- **B8, AGREE (= A3).** Same point. I rated it a refactor, because the `&mut usize` out-parameter and three pairing styles also matter, not only the `saturating_sub`. B's `debug_assert!(self.depth >= levels)` fix matches mine.
- **B9, AGREE.** `bump_name` accepts a quoted name, and the failure reads "expected a word". Same as my A9 first bullet.
- **B10, AGREE (= A8).** Same finding. B says "keep, no change needed" while I say drop the path check. The ticket's "nothing refers to it" makes my reading the closer one, but this is a nit either way.

## Verdicts on the five open questions where B and I differ

1. **Roadmap:** same.
2. **Views API removal:** same (accept, record as a deviation).
3. **"Chain" not in GLOSSARY:** same; both point to the parser README.
4. **`snowflake_poc` mentions:** differ slightly. B keeps both tests unchanged and reads "nothing refers to it" as "nothing reads it". I would trim the benchmark test to the id check, because the ticket's text is literal and the path check is vacuous under Bazel. Agree on `the_snowflake_poc_name_is_gone`.
5. **Boxing `ParseError`:** same (accept, add a pinned test, record in both Answers). B calls it "the wrong ticket"; I do not mind, since 16 could not go green without it.

## What B missed (that I found)

- **A1 (bug).** `ExtensionContext::bump_keyword` still takes any token as a `Keyword` and returns `()`. B's report checks `ExtensionContext::bump` only. Not in B's "Nothing found" list either.
- **A5.** No test runs `Dialect::builder(..).build()` and sees `DialectError::TooManyNodeKinds`. B says the variant has its `Display`, `From` and parity entries, which is true, but the Done-when names `build()`.
- **A7.** No 200,000-term set-operation chain in the invariants or CLI tests. B ran such inputs by hand, as I did, but did not list the missing test.

## What B found that I missed

- B1 (the `node`/`expected` budget gap), B2 as a ruling question, B3's design.md wording point, and B6's `var_os` note.
