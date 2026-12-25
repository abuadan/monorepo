//! Postgres's keywords, all of them, each with the places where it may be a name: the four classes
//! of `kwlist.h` (Postgres 19), and the words that need `AS` before them to be a label. A word that
//! is not here (`date`, `text`) is a name like any other.
//!
//! | Class of `kwlist.h` | What it names |
//! |---|---|
//! | [`UNRESERVED`] | anything (`ColId`, `type_function_name`) |
//! | [`COLUMN_NAMES`] | anything but a function or a type |
//! | [`TYPES_AND_FUNCTIONS`] | a function, a type or a parameter, and nothing else |
//! | [`RESERVED`] | nothing |
//!
//! Every one is also a label after `AS`, and a name after a dot (`ColLabel`), and all but
//! [`NEEDS_AS`] are a label without `AS` (`BareColLabel`).

use crate::ansi::words::{clause_words, contains, same};
use chronicle_authoring::operator_form::Word;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{
    DialectBuilder, Keyword, KeywordClass, LiteralMeaning, NamePlaces, OptionalNames,
};

/// `RESERVED_KEYWORD`.
const RESERVED: [&str; 78] = [
    "ALL",
    "ANALYSE",
    "ANALYZE",
    "AND",
    "ANY",
    "ARRAY",
    "AS",
    "ASC",
    "ASYMMETRIC",
    "BOTH",
    "CASE",
    "CAST",
    "CHECK",
    "COLLATE",
    "COLUMN",
    "CONSTRAINT",
    "CREATE",
    "CURRENT_CATALOG",
    "CURRENT_DATE",
    "CURRENT_ROLE",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "CURRENT_USER",
    "DEFAULT",
    "DEFERRABLE",
    "DESC",
    "DISTINCT",
    "DO",
    "ELSE",
    "END",
    "EXCEPT",
    "FALSE",
    "FETCH",
    "FOR",
    "FOREIGN",
    "FROM",
    "GRANT",
    "GROUP",
    "HAVING",
    "IN",
    "INITIALLY",
    "INTERSECT",
    "INTO",
    "LATERAL",
    "LEADING",
    "LIMIT",
    "LOCALTIME",
    "LOCALTIMESTAMP",
    "NOT",
    "NULL",
    "OFFSET",
    "ON",
    "ONLY",
    "OR",
    "ORDER",
    "PLACING",
    "PRIMARY",
    "REFERENCES",
    "RETURNING",
    "SELECT",
    "SESSION_USER",
    "SOME",
    "SYMMETRIC",
    "SYSTEM_USER",
    "TABLE",
    "THEN",
    "TO",
    "TRAILING",
    "TRUE",
    "UNION",
    "UNIQUE",
    "USER",
    "USING",
    "VARIADIC",
    "WHEN",
    "WHERE",
    "WINDOW",
    "WITH",
];

/// `TYPE_FUNC_NAME_KEYWORD`.
const TYPES_AND_FUNCTIONS: [&str; 23] = [
    "AUTHORIZATION",
    "BINARY",
    "COLLATION",
    "CONCURRENTLY",
    "CROSS",
    "CURRENT_SCHEMA",
    "FREEZE",
    "FULL",
    "ILIKE",
    "INNER",
    "IS",
    "ISNULL",
    "JOIN",
    "LEFT",
    "LIKE",
    "NATURAL",
    "NOTNULL",
    "OUTER",
    "OVERLAPS",
    "RIGHT",
    "SIMILAR",
    "TABLESAMPLE",
    "VERBOSE",
];

