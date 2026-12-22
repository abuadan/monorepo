//! Choosing the "did you mean" table and writing it the way the dialect would.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use chronicle_ast::{Ident, Loc, ObjectName, Quote};
use chronicle_catalog::{Name, ObjectKey, Qualifier, RelationInfo};
use chronicle_diagnostics::Spellings;
use chronicle_language::{NameRules, QuotedName, Words};
use chronicle_lexer::IdentifierQuote;
use chronicle_source::{FileId, Span};

/// What writing a name the way a dialect reads it back needs: its name rules (folding, name parts,
/// quoting) and its words (whether a bare word is reserved). Never the dialect itself (D21).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Writing<'a> {
    pub(crate) names: &'a NameRules,
    pub(crate) words: &'a Words,
}

/// How far from the looked-up key a candidate may be. Tiers are tried in order and the first one
/// with a close match wins, so a nearer tier beats any closer-spelled name in a farther one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tier {
    /// Catalog and schema agree with the looked-up key: only the table name differs.
    SameSchema,
    /// Only the catalog agrees.
    SameCatalog,
    /// Any candidate.
    Anywhere,
}

impl Tier {
    const ORDER: [Tier; 3] = [Tier::SameSchema, Tier::SameCatalog, Tier::Anywhere];

    fn admits(self, wanted: &ObjectKey, candidate: &ObjectKey) -> bool {
        let (wanted, candidate) = (levels(wanted), levels(candidate));
        let catalog = agree(wanted.catalog, candidate.catalog);
        match self {
            Tier::SameSchema => catalog && agree(wanted.schema, candidate.schema),
            Tier::SameCatalog => catalog,
            Tier::Anywhere => true,
        }
    }

    /// How many trailing levels (name, then schema, then catalog) are compared as text: no more
    /// than the tier looks at and no more than the reference wrote, so `ordrs` is compared with
    /// `orders` and not with `analytics.orders`.
    fn depth(self, written: usize) -> usize {
        let own = match self {
            Tier::SameSchema => 1,
            Tier::SameCatalog => 2,
            Tier::Anywhere => 3,
        };
        own.min(written).max(1)
    }
}

struct Levels<'a> {
    catalog: &'a Qualifier,
    schema: &'a Qualifier,
    name: &'a Name,
}

fn levels(key: &ObjectKey) -> Levels<'_> {
    let ObjectKey::Relation {
        catalog,
        schema,
        name,
    } = key;
    Levels {
        catalog,
        schema,
        name,
    }
}

/// A level agrees if the two are equal or either is decided by the session.
fn agree(a: &Qualifier, b: &Qualifier) -> bool {
    match (a, b) {
        (Qualifier::Named(a), Qualifier::Named(b)) => a == b,
        (Qualifier::SessionDefault, Qualifier::SessionDefault)
        | (Qualifier::SessionDefault, Qualifier::Named(_))
        | (Qualifier::Named(_), Qualifier::SessionDefault) => true,
    }
}

fn text(key: &ObjectKey, depth: usize) -> String {
    let Levels {
        catalog,
        schema,
        name,
    } = levels(key);
    let all = [named(catalog), named(schema), Some(name.as_str())];
    let from = all.len() - depth.min(all.len());
    all[from..]
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<_>>()
        .join(".")
}

fn named(level: &Qualifier) -> Option<&str> {
    match level {
        Qualifier::Named(name) => Some(name.as_str()),
        Qualifier::SessionDefault => None,
    }
}

/// The tables a name can be looked up among, one per key, in the order ties are broken in. Built
/// once and asked for every unknown table, so that each costs less than reading every table.
pub(crate) struct Tables<'c> {
    infos: Vec<&'c RelationInfo>,
    /// The names alone, then with their schema, then with their catalog (see [`text`]). Each is
    /// built when a tier first compares that many levels.
    by_depth: [OnceCell<Spellings>; 3],
}

