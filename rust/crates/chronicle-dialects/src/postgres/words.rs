//! The words Postgres's own constructs read that `ansi` does not declare. They are non-reserved:
//! each is a keyword where a construct reads it and a name everywhere else.

use crate::ansi::words::{contains, is_declared, same};
use chronicle_authoring::operator_form::Word;
use chronicle_authoring::spec::Terminal;
use chronicle_authoring::{DialectBuilder, Keyword};

/// Sorted and unique; none is a word of `ansi`.
const POSTGRES: [&str; 61] = [
    "AGGREGATE",
    "ANALYZE",
    "ATTACH",
    "CACHE",
    "COMMENT",
    "CONCURRENTLY",
    "CONVERSION",
    "COST",
    "CSV",
    "DATABASE",
    "DELIMITER",
    "DEPENDS",
    "DO",
    "ENUM",
    "EVENT",
    "EXPLAIN",
    "EXTENSION",
    "FORCE",
    "FUNCTIONS",
    "HEADER",
    "IMMUTABLE",
    "INCLUDE",
    "INHERIT",
    "LEAKPROOF",
    "LOGGED",
    "MAINTAIN",
    "OFF",
    "OWNED",
    "OWNER",
    "PARALLEL",
    "PERMISSIVE",
    "POLICY",
    "PREPARED",
    "PROCEDURAL",
    "PROCEDURES",
    "PROGRAM",
    "QUOTE",
    "RESET",
    "RESTRICTED",
    "RESTRICTIVE",
    "ROUTINES",
    "RULE",
    "SAFE",
    "SEQUENCES",
    "SERVER",
    "SETOF",
    "SNAPSHOT",
    "STABLE",
    "STATISTICS",
    "STDIN",
    "STDOUT",
    "STRICT",
    "SUPPORT",
    "TABLES",
    "TABLESPACE",
    "UNLOGGED",
    "UNSAFE",
    "VARIADIC",
    "VERBOSE",
    "VERSION",
    "VOLATILE",
];

/// Declare them.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    builder.non_reserved(POSTGRES.map(Word::other))
}

/// The terminal of a word that Postgres or `ansi` declares, or that SQL:2023 reserves, in a
/// constant.
///
/// # Panics
/// If no one declares it: checked while the program compiles, since `word!` and `words!` put it in
/// a `static`.
pub(super) const fn terminal(text: &'static str) -> Terminal {
    let mut index = 0;
    while index < Keyword::ALL.len() {
        if same(Keyword::ALL[index].as_str().as_bytes(), text.as_bytes()) {
            return Terminal::Word(Word::Keyword(Keyword::ALL[index]));
        }
        index += 1;
    }
    assert!(
        is_declared(text) || contains(&POSTGRES, text),
        "no one declares this word: see `postgres::words`"
    );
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
}
