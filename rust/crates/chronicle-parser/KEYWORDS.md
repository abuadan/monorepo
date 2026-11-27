# SQL keyword baseline

`data/keywords.txt` contains the SQL standard **reserved-word** list, rather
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

Refresh the newest edition listed by Modern SQL with:

```sh
python3 crates/chronicle-parser/scripts/update_keywords.py
```

Check whether the checked-in source list is current without changing it:

```sh
python3 crates/chronicle-parser/scripts/update_keywords.py --check
```

The updater discovers the newest SQL edition on Modern SQL's standards index,
fetches that edition's reserved-word page, validates the page heading and list
size, sorts/deduplicates the entries, then updates `data/keywords.txt`. A new
edition or a source-page change therefore produces a reviewable text diff.

`build.rs` reads that file and generates `for_all_keywords!` at compile time.
`src/keywords.rs` invokes the macro to define the `Keyword` enum and its
case-insensitive spelling lookup. This follows the useful data-file → generated
macro → enum pattern in [LakeSail's SQL parser build script](https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/build.rs),
which reads its [`data/keywords.txt`](https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/data/keywords.txt)
and emits macros used by [`token.rs`](https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/src/token.rs).
Chronicle keeps its baseline list standards-only; dialect additions such as
Snowflake's `QUALIFY` stay in parser dialect configuration.

LakeSail's 2025 parser article describes its `TreeParser` procedural macro and
per-keyword grammar types, not the keyword-enum generator. The implementation
pattern described above is verified from Sail's current `build.rs`,
`data/keywords.txt`, `src/lib.rs`, and `src/token.rs`.