impl<'c> Tables<'c> {
    /// `infos` without the later definitions of a key already seen.
    pub(crate) fn new(infos: impl IntoIterator<Item = &'c RelationInfo>) -> Self {
        let mut seen: BTreeSet<&ObjectKey> = BTreeSet::new();
        Tables {
            infos: infos
                .into_iter()
                .filter(|info| seen.insert(info.key()))
                .collect(),
            by_depth: Default::default(),
        }
    }

    fn spelled(&self, depth: usize) -> &Spellings {
        let index = depth.clamp(1, self.by_depth.len()) - 1;
        self.by_depth[index]
            .get_or_init(|| self.infos.iter().map(|i| text(i.key(), depth)).collect())
    }

    /// The table closest to `wanted` among those `usable` takes. [`Tier`]s are tried in order. In
    /// a tier, a table whose name is the wanted one up to ASCII case (it differs only in schema,
    /// catalog or quoting) comes first, in table order; otherwise the closest spelling wins, and
    /// ties go to the earlier table. A nearer tier beats a farther one either way.
    /// `written` is how many name parts the reference wrote.
    fn closest(
        &self,
        wanted: &ObjectKey,
        written: usize,
        usable: impl Fn(&RelationInfo) -> bool,
    ) -> Option<&'c RelationInfo> {
        let wanted_name = levels(wanted).name.as_str();
        Tier::ORDER.into_iter().find_map(|tier| {
            let admitted = |info: &RelationInfo| tier.admits(wanted, info.key()) && usable(info);
            let same_name = self.named(wanted_name).find(|info| {
                info.key() != wanted
                    && levels(info.key())
                        .name
                        .as_str()
                        .eq_ignore_ascii_case(wanted_name)
                    && admitted(info)
            });
            same_name.or_else(|| {
                let depth = tier.depth(written);
                let accept =
                    |index: usize| self.infos.get(index).is_some_and(|info| admitted(info));
                let index = self.spelled(depth).closest(&text(wanted, depth), accept)?;
                self.infos.get(index).copied()
            })
        })
    }

    /// The tables named `name` up to case, in table order.
    fn named(&self, name: &str) -> impl Iterator<Item = &'c RelationInfo> {
        let positions = self.spelled(1).same(name).iter();
        positions.filter_map(|&index| self.infos.get(index).copied())
    }
}

/// What is said about the table `wanted` was probably meant to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Similar {
    /// Nothing is close enough.
    Nothing,
    /// The table, written the way the dialect would.
    Written(String),
    /// The table is close, but no spelling in the dialect reads back as its name; it is shown as
    /// stored.
    CannotBeWritten(String),
}

/// The table closest to `wanted` among `tables`. A table with a written form that keys back to it
/// is suggested in that form; one that no spelling in the dialect can name is reported as such (and
/// not suggested); one that is unreachable for another reason is passed over.
pub(crate) fn suggest(
    wanted: &ObjectKey,
    tables: &Tables<'_>,
    written: usize,
    writing: Writing<'_>,
) -> Similar {
    let similar = |info: &RelationInfo| match written_form(info, written, writing) {
        Some(form) => Similar::Written(form),
        None if !can_be_written(info.key(), writing) => {
            Similar::CannotBeWritten(text(info.key(), 3))
        }
        None => Similar::Nothing,
    };
    tables
        .closest(wanted, written, |info| similar(info) != Similar::Nothing)
        .map_or(Similar::Nothing, similar)
}

/// The same-named tables found by [`same_named`].
pub(crate) struct SameNamed {
    /// Each written as a suggestion would be.
    pub(crate) written: Vec<String>,
    /// The ones no spelling in the dialect can name, as stored.
    pub(crate) cannot_be_written: Vec<String>,
}

