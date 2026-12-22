//! `ansi`'s words: the SQL:2023 reserved and non-reserved lists, and which of them cannot be bare
//! names (D82).

use super::word;
use chronicle_authoring::AsName;
use chronicle_authoring::keywords::NON_RESERVED;
use chronicle_authoring::operator_form::Word;
use chronicle_authoring::{DialectBuilder, Keyword, KeywordClass};

/// The words `ansi` blocks as bare names, because a clause or statement begins with them (D82).
///
/// This is deliberately smaller than the 376-word SQL reserved list: `date`, `user` and `value` are
/// reserved there but are accepted as names here. A dialect that wants more calls `reserve`, and
/// checking the full list is a lint rule (M13). See chronicle/decisions.md.
const NAME_RESERVED: &[&str] = &[
    "ALL",
    "ALTER",
    "AS",
    "CASE",
    "CREATE",
    "DELETE",
    "DISTINCT",
    "DROP",
    "ELSE",
    "END",
    "EXCEPT",
    "FROM",
    "GROUP",
    "HAVING",
    "INSERT",
    "INTERSECT",
    "INTO",
    "JOIN",
    "LIMIT",
    "ON",
    "ORDER",
    "RECURSIVE",
    "RETURNING",
    "SELECT",
    "SET",
    "THEN",
    "UNION",
    "UPDATE",
    "USING",
    "VALUES",
    "WHEN",
    "WHERE",
    "WITH",
];

/// Words no edition of the standard has, which `ansi`'s forms begin with (`CREATE TEMP`, `DROP
/// INDEX`, `DATETIME '...'`, `STRUCT(...)`): a dialect declares every word its grammar is chosen by.
const OUTSIDE_THE_STANDARD: [Word; 4] = [
    word!("DATETIME"),
    word!("INDEX"),
    word!("STRUCT"),
    word!("TEMP"),
];

/// Declare every word with its class and whether it can be a name. They are `ansi`'s explicit
/// word data, not a fallback (D82).
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    let reserved = Keyword::iter().map(|keyword| (Word::from(keyword), KeywordClass::Reserved));
    let non_reserved = NON_RESERVED
        .iter()
        .map(|word| (Word::other(word), KeywordClass::NonReserved));
    let builder = builder.non_reserved(OUTSIDE_THE_STANDARD);
    reserved
        .chain(non_reserved)
        .fold(builder, |builder, (word, class)| {
            let as_name = if NAME_RESERVED.contains(&word.text()) {
                AsName::Reserved
            } else {
                AsName::Allowed
            };
            builder.word(word, class, as_name)
        })
}

/// Words that begin the clauses and joins of a query, for spotting a misspelling the grammar read
/// as a name.
pub(super) fn clause_words() -> [Word; 19] {
    use Keyword as K;
    [
        K::From.into(),
        K::Where.into(),
        K::Group.into(),
        K::Having.into(),
        K::Order.into(),
        word!("LIMIT"),
        K::Offset.into(),
        K::Union.into(),
        K::Except.into(),
        K::Intersect.into(),
        K::Window.into(),
        K::Join.into(),
        K::Inner.into(),
        K::Left.into(),
        K::Right.into(),
        K::Full.into(),
        K::Cross.into(),
        K::On.into(),
        K::Using.into(),
    ]
}
