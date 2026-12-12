//! Choosing the "did you mean" table and writing it the way the dialect would.

use chronicle_ast::{Ident, Loc, ObjectName};
use chronicle_catalog::{Name, ObjectKey, Qualifier, RelationInfo};
use chronicle_diagnostics::closest_match;
use chronicle_dialect::{Dialect, IdentifierQuote};
use chronicle_source::{FileId, Span};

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

/// The index of the candidate closest to `wanted`. [`Tier`]s are tried in order. In a tier, a
/// candidate whose table name is the wanted one up to ASCII case (it differs only in schema,
/// catalog or quoting) comes first, in candidate order; otherwise the closest spelling wins, and
/// ties go to the earlier candidate. A nearer tier beats a farther one either way.
/// `written` is how many name parts the reference wrote.
fn closest_index(wanted: &ObjectKey, candidates: &[&ObjectKey], written: usize) -> Option<usize> {
    let wanted_name = levels(wanted).name.as_str();
    Tier::ORDER.into_iter().find_map(|tier| {
        let pool: Vec<usize> = (0..candidates.len())
            .filter(|&index| {
                candidates
                    .get(index)
                    .is_some_and(|c| tier.admits(wanted, c))
            })
            .collect();
        let same_name = pool.iter().copied().find(|&index| {
            candidates.get(index).is_some_and(|candidate| {
                *candidate != wanted
                    && levels(candidate)
                        .name
                        .as_str()
                        .eq_ignore_ascii_case(wanted_name)
            })
        });
        if same_name.is_some() {
            return same_name;
        }
        let depth = tier.depth(written);
        let texts: Vec<String> = pool
            .iter()
            .filter_map(|&index| candidates.get(index))
            .map(|key| text(key, depth))
            .collect();
        let best = closest_match(&text(wanted, depth), texts.iter().map(String::as_str))?;
        let position = texts.iter().position(|candidate| candidate == best)?;
        pool.get(position).copied()
    })
}

/// The written form of the table `wanted` was probably meant to be, among `candidates`. Only a
/// candidate that has a written form that keys back to it can be suggested.
pub(crate) fn suggest(
    wanted: &ObjectKey,
    candidates: &[&RelationInfo],
    written: usize,
    dialect: &Dialect,
) -> Option<String> {
    let renderable: Vec<(&ObjectKey, String)> = candidates
        .iter()
        .filter_map(|info| Some((info.key(), written_form(info, written, dialect)?)))
        .collect();
    let keys: Vec<&ObjectKey> = renderable.iter().map(|(key, _)| *key).collect();
    let (_, form) = renderable
        .into_iter()
        .nth(closest_index(wanted, &keys, written)?)?;
    Some(form)
}