/// `COL_NAME_KEYWORD`.
const COLUMN_NAMES: [&str; 63] = [
    "BETWEEN",
    "BIGINT",
    "BIT",
    "BOOLEAN",
    "CHAR",
    "CHARACTER",
    "COALESCE",
    "DEC",
    "DECIMAL",
    "EXISTS",
    "EXTRACT",
    "FLOAT",
    "GREATEST",
    "GROUPING",
    "INOUT",
    "INT",
    "INTEGER",
    "INTERVAL",
    "JSON",
    "JSON_ARRAY",
    "JSON_ARRAYAGG",
    "JSON_EXISTS",
    "JSON_OBJECT",
    "JSON_OBJECTAGG",
    "JSON_QUERY",
    "JSON_SCALAR",
    "JSON_SERIALIZE",
    "JSON_TABLE",
    "JSON_VALUE",
    "LEAST",
    "MERGE_ACTION",
    "NATIONAL",
    "NCHAR",
    "NONE",
    "NORMALIZE",
    "NULLIF",
    "NUMERIC",
    "OUT",
    "OVERLAY",
    "POSITION",
    "PRECISION",
    "REAL",
    "ROW",
    "SETOF",
    "SMALLINT",
    "SUBSTRING",
    "TIME",
    "TIMESTAMP",
    "TREAT",
    "TRIM",
    "VALUES",
    "VARCHAR",
    "XMLATTRIBUTES",
    "XMLCONCAT",
    "XMLELEMENT",
    "XMLEXISTS",
    "XMLFOREST",
    "XMLNAMESPACES",
    "XMLPARSE",
    "XMLPI",
    "XMLROOT",
    "XMLSERIALIZE",
    "XMLTABLE",
];