/// The tables in `tables` named like `wanted` (the name level is equal, whatever the schema or
/// catalog), in table order.
pub(crate) fn same_named(
    wanted: &ObjectKey,
    tables: &Tables<'_>,
    writing: Writing<'_>,
) -> SameNamed {
    let wanted_name = levels(wanted).name;
    let mut found = SameNamed {
        written: Vec::new(),
        cannot_be_written: Vec::new(),
    };
    for info in tables.named(wanted_name.as_str()) {
        let key = info.key();
        if levels(key).name != wanted_name || key == wanted {
            continue;
        }
        // The shortest form that keys back: a reference with more levels than the key still
        // lists it.
        match written_form(info, 1, writing) {
            Some(form) => found.written.push(form),
            None if !can_be_written(key, writing) => found.cannot_be_written.push(text(key, 3)),
            None => {}
        }
    }
    found
}

/// Whether every named level of `key` has a spelling in the dialect that reads as that one part.
fn can_be_written(key: &ObjectKey, writing: Writing<'_>) -> bool {
    let Levels {
        catalog,
        schema,
        name,
    } = levels(key);
    [named(catalog), named(schema), Some(name.as_str())]
        .into_iter()
        .flatten()
        .all(|level| render_part(&part(level, level, writing), writing).is_some())
}

/// How `info` would be written so that it keys back, under `dialect`, to exactly its own key: as
/// many levels as the reference wrote, then more until it does. A level the session decides is
/// never written, so a table that no written form reaches has none. Each part is written as the
/// definition spelled it, quoted only when it must be (it is not a plain identifier that folds
/// to the key's text, or it is a reserved word).
fn written_form(info: &RelationInfo, written: usize, writing: Writing<'_>) -> Option<String> {
    let key = info.key();
    let Levels {
        catalog,
        schema,
        name,
    } = levels(key);
    let definition = &info.written().parts;
    let spelled = |from_end: usize, level: Option<&str>| -> Option<Ident> {
        let key_text = level?;
        let ident = definition
            .len()
            .checked_sub(from_end)
            .and_then(|index| definition.get(index));
        Some(part(
            ident.map_or(key_text, |ident| ident.value.as_str()),
            key_text,
            writing,
        ))
    };
    let parts = [
        spelled(3, named(catalog)),
        spelled(2, named(schema)),
        spelled(1, Some(name.as_str())),
    ];
    let most = usize::from(writing.names.name_parts()).min(parts.len());
    for count in written.clamp(1, 3)..=most {
        let Some(tail) = parts.get(parts.len() - count..) else {
            continue;
        };
        let Some(idents) = tail.iter().cloned().collect::<Option<Vec<Ident>>>() else {
            // A session-decided level is in the way, and every longer form includes it.
            return None;
        };
        let Some(candidate) = object_name(idents, writing) else {
            continue;
        };
        if ObjectKey::relation(&candidate, writing.names).as_ref() == Ok(key) {
            return Some(candidate.written);
        }
    }
    None
}

fn no_loc() -> Loc {
    Loc(Span {
        file: FileId(0),
        range: <_>::default(),
    })
}

/// `spelling` bare if it is a plain, non-reserved identifier that the dialect folds to
/// `key_text`; otherwise `key_text` quoted, which always keys back to itself.
fn part(spelling: &str, key_text: &str, writing: Writing<'_>) -> Ident {
    let bare = is_plain(spelling)
        && !writing.words.is_reserved_as_name(spelling)
        && Name::fold(&ident(spelling, Quote::Unquoted), writing.names.fold()).as_str() == key_text;
    if bare {
        ident(spelling, Quote::Unquoted)
    } else {
        ident(key_text, Quote::Delimited(writing_quote(writing)))
    }
}

fn ident(value: &str, quote: Quote) -> Ident {
    Ident {
        value: value.to_owned(),
        quote,
        loc: no_loc(),
    }
}

/// The quote the dialect writes a name part with: its first identifier quote that reads the
/// quoted text as one part, else its first quote of any kind.
fn writing_quote(writing: Writing<'_>) -> IdentifierQuote {
    let quotes = writing.names.identifier_quotes();
    quotes
        .iter()
        .copied()
        .find(|quote| writing.names.quoted_name(*quote) == QuotedName::OnePart)
        .or_else(|| quotes.first().copied())
        .unwrap_or(IdentifierQuote::DoubleQuote)
}

