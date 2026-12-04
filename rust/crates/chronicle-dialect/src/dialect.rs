//! A SQL dialect as data: which words are keywords, which words cannot be names, and which
//! punctuation glues to a following word.
//!
//! A [`Dialect`] is built with [`Dialect::builder`], which starts from the standard baseline (or any
//! other dialect, with [`DialectBuilder::extends`]) and states only the differences:
//!
//! ```
//! use chronicle_dialect::{Dialect, KeywordClass};
//!
//! let acme = Dialect::builder("acme")
//!     .extends(Dialect::standard())
//!     .reserve(["QUALIFY"])       // a new reserved word
//!     .unreserve(["USER"])        // a standard word this dialect allows as a name
//!     .parameter_prefix("@")      // `@stage` is one token
//!     .build()?;
//!
//! assert_eq!(acme.keyword_class("qualify"), Some(KeywordClass::Reserved));
//! assert!(!acme.is_reserved_as_name("user"));
//! # Ok::<(), chronicle_dialect::DialectError>(())
//! ```
//!
//! `build` validates, so a typo fails when the dialect is constructed, not in the middle of a parse.

use crate::keywords::{self, KeywordClass};
use std::{collections::BTreeMap, error::Error, fmt, str::FromStr, sync::Arc, sync::LazyLock};

/// Words a name can never be, because a clause or statement begins with them. A dialect adds its own
/// reserved words to this set and can remove words from it with [`DialectBuilder::unreserve`].
///
/// This is deliberately smaller than the 376-word SQL reserved list: `date`, `user` and `value` are
/// reserved there but are accepted as names here. Whether to follow the full list is an open
/// decision (plan-implementation.md W4).
const NAME_RESERVED: &[&str] = &[
    "ALL",
    "ALTER",
    "AS",
    "CREATE",
    "DELETE",
    "DISTINCT",
    "DROP",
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
    "SELECT",
    "SET",
    "UNION",
    "UPDATE",
    "USING",
    "VALUES",
    "WHERE",
    "WITH",
];

/// How a dialect treats one word, overriding the standard baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WordRule {
    class: Option<KeywordClass>,
    reserved_as_name: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct DialectConfig {
    name: Box<str>,
    /// Overrides of the standard baseline, keyed by upper-case spelling.
    words: BTreeMap<Box<str>, WordRule>,
    /// Punctuation that glues to an immediately following word into one token, such as `@`.
    word_prefixes: Vec<Box<str>>,
}

/// A SQL dialect. Cheap to clone (it is reference counted) and `Send + Sync`.
#[derive(Clone, PartialEq, Eq)]
pub struct Dialect(Arc<DialectConfig>);

impl Dialect {
    pub fn builder(name: &str) -> DialectBuilder {
        DialectBuilder {
            name: name.to_owned(),
            base: None,
            reserve: Vec::new(),
            non_reserved: Vec::new(),
            unreserve: Vec::new(),
            prefixes: Vec::new(),
        }
    }

    /// The SQL standard baseline.
    pub fn standard() -> Self {
        static STANDARD: LazyLock<Dialect> = LazyLock::new(|| {
            Dialect(Arc::new(DialectConfig {
                name: "standard".into(),
                words: BTreeMap::new(),
                word_prefixes: Vec::new(),
            }))
        });
        STANDARD.clone()
    }

    /// A small wiring example, not a claim of Snowflake support: it reserves `QUALIFY` and lets `@`
    /// begin a stage reference.
    pub fn snowflake_poc() -> Self {
        static SNOWFLAKE_POC: LazyLock<Dialect> = LazyLock::new(|| {
            Dialect::builder("snowflake-poc")
                .extends(Dialect::standard())
                .reserve(["QUALIFY"])
                .parameter_prefix("@")
                .build()
                .unwrap_or_else(|error| unreachable!("built-in dialect is valid: {error}"))
        });
        SNOWFLAKE_POC.clone()
    }