/// `UNRESERVED_KEYWORD`.
const UNRESERVED: [&str; 335] = [
    "ABORT",
    "ABSENT",
    "ABSOLUTE",
    "ACCESS",
    "ACTION",
    "ADD",
    "ADMIN",
    "AFTER",
    "AGGREGATE",
    "ALSO",
    "ALTER",
    "ALWAYS",
    "ASENSITIVE",
    "ASSERTION",
    "ASSIGNMENT",
    "AT",
    "ATOMIC",
    "ATTACH",
    "ATTRIBUTE",
    "BACKWARD",
    "BEFORE",
    "BEGIN",
    "BREADTH",
    "BY",
    "CACHE",
    "CALL",
    "CALLED",
    "CASCADE",
    "CASCADED",
    "CATALOG",
    "CHAIN",
    "CHARACTERISTICS",
    "CHECKPOINT",
    "CLASS",
    "CLOSE",
    "CLUSTER",
    "COLUMNS",
    "COMMENT",
    "COMMENTS",
    "COMMIT",
    "COMMITTED",
    "COMPRESSION",
    "CONDITIONAL",
    "CONFIGURATION",
    "CONFLICT",
    "CONNECTION",
    "CONSTRAINTS",
    "CONTENT",
    "CONTINUE",
    "CONVERSION",
    "COPY",
    "COST",
    "CSV",
    "CUBE",
    "CURRENT",
    "CURSOR",
    "CYCLE",
    "DATA",
    "DATABASE",
    "DAY",
    "DEALLOCATE",
    "DECLARE",
    "DEFAULTS",
    "DEFERRED",
    "DEFINER",
    "DELETE",
    "DELIMITER",
    "DELIMITERS",
    "DEPENDS",
    "DEPTH",
    "DETACH",
    "DICTIONARY",
    "DISABLE",
    "DISCARD",
    "DOCUMENT",
    "DOMAIN",
    "DOUBLE",
    "DROP",
    "EACH",
    "EMPTY",
    "ENABLE",
    "ENCODING",
    "ENCRYPTED",
    "ENFORCED",
    "ENUM",
    "ERROR",
    "ESCAPE",
    "EVENT",
    "EXCLUDE",
    "EXCLUDING",
    "EXCLUSIVE",
    "EXECUTE",
    "EXPLAIN",
    "EXPRESSION",
    "EXTENSION",
    "EXTERNAL",
    "FAMILY",
    "FILTER",
    "FINALIZE",
    "FIRST",
    "FOLLOWING",
    "FORCE",
    "FORMAT",
    "FORWARD",
    "FUNCTION",
    "FUNCTIONS",
    "GENERATED",
    "GLOBAL",
    "GRANTED",
    "GROUPS",
    "HANDLER",
    "HEADER",
    "HOLD",
    "HOUR",
    "IDENTITY",
    "IF",
    "IGNORE",
    "IMMEDIATE",
    "IMMUTABLE",
    "IMPLICIT",
    "IMPORT",
    "INCLUDE",
    "INCLUDING",
    "INCREMENT",
    "INDENT",
    "INDEX",
    "INDEXES",
    "INHERIT",
    "INHERITS",
    "INLINE",
    "INPUT",
    "INSENSITIVE",
    "INSERT",
    "INSTEAD",
    "INVOKER",
    "ISOLATION",
    "KEEP",
    "KEY",
    "KEYS",
    "LABEL",
    "LANGUAGE",
    "LARGE",
    "LAST",
    "LEAKPROOF",
    "LEVEL",
    "LISTEN",
    "LOAD",
    "LOCAL",
    "LOCATION",
    "LOCK",
    "LOCKED",
    "LOGGED",
    "LSN",
    "MAPPING",
    "MATCH",
    "MATCHED",
    "MATERIALIZED",
    "MAXVALUE",
    "MERGE",
    "METHOD",
    "MINUTE",
    "MINVALUE",
    "MODE",
    "MONTH",
    "MOVE",
    "NAME",
    "NAMES",
    "NESTED",
    "NEW",
    "NEXT",
    "NFC",
    "NFD",
    "NFKC",
    "NFKD",
    "NO",
    "NORMALIZED",
    "NOTHING",
    "NOTIFY",
    "NOWAIT",
    "NULLS",
    "OBJECT",
    "OBJECTS",
    "OF",
    "OFF",
    "OIDS",
    "OLD",
    "OMIT",
    "OPERATOR",
    "OPTION",
    "OPTIONS",
    "ORDINALITY",
    "OTHERS",
    "OVER",
    "OVERRIDING",
    "OWNED",
    "OWNER",
    "PARALLEL",
    "PARAMETER",
    "PARSER",
    "PARTIAL",
    "PARTITION",
    "PASSING",
    "PASSWORD",
    "PATH",
    "PERIOD",
    "PLAN",
    "PLANS",
    "POLICY",
    "PRECEDING",
    "PREPARE",
    "PREPARED",
    "PRESERVE",
    "PRIOR",
    "PRIVILEGES",
    "PROCEDURAL",
    "PROCEDURE",
    "PROCEDURES",
    "PROGRAM",
    "PUBLICATION",
    "QUOTE",
    "QUOTES",
    "RANGE",
    "READ",
    "REASSIGN",
    "RECURSIVE",
    "REF",
    "REFERENCING",
    "REFRESH",
    "REINDEX",
    "RELATIVE",
    "RELEASE",
    "RENAME",
    "REPACK",
    "REPEATABLE",
    "REPLACE",
    "REPLICA",
    "RESET",
    "RESPECT",
    "RESTART",
    "RESTRICT",
    "RETURN",
    "RETURNS",
    "REVOKE",
    "ROLE",
    "ROLLBACK",
    "ROLLUP",
    "ROUTINE",
    "ROUTINES",
    "ROWS",
    "RULE",
    "SAVEPOINT",
    "SCALAR",
    "SCHEMA",
    "SCHEMAS",
    "SCROLL",
    "SEARCH",
    "SECOND",
    "SECURITY",
    "SEQUENCE",
    "SEQUENCES",
    "SERIALIZABLE",
    "SERVER",
    "SESSION",
    "SET",
    "SETS",
    "SHARE",
    "SHOW",
    "SIMPLE",
    "SKIP",
    "SNAPSHOT",
    "SOURCE",
    "SQL",
    "STABLE",
    "STANDALONE",
    "START",
    "STATEMENT",
    "STATISTICS",
    "STDIN",
    "STDOUT",
    "STORAGE",
    "STORED",
    "STRICT",
    "STRING",
    "STRIP",
    "SUBSCRIPTION",
    "SUPPORT",
    "SYSID",
    "SYSTEM",
    "TABLES",
    "TABLESPACE",
    "TARGET",
    "TEMP",
    "TEMPLATE",
    "TEMPORARY",
    "TEXT",
    "TIES",
    "TRANSACTION",
    "TRANSFORM",
    "TRIGGER",
    "TRUNCATE",
    "TRUSTED",
    "TYPE",
    "TYPES",
    "UESCAPE",
    "UNBOUNDED",
    "UNCOMMITTED",
    "UNCONDITIONAL",
    "UNENCRYPTED",
    "UNKNOWN",
    "UNLISTEN",
    "UNLOGGED",
    "UNTIL",
    "UPDATE",
    "VACUUM",
    "VALID",
    "VALIDATE",
    "VALIDATOR",
    "VALUE",
    "VARYING",
    "VERSION",
    "VIEW",
    "VIEWS",
    "VIRTUAL",
    "VOLATILE",
    "WAIT",
    "WHITESPACE",
    "WITHIN",
    "WITHOUT",
    "WORK",
    "WRAPPER",
    "WRITE",
    "XML",
    "YEAR",
    "YES",
    "ZONE",
];

