//! Snowflake's words, each with the places where it may be a name: those of the page "Reserved &
//! limited keywords" (docs.snowflake.com/en/sql-reference/reserved-keywords), and those the constructs
//! here read. A word that is in no list below is a name like any other.
//!
//! | What the page says | What it names here |
//! |---|---|
//! | reserved by ANSI, by Snowflake, or by Snowflake and others ([`RESERVED`]) | nothing; a few are a function ([`FUNCTIONS`]) |
//! | "cannot be used as column reference in a scalar expression" ([`NO_OPERAND`]) | anything that begins no expression |
//! | "cannot be used as table name or alias in a FROM clause" ([`NO_TABLE`]) | anything but a table and its alias |
//! | "cannot be used as column name" ([`BARE_CALLS`]) | anything but a column: it is a function |
//!
//! The page also has restrictions that no place says:
//!
//! - `CONSTRAINT` is no column in a `CREATE TABLE`, where it begins a constraint, and is one elsewhere.
//! - `ACCOUNT`, `CONNECTION`, `DATABASE`, `GSCLUSTER`, `ISSUE`, `ORGANIZATION`, `SCHEMA` and `VIEW` are
//!   no name in a `SHOW`, which is not supported yet.
//! - The words of a `FROM` are no table of a `FROM`; here they are no table anywhere, so `CREATE TABLE
//!   left (a INT)` is refused too.

use crate::ansi::words::{clause_words, contains};
use chronicle_authoring::operator_form::Word;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{
    DialectBuilder, Keyword, KeywordClass, LiteralMeaning, NamePlaces, OptionalNames,
};

/// The reserved words. `ASC` and `DESC` are in the page's text and not in its table: not verified
/// (`SELECT desc FROM (SELECT 1 AS "DESC")` in a worksheet settles it).
const RESERVED: [&str; 64] = [
    "ALL",
    "ALTER",
    "AND",
    "ANY",
    "AS",
    "ASC",
    "BETWEEN",
    "BY",
    "CHECK",
    "COLUMN",
    "CONNECT",
    "CREATE",
    "CURRENT",
    "DELETE",
    "DESC",
    "DISTINCT",
    "DROP",
    "ELSE",
    "EXISTS",
    "FOLLOWING",
    "FOR",
    "FROM",
    "GRANT",
    "GROUP",
    "HAVING",
    "ILIKE",
    "IN",
    "INCREMENT",
    "INSERT",
    "INTERSECT",
    "INTO",
    "IS",
    "LIKE",
    "MINUS",
    "NOT",
    "NULL",
    "OF",
    "ON",
    "OR",
    "ORDER",
    "QUALIFY",
    "REGEXP",
    "REVOKE",
    "RLIKE",
    "ROW",
    "ROWS",
    "SAMPLE",
    "SELECT",
    "SET",
    "SOME",
    "START",
    "TABLE",
    "TABLESAMPLE",
    "THEN",
    "TO",
    "TRIGGER",
    "UNION",
    "UNIQUE",
    "UPDATE",
    "VALUES",
    "WHENEVER",
    "WHERE",
    "WINDOW",
    "WITH",
];

/// Those of [`RESERVED`] that also name a function: `LIKE(subject, pattern)` (functions/like, ilike and
/// rlike).
const FUNCTIONS: [&str; 3] = ["ILIKE", "LIKE", "RLIKE"];

/// "Cannot be used as column reference in a scalar expression."
const NO_OPERAND: [&str; 6] = ["CASE", "CAST", "FALSE", "TRUE", "TRY_CAST", "WHEN"];

/// "Cannot be used as table name or alias in a FROM clause." `OUTER` is in the page's text and not in
/// its table: not verified.
const NO_TABLE: [&str; 10] = [
    "CROSS", "FULL", "INNER", "JOIN", "LATERAL", "LEFT", "NATURAL", "OUTER", "RIGHT", "USING",
];

/// "Cannot be used as column name (reserved by ANSI)": the functions that need no brackets, by the
/// page of each. `CURRENT_ROLE()`, `CURRENT_SCHEMA()` and the like need them.
const BARE_CALLS: [Keyword; 6] = [
    Keyword::CurrentDate,
    Keyword::CurrentTime,
    Keyword::CurrentTimestamp,
    Keyword::CurrentUser,
    Keyword::Localtime,
    Keyword::Localtimestamp,
];

/// Words the page does not have that are no names here all the same, because a query could not be read
/// if they were: not verified.
const NEEDED: [&str; 4] = ["END", "EXCEPT", "LIMIT", "RECURSIVE"];

/// Names that are no alias without `AS`, because a clause begins with them. The page does not have
/// them: that their class is reserved is what keeps them from being such an alias
/// ([`OptionalNames::ByClass`]).
const BEGIN_A_CLAUSE: [&str; 2] = ["FETCH", "OFFSET"];

