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

**What the list is for** (decisions.md D82). It is vocabulary: the words Rust code can name as a
`Keyword`. It is no dialect's word list. `ansi` declares every one of them as a reserved keyword,
but blocks only a small structural set as bare names (`NAME_RESERVED` in `chronicle_dialects::ansi`'s
`words` module); every dialect that does not extend `ansi` declares its own, with no built-in fallback. Using a word from this full SQL:2023
reserved list as an unquoted name is a habits lint, not a parse error.

LakeSail's 2025 parser article describes its `TreeParser` procedural macro and
per-keyword grammar types, not the keyword-enum generator. The implementation
pattern described above is verified from Sail's current `build.rs`,
`data/keywords.txt`, `src/lib.rs`, and `src/token.rs`.

## Non-reserved words

The **non-reserved** words of SQL:2023 are keywords only where the grammar expects them, and names
elsewhere. They are `ansi`'s own data, not vocabulary, so they are not in this crate: the 257 words
are `NON_RESERVED` in `chronicle-dialects/src/ansi/non_reserved.rs`, and `ansi`'s `words` module
declares them. A few words the standard does not have, which `ansi`'s forms need (`LIMIT`, `IF`,
`RENAME`, ...), are in `OUTSIDE_THE_STANDARD` beside them, each with its form. A hook of `ansi`
that names a word in neither list does not compile.

**Provenance.** The list is the `<non-reserved word>` production of ISO's published grammar of
ISO/IEC 9075-2:2023, `ISO_IEC_9075-2(E)_Foundation.bnf.txt`, on
[ISO's standards maintenance portal](https://standards.iso.org/iso-iec/9075/-2/ed-6/en/), read on
22 December 2026. The `<reserved word>` production there is the same 376 words as
`data/keywords.txt`. An earlier list also held 73 words SQL:2023 does not have; they are recorded in
`.scratch/chronicle-m20-base/research-q2-sql-clause-5.md` (5.4).

To refresh, extract the production again and review the diff; there is no updater script. Other
dialects do not edit the list: they add, reserve or un-reserve words through the dialect
([design.md, dialect model](../chronicle/design.md#dialect-model)).
