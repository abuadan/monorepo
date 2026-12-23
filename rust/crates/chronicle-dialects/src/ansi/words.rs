//! `ansi`'s words: the reserved words of SQL:2023 (every [`Keyword`]), its non-reserved words, the
//! few words outside the standard that `ansi`'s forms need, which of them cannot be bare names
//! (D82), and which are a value (D73).

use super::non_reserved::NON_RESERVED;
use super::word;
use chronicle_authoring::NamePlaces;
use chronicle_authoring::operator_form::Word;
use chronicle_authoring::{DialectBuilder, Keyword, KeywordClass, LiteralMeaning};

/// The words `ansi` blocks as bare names, because a clause or statement begins with them (D82).
///
/// This is deliberately smaller than the 376-word SQL reserved list: `date`, `user` and `value` are
/// reserved there but are accepted as names here. A dialect that wants more calls `reserve`, and
/// checking the full list is a lint rule (M26). See chronicle/decisions.md.
const NAME_RESERVED: [Keyword; 31] = [
    Keyword::All,
    Keyword::Alter,
    Keyword::As,
    Keyword::Case,
    Keyword::Create,
    Keyword::Delete,
    Keyword::Distinct,
    Keyword::Drop,
    Keyword::Else,
    Keyword::End,
    Keyword::Except,
    Keyword::From,
    Keyword::Group,
    Keyword::Having,
    Keyword::Insert,
    Keyword::Intersect,
    Keyword::Into,
    Keyword::Join,
    Keyword::On,
    Keyword::Order,
    Keyword::Recursive,
    Keyword::Select,
    Keyword::Set,
    Keyword::Then,
    Keyword::Union,
    Keyword::Update,
    Keyword::Using,
    Keyword::Values,
    Keyword::When,
    Keyword::Where,
    Keyword::With,
];

/// Words SQL:2023 does not have that `ansi`'s forms need, each with the forms that do. `ansi`
/// declares every word its hooks name, and `word!` accepts no other; type spellings are in
/// `types.rs`.
const OUTSIDE_THE_STANDARD: [&str; 12] = [
    // `DATETIME '...'` (`TypedLiteral`).
    "DATETIME",
    // `IF [NOT] EXISTS` (`Create`, `Drop`, `AlterTable`).
    "IF",
    // `DROP INDEX` (`Drop`).
    "INDEX",
    // The `LIMIT` clause (`Limit`).
    "LIMIT",
    // `AS [NOT] MATERIALIZED (...)` in a `WITH` (`Query`).
    "MATERIALIZED",
    // `INTERVAL '1' QUARTER` (`Interval`).
    "QUARTER",
    // `ALTER TABLE ... RENAME` (`AlterTable`).
    "RENAME",
    // `CREATE OR REPLACE` (`Create`).
    "REPLACE",
    // `STRUCT(...)` (`StructLiteral`).
    "STRUCT",
    // `WHEN NOT MATCHED BY TARGET` (`Merge`).
    "TARGET",
    // `CREATE TEMP TABLE` (`Create`).
    "TEMP",
    // `INTERVAL '1' WEEK` (`Interval`).
    "WEEK",
];

/// Whether `text` is one of `ansi`'s words that is no [`Keyword`], in a constant: `word!` asks it.
pub(crate) const fn is_declared(text: &str) -> bool {
    contains(&NON_RESERVED, text) || contains(&OUTSIDE_THE_STANDARD, text)
}

pub(crate) const fn contains(words: &[&str], text: &str) -> bool {
    let mut index = 0;
    while index < words.len() {
        if same(words[index].as_bytes(), text.as_bytes()) {
            return true;
        }
        index += 1;
    }
    false
}

pub(crate) const fn same(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// Declare every word with its class and whether it can be a name. They are `ansi`'s explicit
/// word data, not a fallback (D82).
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    let other = NON_RESERVED.iter().chain(&OUTSIDE_THE_STANDARD);
    let builder = builder.non_reserved(other.map(|word| Word::other(word)));
    Keyword::iter().fold(builder, |builder, keyword| {
        let as_name = if NAME_RESERVED.contains(&keyword) {
            NamePlaces::NOWHERE
        } else {
            NamePlaces::ANYWHERE
        };
        builder.word(keyword, KeywordClass::Reserved, as_name)
    })
}

/// The functions SQL:2023 calls without brackets. `USER` and `VALUE` are values of the standard too,
/// but both may be names here (D82), so they stay columns.
const BARE_CALLS: [Keyword; 12] = [
    Keyword::CurrentDate,
    Keyword::CurrentTime,
    Keyword::CurrentTimestamp,
    Keyword::Localtime,
    Keyword::Localtimestamp,
    Keyword::CurrentUser,
    Keyword::SessionUser,
    Keyword::SystemUser,
    Keyword::CurrentRole,
    Keyword::CurrentCatalog,
    Keyword::CurrentSchema,
    Keyword::CurrentPath,
];

/// Declare the words that are a value and not a name (D73). `UNKNOWN` is none of them: it is a word
/// of `IS UNKNOWN` alone.
pub(super) fn declare_literal_words(builder: DialectBuilder) -> DialectBuilder {
    builder
        .literal_words(LiteralMeaning::Null, [Keyword::Null])
        .literal_words(LiteralMeaning::True, [Keyword::True])
        .literal_words(LiteralMeaning::False, [Keyword::False])
        .literal_words(LiteralMeaning::Call, BARE_CALLS)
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

#[cfg(test)]
mod tests {
    use super::{NON_RESERVED, is_declared};
    use crate::ansi;
    use chronicle_authoring::{Keyword, KeywordClass};

    #[test]
    fn the_non_reserved_words_are_those_of_sql_2023_sorted_and_none_is_reserved() {
        assert_eq!(NON_RESERVED.len(), 257);
        assert!(NON_RESERVED.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            NON_RESERVED
                .iter()
                .all(|word| Keyword::from_word(word).is_none())
        );
    }

    /// The words of the forms the standard lacks (`IF EXISTS`, `RENAME`, `INTERVAL '1' WEEK`):
    /// `ansi` declares them all, those a form begins with and those it reads later.
    #[test]
    fn every_word_outside_the_standard_that_a_hook_reads_is_declared() {
        let ansi = ansi::dialect();
        for word in [
            "DATETIME",
            "IF",
            "INDEX",
            "LIMIT",
            "MATERIALIZED",
            "QUARTER",
            "RENAME",
            "REPLACE",
            "STRUCT",
            "TARGET",
            "TEMP",
            "WEEK",
        ] {
            assert_eq!(
                ansi.words().keyword_class(word),
                Some(KeywordClass::NonReserved),
                "{word}"
            );
            assert!(!ansi.words().is_reserved_as_name(word), "{word}");
        }
    }

    /// `word!` refuses such a word while the program compiles, so no hook can read one.
    #[test]
    fn a_hook_cannot_name_a_word_ansi_does_not_declare() {
        assert!(is_declared("ASC") && is_declared("WEEK"));
        assert!(!is_declared("XMLSCHEMA") && !is_declared("QUALIFY") && !is_declared("WEE"));
    }

    #[test]
    fn a_word_sql_2023_does_not_have_is_not_declared() {
        let ansi = ansi::dialect();
        for word in ["XMLSCHEMA", "DESCRIBE_NAME", "FILE", "ID", "OFF", "YES"] {
            assert!(!ansi.words().is_declared(word), "{word}");
        }
    }
}