/// Names that are no type: a constraint of a column begins with them, where a query gives the column's
/// type.
const BEGIN_A_CONSTRAINT: [&str; 4] = ["CONSTRAINT", "DEFAULT", "PRIMARY", "REFERENCES"];

/// The types Snowflake says it does not have (sql-reference/data-types-unsupported). Any other name is
/// the type of somebody who made it.
const UNSUPPORTED_TYPES: [&str; 3] = ["BLOB", "CLOB", "ENUM"];

/// The other words the constructs here read, or that `unsupported` names. Each is a name anywhere.
const NAMES: [&str; 59] = [
    "ADD",
    "CASCADE",
    "CHAR",
    "DATA",
    "DATE",
    "DAY",
    "DAYS",
    "ESCAPE",
    "EXTRACT",
    "FIRST",
    "FOREIGN",
    "HOUR",
    "HOURS",
    "IF",
    "INDEX",
    "INTERVAL",
    "KEY",
    "LAST",
    "LOCAL",
    "MATCHED",
    "MERGE",
    "MINUTE",
    "MINUTES",
    "MONTH",
    "MONTHS",
    "NAME",
    "NCHAR",
    "NEXT",
    "NULLS",
    "ONLY",
    "OVER",
    "PARTITION",
    "POSITION",
    "PRECEDING",
    "PRECISION",
    "QUARTER",
    "QUARTERS",
    "RANGE",
    "RENAME",
    "REPLACE",
    "RESTRICT",
    "SCHEMA",
    "SECOND",
    "SECONDS",
    "TEMP",
    "TEMPORARY",
    "TIME",
    "TIMESTAMP",
    "TYPE",
    "UNBOUNDED",
    "UNKNOWN",
    "VARYING",
    "VIEW",
    "WEEK",
    "WEEKS",
    "WITHOUT",
    "YEAR",
    "YEARS",
    "ZONE",
];

/// Declare the words, and which of them are a value.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    use KeywordClass::{NonReserved, Reserved};
    use NamePosition::{Alias, Column, DataType, Function, Operand, Table};
    let classes: [(&[&str], KeywordClass, NamePlaces); 7] = [
        (&NO_OPERAND, NonReserved, NamePlaces::except(&[Operand])),
        (&NO_TABLE, NonReserved, NamePlaces::except(&[Table, Alias])),
        (&NEEDED, NonReserved, NamePlaces::NOWHERE),
        (&BEGIN_A_CLAUSE, Reserved, NamePlaces::ANYWHERE),
        (
            &BEGIN_A_CONSTRAINT,
            NonReserved,
            NamePlaces::except(&[DataType]),
        ),
        (
            &UNSUPPORTED_TYPES,
            NonReserved,
            NamePlaces::except(&[DataType]),
        ),
        (&NAMES, NonReserved, NamePlaces::ANYWHERE),
    ];
    let builder = classes
        .into_iter()
        .fold(builder, |builder, (words, class, places)| {
            words.iter().fold(builder, |builder, word| {
                builder.word(Word::other(word), class, places)
            })
        });
    let builder = RESERVED.iter().fold(builder, |builder, word| {
        let places = if FUNCTIONS.contains(word) {
            NamePlaces::only(&[Function])
        } else {
            NamePlaces::NOWHERE
        };
        builder.word(Word::other(word), Reserved, places)
    });
    let no_column = NamePlaces::except(&[Column, Operand]);
    BARE_CALLS
        .into_iter()
        .fold(builder, |builder, word| {
            builder.word(word, NonReserved, no_column)
        })
        .optional_names(OptionalNames::ByClass)
        .literal_words(LiteralMeaning::Null, [Keyword::Null])
        .literal_words(LiteralMeaning::True, [Keyword::True])
        .literal_words(LiteralMeaning::False, [Keyword::False])
        .literal_words(LiteralMeaning::Call, BARE_CALLS)
        .clause_words(clause_words())
}

/// The terminal of a word that is no [`Keyword`], in a constant.
///
/// # Panics
/// If the word is in no list above.
pub(super) const fn word(text: &'static str) -> Terminal {
    assert!(
        contains(&NAMES, text) || contains(&NEEDED, text),
        "Snowflake's words do not have this one: see `snowflake::words`"
    );
    Terminal::Word(Word::from_static(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn each_word_is_in_one_list() {
        let lists: [&[&str]; 8] = [
            &RESERVED,
            &NO_OPERAND,
            &NO_TABLE,
            &NEEDED,
            &BEGIN_A_CLAUSE,
            &BEGIN_A_CONSTRAINT,
            &UNSUPPORTED_TYPES,
            &NAMES,
        ];
        let mut seen: HashSet<Word> = BARE_CALLS.into_iter().map(Word::from).collect();
        for word in lists.concat() {
            assert!(seen.insert(Word::other(word)), "{word} is in two lists");
        }
        assert!(FUNCTIONS.iter().all(|word| RESERVED.contains(word)));
    }
}