    /// The names [`FromStr`] accepts.
    pub const fn known_names() -> &'static [&'static str] {
        &["standard", "snowflake-poc"]
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    fn rule(&self, word: &str) -> Option<WordRule> {
        self.0
            .words
            .iter()
            .find(|(spelling, _)| spelling.eq_ignore_ascii_case(word))
            .map(|(_, rule)| *rule)
    }

    /// How this dialect classifies `word` (ASCII case-insensitive): `Reserved` and `NonReserved`
    /// words are keywords, anything else is `None`.
    pub fn keyword_class(&self, word: &str) -> Option<KeywordClass> {
        match self.rule(word) {
            Some(rule) => rule.class,
            None => keywords::classify(word),
        }
    }

    /// Whether `word`, written unquoted, cannot be used as a name in this dialect.
    pub fn is_reserved_as_name(&self, word: &str) -> bool {
        match self.rule(word) {
            Some(rule) => rule.reserved_as_name,
            None => NAME_RESERVED
                .iter()
                .any(|reserved| word.eq_ignore_ascii_case(reserved)),
        }
    }

    /// Whether `text` is a punctuation prefix that glues to a following word (such as `@`).
    pub fn is_word_prefix(&self, text: &str) -> bool {
        self.0
            .word_prefixes
            .iter()
            .any(|prefix| prefix.as_ref() == text)
    }

    /// The prefixes that glue to a following word.
    pub fn word_prefixes(&self) -> impl Iterator<Item = &str> {
        self.0.word_prefixes.iter().map(AsRef::as_ref)
    }
}

impl fmt::Debug for Dialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Dialect({})", self.name())
    }
}

impl fmt::Display for Dialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Default for Dialect {
    fn default() -> Self {
        Self::standard()
    }
}

/// The name given to [`Dialect::from_str`] is not a built-in dialect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownDialect {
    pub name: String,
    pub known: &'static [&'static str],
}

impl fmt::Display for UnknownDialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown dialect `{}`; expected one of: {}",
            self.name,
            self.known.join(", ")
        )
    }
}

impl Error for UnknownDialect {}

impl FromStr for Dialect {
    type Err = UnknownDialect;

    fn from_str(name: &str) -> Result<Self, UnknownDialect> {
        match name.to_ascii_lowercase().as_str() {
            "standard" => Ok(Self::standard()),
            "snowflake-poc" => Ok(Self::snowflake_poc()),
            _ => Err(UnknownDialect {
                name: name.to_owned(),
                known: Self::known_names(),
            }),
        }
    }
}

/// Why a dialect could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialectError {
    EmptyName,
    /// Not a valid keyword spelling: letters, digits, `_` and `-`, starting with a letter.
    InvalidWord {
        word: String,
    },
    /// Listed more than once across `reserve`, `non_reserved` and `unreserve`.
    ConflictingWord {
        word: String,
    },
    /// A word prefix must be one ASCII punctuation character.
    InvalidPrefix {
        prefix: String,
    },
}

impl fmt::Display for DialectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => f.write_str("a dialect needs a name"),
            Self::InvalidWord { word } => write!(
                f,
                "`{word}` is not a valid keyword spelling (letters, digits, `_` and `-`, starting with a letter)"
            ),
            Self::ConflictingWord { word } => write!(
                f,
                "`{word}` is listed more than once across reserve, non_reserved and unreserve"
            ),
            Self::InvalidPrefix { prefix } => write!(
                f,
                "`{prefix}` is not a valid word prefix (one ASCII punctuation character)"
            ),
        }
    }
}

impl Error for DialectError {}

/// Builds a [`Dialect`] from a base and a list of differences.
#[must_use]
#[derive(Debug, Clone)]
pub struct DialectBuilder {
    name: String,
    base: Option<Dialect>,
    reserve: Vec<String>,
    non_reserved: Vec<String>,
    unreserve: Vec<String>,
    prefixes: Vec<String>,
}

impl DialectBuilder {
    /// Start from `base` instead of the standard baseline. Its words and prefixes are inherited.
    pub fn extends(mut self, base: Dialect) -> Self {
        self.base = Some(base);
        self
    }