/// A part of a key written as the dialect would read back to that part: bare when it is a plain,
/// non-reserved identifier that folds to itself, otherwise quoted.
pub(crate) fn written_part(key_text: &str, writing: Writing<'_>) -> String {
    render_part(&part(key_text, key_text, writing), writing).unwrap_or_else(|| key_text.to_owned())
}

/// `part` as source text. `None` when its quote reads the text as a dotted path and the text has a
/// dot, so no spelling in that quote means this one part.
fn render_part(part: &Ident, writing: Writing<'_>) -> Option<String> {
    match part.quote {
        Quote::Unquoted => Some(part.value.clone()),
        Quote::Delimited(quote) => {
            let one_part = writing.names.quoted_name(quote) == QuotedName::OnePart;
            (one_part || !part.value.contains('.')).then(|| quote.quote(&part.value))
        }
    }
}

/// The name made of `parts`, with `written` the parts as the dialect writes them. `None` when a
/// part has no written form (see [`render_part`]).
fn object_name(parts: Vec<Ident>, writing: Writing<'_>) -> Option<ObjectName> {
    let texts: Option<Vec<String>> = parts
        .iter()
        .map(|part| render_part(part, writing))
        .collect();
    Some(ObjectName {
        written: texts?.join("."),
        parts,
        loc: no_loc(),
    })
}