/// How `info` would be written so that it keys back, under `dialect`, to exactly its own key: as
/// many levels as the reference wrote, then more until it does. A level the session decides is
/// never written, so a table that no written form reaches has none. Each part is written as the
/// definition spelled it, quoted only when it must be (it is not a plain identifier that folds
/// to the key's text, or it is a reserved word).
fn written_form(info: &RelationInfo, written: usize, dialect: &Dialect) -> Option<String> {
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
            dialect,
        ))
    };
    let parts = [
        spelled(3, named(catalog)),
        spelled(2, named(schema)),
        spelled(1, Some(name.as_str())),
    ];
    let most = usize::from(dialect.name_parts()).min(parts.len());
    for count in written.clamp(1, 3)..=most {
        let Some(tail) = parts.get(parts.len() - count..) else {
            continue;
        };
        let Some(idents) = tail.iter().cloned().collect::<Option<Vec<Ident>>>() else {
            // A session-decided level is in the way, and every longer form includes it.
            return None;
        };
        let candidate = ObjectName {
            parts: idents,
            loc: no_loc(),
        };
        if ObjectKey::relation(&candidate, dialect).as_ref() == Ok(key) {
            return Some(render(&candidate, dialect));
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
fn part(spelling: &str, key_text: &str, dialect: &Dialect) -> Ident {
    let bare = is_plain(spelling)
        && !dialect.is_reserved_as_name(spelling)
        && Name::fold(&ident(spelling, false), dialect.fold()).as_str() == key_text;
    if bare {
        ident(spelling, false)
    } else {
        ident(key_text, true)
    }
}

fn ident(value: &str, quoted: bool) -> Ident {
    Ident {
        value: value.to_owned(),
        quoted,
        loc: no_loc(),
    }
}

fn render(name: &ObjectName, dialect: &Dialect) -> String {
    let quote = dialect
        .lexical()
        .identifier_quotes
        .first()
        .copied()
        .unwrap_or(IdentifierQuote::DoubleQuote);
    name.parts
        .iter()
        .map(|part| {
            if part.quoted {
                quote.quote(&part.value)
            } else {
                part.value.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(".")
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
            .map(|part| ident(part, false))
            .collect();
        RelationInfo::new(
            key(catalog, schema, name),
            ObjectName {
                parts,
                loc: no_loc(),
            },
            Span {
                file: FileId(0),
                range: <_>::default(),
            },
        )
    }

    fn best<'a>(
        wanted: &ObjectKey,
        candidates: &'a [ObjectKey],
        written: usize,
    ) -> Option<&'a ObjectKey> {
        let refs: Vec<&ObjectKey> = candidates.iter().collect();
        closest_index(wanted, &refs, written).and_then(|index| candidates.get(index))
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

    fn form(candidate: &RelationInfo, written: usize, dialect: &Dialect) -> Option<String> {
        written_form(candidate, written, dialect)
    }

    #[test]
    fn levels_are_written_as_the_reference_wrote_them_plus_any_needed_to_key_back() {
        let postgres = chronicle_dialects::postgres::dialect();
        let same = info("", "public", "orders");
        let other = info("", "analytics", "orders");
        assert_eq!(form(&same, 1, &postgres).as_deref(), Some("orders"));
        assert_eq!(form(&same, 2, &postgres).as_deref(), Some("public.orders"));
        assert_eq!(
            form(&other, 1, &postgres).as_deref(),
            Some("analytics.orders")
        );
        let catalogued = info("db", "analytics", "orders");
        // `analytics.orders` would key to the session's catalog, not to `db`.
        for written in [1, 2, 3] {
            assert_eq!(
                form(&catalogued, written, &postgres).as_deref(),
                Some("db.analytics.orders")
            );
        }
    }

    #[test]
    fn a_table_no_written_form_reaches_is_not_suggested() {
        // Under postgres an unqualified name means `public`, and a session-decided schema cannot
        // be written: no spelling keys to (session, session, orders).
        let postgres = chronicle_dialects::postgres::dialect();
        assert_eq!(form(&info("", "", "orders"), 1, &postgres), None);
        assert_eq!(form(&info("", "", "orders"), 2, &postgres), None);
        let session = info("", "", "ORDERS");
        // A dialect without a default schema keys the bare name to it, but a reference that wrote
        // a schema starts from two levels and a session-decided one cannot be written.
        let standard = Dialect::standard();
        assert_eq!(form(&session, 1, &standard).as_deref(), Some("ORDERS"));
        assert_eq!(form(&session, 2, &standard), None);
        let wanted = key("", "s", "ordrs");
        let candidates = [&session];
        assert_eq!(suggest(&wanted, &candidates, 2, &standard), None);
    }

    #[test]
    fn a_reserved_word_is_quoted_even_when_it_is_plain() {
        let postgres = chronicle_dialects::postgres::dialect();
        assert!(postgres.is_reserved_as_name("order"));
        assert_eq!(
            form(&info("", "public", "order"), 1, &postgres).as_deref(),
            Some("\"order\"")
        );
    }

    #[test]
    fn a_part_is_bare_only_if_the_dialect_folds_it_back() {
        let postgres = chronicle_dialects::postgres::dialect();
        let bare = |spelling: &str, key_text: &str, dialect: &Dialect| {
            !part(spelling, key_text, dialect).quoted
        };
        assert!(bare("orders", "orders", &postgres));
        assert!(bare("Orders", "orders", &postgres));
        assert!(!bare("Orders", "Orders", &postgres));
        assert!(!bare("my orders", "my orders", &postgres));
        assert!(!bare("1st", "1st", &postgres));
        let standard = Dialect::standard();
        assert!(bare("orders", "ORDERS", &standard));
        assert!(!bare("orders", "orders", &standard));
        // Quoting doubles an inner quote.
        let quoted = part("a\"b", "a\"b", &postgres);
        assert_eq!(
            render(
                &ObjectName {
                    parts: vec![quoted],
                    loc: no_loc()
                },
                &postgres
            ),
            "\"a\"\"b\""
        );
    }

    #[test]
    fn the_dialects_first_identifier_quote_is_used() {
        let backtick = Dialect::builder("ticks")
            .identifier_quotes([IdentifierQuote::Backtick])
            .build()
            .unwrap();
        let quoted = ObjectName {
            parts: vec![ident("a`b", true)],
            loc: no_loc(),
        };
        assert_eq!(render(&quoted, &backtick), "`a``b`");
    }
}