    /// Words that are reserved keywords in this dialect and cannot be names.
    pub fn reserve<I, S>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.reserve
            .extend(words.into_iter().map(|word| word.as_ref().to_owned()));
        self
    }

    /// Words that are keywords in this dialect but can still be used as names.
    pub fn non_reserved<I, S>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.non_reserved
            .extend(words.into_iter().map(|word| word.as_ref().to_owned()));
        self
    }

    /// Words that this dialect allows as names even though the base does not.
    pub fn unreserve<I, S>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.unreserve
            .extend(words.into_iter().map(|word| word.as_ref().to_owned()));
        self
    }

    /// One ASCII punctuation character that glues to an immediately following word into a single
    /// token, such as `@` in `@stage`. Only characters the scanner leaves as generic punctuation
    /// take effect until the lexical options of plan W10 exist.
    pub fn parameter_prefix(mut self, prefix: &str) -> Self {
        self.prefixes.push(prefix.to_owned());
        self
    }

    pub fn build(self) -> Result<Dialect, DialectError> {
        if self.name.trim().is_empty() {
            return Err(DialectError::EmptyName);
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut normalized = |words: &[String]| -> Result<Vec<Box<str>>, DialectError> {
            words
                .iter()
                .map(|word| {
                    let upper = word.to_ascii_uppercase();
                    if !is_valid_word(&upper) {
                        return Err(DialectError::InvalidWord { word: word.clone() });
                    }
                    if !seen.insert(upper.clone()) {
                        return Err(DialectError::ConflictingWord { word: word.clone() });
                    }
                    Ok(upper.into_boxed_str())
                })
                .collect()
        };
        let reserve = normalized(&self.reserve)?;
        let non_reserved = normalized(&self.non_reserved)?;
        let unreserve = normalized(&self.unreserve)?;

        let base = self.base.unwrap_or_else(Dialect::standard);
        let mut words = base.0.words.clone();
        let mut word_prefixes = base.0.word_prefixes.clone();

        for word in reserve {
            words.insert(
                word,
                WordRule {
                    class: Some(KeywordClass::Reserved),
                    reserved_as_name: true,
                },
            );
        }
        for word in non_reserved {
            words.insert(
                word,
                WordRule {
                    class: Some(KeywordClass::NonReserved),
                    reserved_as_name: false,
                },
            );
        }
        for word in unreserve {
            // Keeps whatever the base says the word is; only its use as a name changes.
            let class = match words.get(&word) {
                Some(rule) => rule.class,
                None => keywords::classify(&word),
            };
            words.insert(
                word,
                WordRule {
                    class,
                    reserved_as_name: false,
                },
            );
        }
        for prefix in self.prefixes {
            let mut chars = prefix.chars();
            let valid = matches!((chars.next(), chars.next()), (Some(ch), None) if ch.is_ascii_punctuation());
            if !valid {
                return Err(DialectError::InvalidPrefix { prefix });
            }
            if !word_prefixes.iter().any(|existing| **existing == *prefix) {
                word_prefixes.push(prefix.into_boxed_str());
            }
        }

        Ok(Dialect(Arc::new(DialectConfig {
            name: self.name.into_boxed_str(),
            words,
            word_prefixes,
        })))
    }
}