fn is_plain(part: &str) -> bool {
    let mut chars = part.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_authoring::Dialect;

    /// The parts of `dialect` the binder writes names with.
    fn w(dialect: &Dialect) -> Writing<'_> {
        Writing {
            names: dialect.name_rules(),
            words: dialect.words(),
        }
    }

    fn level(text: &str) -> Qualifier {
        if text.is_empty() {
            Qualifier::SessionDefault
        } else {
            Qualifier::Named(Name::new(text))
        }
    }

    /// `catalog.schema.name`, with an empty level standing for the session's.
    fn key(catalog: &str, schema: &str, name: &str) -> ObjectKey {
        ObjectKey::Relation {
            catalog: level(catalog),
            schema: level(schema),
            name: Name::new(name),
        }
    }

    /// A relation whose definition wrote every named level, unquoted, spelled as its key.
    fn info(catalog: &str, schema: &str, name: &str) -> RelationInfo {
        let parts = [catalog, schema, name]
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(|part| ident(part, Quote::Unquoted))
            .collect();
        RelationInfo::new(
            key(catalog, schema, name),
            object_name(parts, w(&chronicle_dialects::ansi::dialect()))
                .expect("unquoted parts have a written form"),
            Span {
                file: FileId(0),
                range: <_>::default(),
            },
        )
    }

    /// A relation with `key`, for tests that do not look at how it is written.
    fn info_of(key: &ObjectKey) -> RelationInfo {
        let named = info("", "", levels(key).name.as_str());
        RelationInfo::new(key.clone(), named.written().clone(), named.defined_at())
    }

    fn best<'a>(
        wanted: &ObjectKey,
        candidates: &'a [ObjectKey],
        written: usize,
    ) -> Option<&'a ObjectKey> {
        let infos: Vec<RelationInfo> = candidates.iter().map(info_of).collect();
        let found = Tables::new(&infos).closest(wanted, written, |_| true)?;
        candidates.iter().find(|key| *key == found.key())
    }

    #[test]
    fn the_same_schema_beats_a_closer_name_elsewhere() {
        let candidates = [key("", "other", "orders_x"), key("", "s", "orders")];
        let wanted = key("", "s", "orders_");
        // `orders_x` is one edit away, `orders` one too; the schema decides.
        assert_eq!(best(&wanted, &candidates, 2), candidates.get(1));
        let candidates = [key("", "other", "orders_"), key("", "s", "ordars")];
        let wanted = key("", "s", "orders");
        assert_eq!(best(&wanted, &candidates, 2), candidates.get(1));
    }

    #[test]
    fn the_same_catalog_beats_another_catalog() {
        let candidates = [key("db1", "s", "orders"), key("db2", "t", "orders")];
        let wanted = key("db2", "s", "ordrs");
        assert_eq!(best(&wanted, &candidates, 3), candidates.get(1));
        assert_eq!(best(&wanted, &candidates[..1], 3), candidates.first());
    }

    #[test]
    fn a_session_level_agrees_with_anything() {
        let candidates = [key("db1", "s", "orders")];
        assert_eq!(
            best(&key("", "s", "ordrs"), &candidates, 2),
            candidates.first()
        );
        assert_eq!(
            best(&key("db2", "", "ordrs"), &candidates, 3),
            None,
            "db2.ordrs is not close to db1.s.orders"
        );
    }

    #[test]
    fn nothing_close_is_no_match() {
        let candidates = [key("", "s", "customers")];
        assert_eq!(best(&key("", "s", "ordrs"), &candidates, 1), None);
        assert_eq!(best(&key("", "s", "ordrs"), &[], 1), None);
    }

    #[test]
    fn ties_break_by_candidate_order() {
        let candidates = [key("", "s", "lmita"), key("", "s", "lmitb")];
        assert_eq!(
            best(&key("", "s", "lmit"), &candidates, 1),
            candidates.first()
        );
        let reversed = [candidates[1].clone(), candidates[0].clone()];
        assert_eq!(best(&key("", "s", "lmit"), &reversed, 1), reversed.first());
    }

    #[test]
    fn an_exact_name_beats_a_closer_spelling_in_the_same_tier() {
        let wanted = key("", "public", "orders");
        // Up to ASCII case.
        let candidates = [key("", "public", "ordars"), key("", "public", "Orders")];
        assert_eq!(best(&wanted, &candidates, 1), candidates.get(1));
        // Another schema, when the reference's own has nothing close.
        let candidates = [
            key("", "public", "customers"),
            key("", "analytics", "orders"),
        ];
        assert_eq!(best(&wanted, &candidates, 1), candidates.get(1));
        // A nearer tier still wins over an exact name in a farther one.
        let candidates = [key("", "analytics", "orders"), key("", "public", "ordars")];
        assert_eq!(best(&wanted, &candidates, 1), candidates.get(1));
    }

    fn form(candidate: &RelationInfo, written: usize, dialect: Writing<'_>) -> Option<String> {
        written_form(candidate, written, dialect)
    }

    #[test]
    fn levels_are_written_as_the_reference_wrote_them_plus_any_needed_to_key_back() {
        let postgres = chronicle_dialects::postgres::dialect();
        let same = info("", "public", "orders");
        let other = info("", "analytics", "orders");
        assert_eq!(form(&same, 1, w(&postgres)).as_deref(), Some("orders"));
        assert_eq!(
            form(&same, 2, w(&postgres)).as_deref(),
            Some("public.orders")
        );
        assert_eq!(
            form(&other, 1, w(&postgres)).as_deref(),
            Some("analytics.orders")
        );
        let catalogued = info("db", "analytics", "orders");
        // `analytics.orders` would key to the session's catalog, not to `db`.
        for written in [1, 2, 3] {
            assert_eq!(
                form(&catalogued, written, w(&postgres)).as_deref(),
                Some("db.analytics.orders")
            );
        }
    }

    #[test]
    fn a_table_no_written_form_reaches_is_not_suggested() {
        // Under postgres an unqualified name means `public`, and a session-decided schema cannot
        // be written: no spelling keys to (session, session, orders).
        let postgres = chronicle_dialects::postgres::dialect();
        assert_eq!(form(&info("", "", "orders"), 1, w(&postgres)), None);
        assert_eq!(form(&info("", "", "orders"), 2, w(&postgres)), None);
        let session = info("", "", "ORDERS");
        // A dialect without a default schema keys the bare name to it, but a reference that wrote
        // a schema starts from two levels and a session-decided one cannot be written.
        let ansi = chronicle_dialects::ansi::dialect();
        assert_eq!(form(&session, 1, w(&ansi)).as_deref(), Some("ORDERS"));
        assert_eq!(form(&session, 2, w(&ansi)), None);
        let wanted = key("", "s", "ordrs");
        let tables = Tables::new([&session]);
        assert_eq!(suggest(&wanted, &tables, 2, w(&ansi)), Similar::Nothing);
    }

    #[test]
    fn a_reserved_word_is_quoted_even_when_it_is_plain() {
        let postgres = chronicle_dialects::postgres::dialect();
        assert!(postgres.words().is_reserved_as_name("order"));
        assert_eq!(
            form(&info("", "public", "order"), 1, w(&postgres)).as_deref(),
            Some("\"order\"")
        );
    }

    #[test]
    fn a_part_is_bare_only_if_the_dialect_folds_it_back() {
        let postgres = chronicle_dialects::postgres::dialect();
        let bare = |spelling: &str, key_text: &str, dialect: Writing<'_>| {
            part(spelling, key_text, dialect).quote == Quote::Unquoted
        };
        assert!(bare("orders", "orders", w(&postgres)));
        assert!(bare("Orders", "orders", w(&postgres)));
        assert!(!bare("Orders", "Orders", w(&postgres)));
        assert!(!bare("my orders", "my orders", w(&postgres)));
        assert!(!bare("1st", "1st", w(&postgres)));
        let ansi = chronicle_dialects::ansi::dialect();
        assert!(bare("orders", "ORDERS", w(&ansi)));
        assert!(!bare("orders", "orders", w(&ansi)));
        // Quoting doubles an inner quote.
        let quoted = part("a\"b", "a\"b", w(&postgres));
        assert_eq!(
            object_name(vec![quoted], w(&postgres)).map(|name| name.written),
            Some("\"a\"\"b\"".to_owned())
        );
    }

    #[test]
    fn a_name_is_quoted_with_the_first_quote_that_reads_as_one_part() {
        let dialect = Dialect::builder(
            "bq",
            chronicle_authoring::LexicalConfig {
                identifier_quotes: vec![IdentifierQuote::Backtick, IdentifierQuote::DoubleQuote],
                ..chronicle_dialects::ansi::dialect().lexical().clone()
            },
        )
        .extends(&chronicle_dialects::ansi::dialect())
        .quoted_path(IdentifierQuote::Backtick)
        .build()
        .unwrap();
        assert_eq!(written_part("a.b", w(&dialect)), "\"a.b\"");
        let only_paths = Dialect::builder(
            "paths",
            chronicle_authoring::LexicalConfig {
                identifier_quotes: vec![IdentifierQuote::Backtick],
                ..chronicle_dialects::ansi::dialect().lexical().clone()
            },
        )
        .extends(&chronicle_dialects::ansi::dialect())
        .quoted_path(IdentifierQuote::Backtick)
        .build()
        .unwrap();
        // A dotted part cannot be written as one part in a path-only dialect.
        let dotted = part("a.b", "a.b", w(&only_paths));
        assert_eq!(render_part(&dotted, w(&only_paths)), None);
        assert_eq!(written_part("A B", w(&only_paths)), "`A B`");
    }

    #[test]
    fn the_dialects_first_identifier_quote_is_used() {
        let backtick = Dialect::builder(
            "ticks",
            chronicle_authoring::LexicalConfig {
                identifier_quotes: vec![IdentifierQuote::Backtick],
                ..chronicle_dialects::ansi::dialect().lexical().clone()
            },
        )
        .extends(&chronicle_dialects::ansi::dialect())
        .build()
        .unwrap();
        let quoted = object_name(
            vec![ident("a`b", Quote::Delimited(IdentifierQuote::Backtick))],
            w(&backtick),
        );
        assert_eq!(quoted.map(|name| name.written), Some("`a``b`".to_owned()));
    }
}
