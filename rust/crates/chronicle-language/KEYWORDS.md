# SQL keyword baseline

`data/keywords.txt` contains the ANSI SQL (ISO/IEC 9075) **reserved-word** list, rather
than every contextual word that can appear in SQL grammar. The current baseline
is [ISO/IEC 9075-2:2023](https://www.iso.org/standard/76584.html), clause 5.2,
so these reserved words apply from SQL:2023. As of 25 November 2026, the
published base edition remains 2023; ISO has also published [Technical
Corrigendum 1 in 2026](https://webstore.iec.ch/en/publication/115544). Its
clause 5.2 correction concerns the definition of truncating whitespace and
does not change the reserved-word list.

The list is transcribed by [Modern SQL's SQL:2023 reserved words page](https://modern-sql.com/standard/2023/reserved-words),
not downloaded from the ISO standard text. ISO's text is copyrighted and is not
available to this updater. The online list reports 376 reserved words. Review
the source and diff against the applicable ISO edition and corrigenda before
accepting an update; the updater is a convenience for refreshing the source
list, not a conformance authority.

Refresh the newest edition listed by Modern SQL, from the repository root, with:

```sh
python3 rust/crates/chronicle-language/scripts/update_keywords.py
```

Check whether the checked-in source list is current without changing it (also from the repository root):

```sh
python3 rust/crates/chronicle-language/scripts/update_keywords.py --check
```

The updater discovers the newest SQL edition on Modern SQL's standards index,
fetches that edition's reserved-word page, validates the page heading and list
size, sorts/deduplicates the entries, then updates `data/keywords.txt`. A new
edition or a source-page change therefore produces a reviewable text diff.

`build.rs` reads that file and generates `for_all_keywords!` at compile time.
`src/keywords.rs` in this crate invokes the macro to define the `Keyword` enum and its
case-insensitive spelling lookup. This follows the useful data-file → generated
macro → enum pattern in [LakeSail's SQL parser build script](https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/build.rs),
which reads its [`data/keywords.txt`](https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/data/keywords.txt)
and emits macros used by [`token.rs`](https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/src/token.rs).
Chronicle keeps its baseline list ANSI-only; dialect additions such as
Snowflake's `QUALIFY` belong to the dialect definition, one module per dialect in `chronicle-dialects`.

**What the list is for** (decisions.md D82). `ansi` reserves only a small structural set of
words (`NAME_RESERVED` in `chronicle_dialects::ansi`'s `words` module); every dialect that does not extend `ansi` declares its own, with no built-in fallback. Using a word from this full SQL:2023
reserved list as an unquoted name is a habits lint, not a parse error.

LakeSail's 2025 parser article describes its `TreeParser` procedural macro and
per-keyword grammar types, not the keyword-enum generator. The implementation
pattern described above is verified from Sail's current `build.rs`,
`data/keywords.txt`, `src/lib.rs`, and `src/token.rs`.

## Non-reserved words

`data/non_reserved.txt` lists SQL **non-reserved** words (330): words a dialect may use as names
without quoting, most of which are contextual keywords. `build.rs` generates `keywords::NON_RESERVED`
from it and rejects a file that is unsorted, malformed, or overlaps `keywords.txt`. The lists are
data, not a default (D82): a spelling's class comes from the dialect's `Words`, through
`Words::keyword_class`, and ANSI's words are built from these lists.

**Provenance, and why it is a union.** ISO's text is not available here, so the list is seeded from
two public sources and has not been verified against ISO/IEC 9075-2:2023 clause 5.2:

- PostgreSQL documentation, [Appendix C, SQL Key Words](https://www.postgresql.org/docs/current/sql-keywords-appendix.html),
  column SQL:2023 = non-reserved (298 words; downloaded and parsed on 4 December 2026). PostgreSQL
  omits words for features it does not implement, such as the polymorphic table function words
  `DESCRIBE_*`, `START_*`, `FULFILL_*`.
- The `<non-reserved word>` production of the SQL:2016 foundation grammar in
  [JakeWheat/sql-overview](https://github.com/JakeWheat/sql-overview) (280 words). It lacks words
  added after 2016 and words from other parts of ISO 9075.

The file is their union (331 words) minus any word either source lists as reserved in SQL:2023.
Exactly one word was removed: `JSON`, non-reserved in 2016 and reserved in 2023, which is already in
`keywords.txt`. The same PostgreSQL table lists 409 words as reserved in SQL:2023, against our 376.
The 33 extra are `DATALINK`, `DL*`, `IMPORT` and `XML*`; they are probably reserved by other parts
of ISO 9075 (SQL/MED, SQL/XML) rather than part 2, but this has not been checked.

To refresh, repeat the extraction and review the diff; there is no updater script yet. Dialects do
not edit this file: they add, reserve or un-reserve words through the dialect ([design.md, dialect model](../chronicle/design.md#dialect-model)).