fn is_valid_word(word: &str) -> bool {
    word.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && word
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_baseline_matches_the_keyword_tables() {
        let standard = Dialect::standard();
        assert_eq!(standard.name(), "standard");
        assert_eq!(
            standard.keyword_class("select"),
            Some(KeywordClass::Reserved)
        );
        assert_eq!(
            standard.keyword_class("ABSOLUTE"),
            Some(KeywordClass::NonReserved)
        );
        assert_eq!(standard.keyword_class("qualify"), None);
        assert_eq!(standard.keyword_class("frobnicate"), None);
        assert!(standard.is_reserved_as_name("From"));
        // Reserved in SQL:2023 but allowed as a name here, as before.
        assert_eq!(standard.keyword_class("date"), Some(KeywordClass::Reserved));
        assert!(!standard.is_reserved_as_name("date"));
        assert!(!standard.is_reserved_as_name("qualify"));
        assert_eq!(standard.word_prefixes().count(), 0);
    }

    #[test]
    fn the_snowflake_poc_is_built_with_the_public_builder() {
        let poc = Dialect::snowflake_poc();
        assert_eq!(poc.name(), "snowflake-poc");
        assert_eq!(poc.keyword_class("qualify"), Some(KeywordClass::Reserved));
        assert!(poc.is_reserved_as_name("QUALIFY"));
        assert!(poc.is_word_prefix("@"));
        assert!(!poc.is_word_prefix("#"));
        // Inherits the baseline.
        assert_eq!(poc.keyword_class("select"), Some(KeywordClass::Reserved));
        assert_ne!(poc, Dialect::standard());
    }

    #[test]
    fn a_dialect_states_only_its_differences() {
        let acme = Dialect::builder("acme")
            .reserve(["sample"])
            .non_reserved(["Vector"])
            .unreserve(["set", "user"])
            .parameter_prefix("@")
            .build()
            .unwrap();
        assert_eq!(acme.keyword_class("SAMPLE"), Some(KeywordClass::Reserved));
        assert!(acme.is_reserved_as_name("sample"));
        assert_eq!(
            acme.keyword_class("vector"),
            Some(KeywordClass::NonReserved)
        );
        assert!(!acme.is_reserved_as_name("vector"));
        // `SET` stays a keyword but may be a name; `USER` is untouched apart from that.
        assert_eq!(acme.keyword_class("set"), Some(KeywordClass::Reserved));
        assert!(!acme.is_reserved_as_name("SET"));
        assert_eq!(acme.keyword_class("user"), Some(KeywordClass::Reserved));
        assert!(!acme.is_reserved_as_name("user"));
        assert_eq!(acme.word_prefixes().collect::<Vec<_>>(), ["@"]);
        // Everything else is the baseline.
        assert!(acme.is_reserved_as_name("select"));
        assert_eq!(acme.keyword_class("qualify"), None);
    }

    #[test]
    fn extends_inherits_a_base_and_later_layers_win() {
        let base = Dialect::builder("base")
            .reserve(["QUALIFY"])
            .parameter_prefix("@")
            .build()
            .unwrap();
        let derived = Dialect::builder("derived")
            .extends(base.clone())
            .unreserve(["qualify"])
            .parameter_prefix("#")
            .build()
            .unwrap();
        assert!(base.is_reserved_as_name("qualify"));
        assert!(!derived.is_reserved_as_name("qualify"));
        assert_eq!(
            derived.keyword_class("qualify"),
            Some(KeywordClass::Reserved)
        );
        assert_eq!(derived.word_prefixes().collect::<Vec<_>>(), ["@", "#"]);
    }

    #[test]
    fn build_rejects_mistakes_with_a_message_that_names_them() {
        let err = |builder: DialectBuilder| builder.build().unwrap_err();
        assert_eq!(err(Dialect::builder("  ")), DialectError::EmptyName);
        assert_eq!(
            err(Dialect::builder("x").reserve(["not a word"])),
            DialectError::InvalidWord {
                word: "not a word".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x").reserve(["1abc"])),
            DialectError::InvalidWord {
                word: "1abc".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x")
                .reserve(["SAMPLE"])
                .unreserve(["sample"])),
            DialectError::ConflictingWord {
                word: "sample".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x").reserve(["A", "a"])),
            DialectError::ConflictingWord { word: "a".into() }
        );
        for bad in ["", "@@", "a", " ", "é"] {
            assert_eq!(
                err(Dialect::builder("x").parameter_prefix(bad)),
                DialectError::InvalidPrefix { prefix: bad.into() },
                "{bad:?}"
            );
        }
        assert!(
            DialectError::ConflictingWord { word: "w".into() }
                .to_string()
                .contains("`w`")
        );
    }

    #[test]
    fn dialects_parse_from_a_name_and_print_it_back() {
        for name in Dialect::known_names() {
            let dialect: Dialect = name.parse().unwrap();
            assert_eq!(dialect.to_string(), *name);
        }
        assert_eq!("STANDARD".parse::<Dialect>().unwrap(), Dialect::standard());
        let error = "oracle".parse::<Dialect>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "unknown dialect `oracle`; expected one of: standard, snowflake-poc"
        );
        assert_eq!(Dialect::default(), Dialect::standard());
    }

    #[test]
    fn a_dialect_is_cheap_to_clone_and_crosses_threads() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<Dialect>();
        assert_send_sync::<DialectBuilder>();
        assert_send_sync::<DialectError>();
        assert_send_sync::<UnknownDialect>();
        let dialect = Dialect::snowflake_poc();
        let name = std::thread::spawn({
            let dialect = dialect.clone();
            move || dialect.name().to_owned()
        })
        .join()
        .unwrap();
        assert_eq!(name, "snowflake-poc");
    }
}