/// `AS_LABEL`: `SELECT 1 year` is an error, and `SELECT 1 AS year` is none.
const NEEDS_AS: [&str; 41] = [
    "ARRAY",
    "AS",
    "CHAR",
    "CHARACTER",
    "CREATE",
    "DAY",
    "EXCEPT",
    "FETCH",
    "FILTER",
    "FOR",
    "FROM",
    "GRANT",
    "GROUP",
    "HAVING",
    "HOUR",
    "IGNORE",
    "INTERSECT",
    "INTO",
    "ISNULL",
    "LIMIT",
    "MINUTE",
    "MONTH",
    "NOTNULL",
    "OFFSET",
    "ON",
    "ORDER",
    "OVER",
    "OVERLAPS",
    "PRECISION",
    "RESPECT",
    "RETURNING",
    "SECOND",
    "TO",
    "UNION",
    "VARYING",
    "WHERE",
    "WINDOW",
    "WITH",
    "WITHIN",
    "WITHOUT",
    "YEAR",
];

/// Words that the constructs here read, or that `unsupported` names, and that are no keywords of
/// Postgres's: its grammar reads a name there and checks what it says.
const POSTGRES: [&str; 7] = [
    "MAINTAIN",
    "PERMISSIVE",
    "RESTRICTED",
    "RESTRICTIVE",
    "SAFE",
    "TIMESTAMPTZ",
    "UNSAFE",
];

/// More of them, which are keywords of the standard: two privileges, and the type `DATE '...'` begins
/// with.
const OF_THE_STANDARD: [&str; 3] = ["CONNECT", "DATE", "USAGE"];

/// Keywords that name a type though their class says they do not, and that are not among the
/// spellings of `types.rs`, because this crate has no meaning for them.
const TYPES_WITHOUT_A_MEANING: [&str; 2] = ["BIT", "INTERVAL"];

/// Declare the keywords, which of them are a value, and what else of a query is a word.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    use NamePosition::{BareAlias, DataType, Function, Label, Parameter};
    let classes: [(&[&str], KeywordClass, NamePlaces, NamePlaces); 4] = [
        (
            &RESERVED,
            KeywordClass::Reserved,
            NamePlaces::only(&[Label, BareAlias]),
            NamePlaces::only(&[Label]),
        ),
        (
            &TYPES_AND_FUNCTIONS,
            KeywordClass::Reserved,
            NamePlaces::only(&[Function, DataType, Parameter, Label, BareAlias]),
            NamePlaces::only(&[Function, DataType, Parameter, Label]),
        ),
        (
            &COLUMN_NAMES,
            KeywordClass::NonReserved,
            NamePlaces::except(&[Function, DataType, Parameter]),
            NamePlaces::except(&[Function, DataType, Parameter, BareAlias]),
        ),
        (
            &UNRESERVED,
            KeywordClass::NonReserved,
            NamePlaces::ANYWHERE,
            NamePlaces::except(&[BareAlias]),
        ),
    ];
    let builder = classes
        .into_iter()
        .fold(builder, |builder, (words, class, bare, needs_as)| {
            words.iter().fold(builder, |builder, word| {
                let places = if TYPES_WITHOUT_A_MEANING.contains(word) {
                    NamePlaces::except(&[Function, Parameter])
                } else if NEEDS_AS.contains(word) {
                    needs_as
                } else {
                    bare
                };
                builder.word(Word::other(word), class, places)
            })
        });
    builder
        .non_reserved(
            POSTGRES
                .iter()
                .chain(&OF_THE_STANDARD)
                .map(|word| Word::other(word)),
        )
        .optional_names(OptionalNames::ByPlace)
        // `SELECT values FROM t` reads a column; `(values (1))` begins a query.
        .query_words_as_names([Keyword::Values])
        .literal_words(LiteralMeaning::Null, [Keyword::Null])
        .literal_words(LiteralMeaning::True, [Keyword::True])
        .literal_words(LiteralMeaning::False, [Keyword::False])
        .literal_words(LiteralMeaning::Call, BARE_CALLS)
        .clause_words(clause_words())
}

/// The functions that Postgres's grammar calls without brackets.
const BARE_CALLS: [Keyword; 12] = [
    Keyword::CurrentCatalog,
    Keyword::CurrentDate,
    Keyword::CurrentRole,
    Keyword::CurrentSchema,
    Keyword::CurrentTime,
    Keyword::CurrentTimestamp,
    Keyword::CurrentUser,
    Keyword::Localtime,
    Keyword::Localtimestamp,
    Keyword::SessionUser,
    Keyword::SystemUser,
    Keyword::User,
];

const fn is_declared(text: &str) -> bool {
    contains(&RESERVED, text)
        || contains(&TYPES_AND_FUNCTIONS, text)
        || contains(&COLUMN_NAMES, text)
        || contains(&UNRESERVED, text)
}

/// The terminal of a word of Postgres's, or of one that a construct here reads as a name, in a
/// constant.
///
/// # Panics
/// If it is neither: checked while the program compiles, since `word!` and `words!` put it in
/// a `static`.
pub(super) const fn terminal(text: &'static str) -> Terminal {
    assert!(
        is_declared(text) || contains(&POSTGRES, text) || contains(&OF_THE_STANDARD, text),
        "Postgres has no such keyword: see `postgres::words`"
    );
    let mut index = 0;
    while index < Keyword::ALL.len() {
        if same(Keyword::ALL[index].as_str().as_bytes(), text.as_bytes()) {
            return Terminal::Word(Word::Keyword(Keyword::ALL[index]));
        }
        index += 1;
    }
    Terminal::Word(Word::from_static(text))
}

/// The terminal of one word: `word!("INDEX")`.
macro_rules! word {
    ($text:literal) => {{
        static WORD: chronicle_authoring::spec::Terminal = $crate::postgres::words::terminal($text);
        &WORD
    }};
}
pub(super) use word;

/// The terminals of several words: a phrase (`IF NOT EXISTS`) or a choice.
macro_rules! words {
    ($($text:literal),+ $(,)?) => {{
        static WORDS: &[chronicle_authoring::spec::Terminal] =
            &[$($crate::postgres::words::terminal($text)),+];
        WORDS
    }};
}
pub(super) use words;

#[cfg(test)]
mod tests {
    use super::POSTGRES;
    use crate::ansi::words::is_declared;
    use chronicle_authoring::Keyword;

    #[test]
    fn the_words_are_sorted_and_none_is_declared_already() {
        assert!(POSTGRES.windows(2).all(|pair| pair[0] < pair[1]));
        for word in POSTGRES {
            assert!(
                !is_declared(word) && Keyword::from_word(word).is_none(),
                "{word}"
            );
        }
    }

    #[test]
    fn every_keyword_has_one_class() {
        use super::{COLUMN_NAMES, NEEDS_AS, RESERVED, TYPES_AND_FUNCTIONS, UNRESERVED};
        let classes: [&[&str]; 4] = [&RESERVED, &TYPES_AND_FUNCTIONS, &COLUMN_NAMES, &UNRESERVED];
        for words in classes.into_iter().chain([&NEEDS_AS[..], &POSTGRES]) {
            assert!(words.windows(2).all(|pair| pair[0] < pair[1]));
        }
        let mut all = classes.concat();
        assert_eq!(all.len(), 499);
        for word in NEEDS_AS {
            assert!(all.contains(&word), "{word}");
        }
        for word in POSTGRES {
            assert!(!all.contains(&word), "{word}");
        }
        all.sort_unstable();
        assert!(all.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
