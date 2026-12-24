//! The lexical choices a dialect declares (D91): every lexical fact outside the common lexical set.
//!
//! There are no defaults. [`LexicalConfig`] has no `Default`, and every field is public, so a
//! dialect writes the whole value, and a new choice is a compile error in every dialect that writes
//! every field, as the built-in ones do, until it is stated. A dialect that copies another's value
//! with `..other` takes the other's new choices silently, so only examples and tests do that. Each choice is named for its behaviour, never for a dialect. Where a choice comes from,
//! the standard or a counted dialect, is recorded in the dialects' docs and tests, not here.

use crate::symbol::Symbol;
use std::fmt;

/// Every lexical choice a dialect makes beyond the common lexical set.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LexicalConfig {
    /// Symbols beyond the common set, such as `[` `]`, `:`, `?`, `{` `}`, `->` or `!=`. Where
    /// spellings overlap, the longest one at a point wins.
    pub symbols: Vec<Symbol>,
    /// The ways to quote an identifier, in order of preference (the first is what a fix suggests).
    pub identifier_quotes: Vec<IdentifierQuote>,
    /// What escapes a `'` inside an unprefixed `'..'` string besides `''`. A declared prefix carries
    /// its own rule.
    pub string_escapes: Escapes,
    /// Whether `'a'`, a separator with a newline, then `'b'` is one string, and which comments
    /// that separator may hold.
    pub string_continuation: StringContinuation,
    /// Prefixes that, written directly before a `'`, belong to the string: `N'..'`, `X'..'`,
    /// `U&'..'`. Each states what its content is and what escapes a quote in it.
    pub string_prefixes: Vec<StringPrefix>,
    /// Prefixes that, written directly before a `"`, belong to the quoted identifier: `U&"x"`.
    pub identifier_prefixes: Vec<IdentifierPrefix>,
    /// Whether `_charset'..'` is one string.
    pub charset_introducers: CharsetIntroducers,
    /// Whether `$tag$...$tag$` is a string.
    pub dollar_quotes: DollarQuotes,
    /// Whether `/* */` comments nest.
    pub block_comments: BlockComment,
    /// Whether `--` must be followed by whitespace to start a comment.
    pub line_comments: LineComment,
    /// Which characters are whitespace.
    pub whitespace: Whitespace,
    /// What `$` is when it starts no parameter or dollar-quoted string.
    pub dollar_sign: DollarSign,
    /// Which words are names.
    pub names: Names,
    /// Which number forms exist beyond `1`, `1.5` and `1.5E3`.
    pub numbers: NumberForms,
    /// Which parameter placeholders exist.
    pub parameters: ParameterStyles,
    /// Word prefixes: a symbol written directly before a word (no gap, no trivia) that makes the
    /// two one `PrefixedWord` token, as `@` makes `@stage` one token. A word prefix applies
    /// everywhere in the text, so a dialect declares one only where the spelling can mean nothing
    /// else (D91). Where two prefixes match, the longer wins. A prefix with no word directly after
    /// it is a symbol only if `symbols` declares it.
    pub word_prefixes: Vec<Symbol>,
}

impl LexicalConfig {
    pub fn has_quote(&self, quote: IdentifierQuote) -> bool {
        self.identifier_quotes.contains(&quote)
    }

    /// The first reason this configuration cannot be lexed as declared, in declaration order.
    fn check(&self) -> Result<(), LexicalConfigError> {
        let bracket = IdentifierQuote::Bracket;
        if self.has_quote(bracket)
            && let Some(symbol) = self
                .symbols
                .iter()
                .find(|symbol| symbol.text().starts_with(bracket.open()))
        {
            return Err(LexicalConfigError::BracketQuoteAndSymbol {
                symbol: symbol.clone(),
            });
        }
        for prefix in &self.word_prefixes {
            crate::scanner::word_prefix_conflict(prefix.text(), self).map_err(|conflict| {
                LexicalConfigError::InvalidWordPrefix {
                    prefix: prefix.clone(),
                    conflict,
                }
            })?;
        }
        Ok(())
    }

    /// Whether the dialect declares `symbol` (the common set is not declared: it is always there).
    /// Symbols are compared by spelling, as the scanner reads them, so `Symbol::custom("->")`
    /// and `Symbol::Arrow` are the same declaration.
    pub fn declares(&self, symbol: &Symbol) -> bool {
        self.symbols
            .iter()
            .any(|declared| declared.text() == symbol.text())
    }
}

/// A [`LexicalConfig`] that can be lexed as declared, which is the only kind a [`Lexer`] takes. It is
/// made by checking a declaration (`TryFrom`), and does not change after that.
///
/// [`Lexer`]: crate::Lexer
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CheckedLexicalConfig(LexicalConfig);

impl CheckedLexicalConfig {
    /// The choices as the dialect declared them.
    pub fn declared(&self) -> &LexicalConfig {
        &self.0
    }
}

impl TryFrom<LexicalConfig> for CheckedLexicalConfig {
    type Error = LexicalConfigError;

    fn try_from(config: LexicalConfig) -> Result<Self, LexicalConfigError> {
        config.check()?;
        Ok(Self(config))
    }
}

/// Why a lexical configuration cannot be lexed as declared ([`CheckedLexicalConfig`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexicalConfigError {
    /// A word prefix can never make a prefixed word, or would change how the common lexical set
    /// is read.
    InvalidWordPrefix {
        prefix: Symbol,
        conflict: WordPrefixConflict,
    },
    /// The dialect quotes names with `[ ]` and also declares a symbol that starts with `[`, so a
    /// `[` has two readings and nothing declared says which one is meant.
    BracketQuoteAndSymbol { symbol: Symbol },
}

impl fmt::Display for LexicalConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWordPrefix { prefix, conflict } => {
                write!(f, "`{}` cannot be a word prefix: {conflict}", prefix.text())
            }
            Self::BracketQuoteAndSymbol { symbol } => write!(
                f,
                "`{}` cannot be a symbol: the dialect also quotes names with `[ ]`, so `[` would have two readings",
                symbol.text()
            ),
        }
    }
}

impl std::error::Error for LexicalConfigError {}

/// Why a declared word prefix cannot work as one: the text it would glue is already read another
/// way, before word prefixes are tried, or the spelling is not the dialect's to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordPrefixConflict {
    /// The spelling is not a symbol ([`Symbol::custom`] rejects it).
    NotASymbol,
    /// The spelling is in the common lexical set, which no dialect changes (D91): `.` as a prefix
    /// would make `t.col` a name and a prefixed word.
    CommonSymbol,
    /// It starts a comment (`--`, `/*`).
    Comment,
    /// A parameter style the dialect declares reads it first (`?`, `:name`).
    Parameter,
    /// An identifier quote the dialect declares reads it first (`[`).
    IdentifierQuote,
}

impl fmt::Display for WordPrefixConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotASymbol => "it is not a symbol",
            Self::CommonSymbol => "it is in the common lexical set, which no dialect changes",
            Self::Comment => "it starts a comment",
            Self::Parameter => "a declared parameter style reads it first",
            Self::IdentifierQuote => "a declared identifier quote reads it first",
        })
    }
}

impl std::error::Error for WordPrefixConflict {}

/// A way to quote an identifier. A dialect declares the ones it has, and the scanner reads only
/// those: `"x"` is a quoted identifier only where `DoubleQuote` is declared, and `[` opens a quoted
/// identifier only where `Bracket` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IdentifierQuote {
    /// `"name"`.
    DoubleQuote,
    /// `` `name` ``.
    Backtick,
    /// `[name]`. A dialect that declares it declares no symbol that starts with `[`
    /// ([`LexicalConfigError::BracketQuoteAndSymbol`]).
    Bracket,
}

impl IdentifierQuote {
    pub const fn open(self) -> char {
        match self {
            Self::DoubleQuote => '"',
            Self::Backtick => '`',
            Self::Bracket => '[',
        }
    }

    pub const fn close(self) -> char {
        match self {
            Self::DoubleQuote => '"',
            Self::Backtick => '`',
            Self::Bracket => ']',
        }
    }

    /// `name` quoted this way, with a closing character inside the name doubled.
    pub fn quote(self, name: &str) -> String {
        let close = self.close();
        let escaped = name.replace(close, &format!("{close}{close}"));
        format!("{}{escaped}{close}", self.open())
    }
}

/// What escapes a closer inside a `'..'` string, so it does not end it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Escapes {
    /// Only a doubled closer: `'it''s'`.
    Doubled,
    /// A doubled closer, or a backslash before any character: `'it\'s'`.
    DoubledOrBackslash,
}

/// Whether a string continues across a newline, and across which comments. In every form the
/// separator between two parts holds a newline, and only a part that closes is joined: `'a'`, a
/// newline, then an unclosed `'b` is two tokens. The joined token covers the separator, comments
/// included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringContinuation {
    /// `'a'` and `'b'` are two strings, whatever separates them.
    Absent,
    /// `'a'`, whitespace that holds a newline, then `'b'` is one string token. A comment between
    /// the parts ends it.
    AcrossWhitespace,
    /// As [`Self::AcrossWhitespace`], and the separator may also hold `--` comments.
    AcrossLineComments,
    /// As [`Self::AcrossWhitespace`], and the separator may also hold `--` and `/* */` comments.
    AcrossComments,
}

/// Whether `_charset'..'` is one string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CharsetIntroducers {
    /// `_utf8'x'` is the word `_utf8` then the string `'x'`.
    Absent,
    /// `_` and a character-set name (an ASCII letter, then ASCII letters, digits and `_`),
    /// directly before a `'`, belong to the string.
    Present,
}

/// What `$tag$ ... $tag$` (and `$$ ... $$`) is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DollarQuotes {
    /// Not a string.
    Absent,
    /// A string with no escapes, closed by the next appearance of its delimiter. The tag is empty
    /// or a name, without `$`, under the dialect's [`Names`].
    Strings,
}

/// Whether bracketed comments nest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockComment {
    /// The first `*/` ends the comment.
    Flat,
    /// `/* a /* b */ c */` is one comment.
    Nested,
}

/// What `--` must be followed by to start a comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineComment {
    /// `--` always starts a comment: `5--3` is `5` and a comment.
    AnyFollower,
    /// `--` starts a comment only before whitespace, a control character or the end of the input:
    /// `5--3` is `5 - -3`.
    NeedsSpace,
}

/// Which characters are whitespace. ASCII space, tab, newline, carriage return and form feed are
/// whitespace in every dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Whitespace {
    /// Only ASCII whitespace. Other spaces, such as U+00A0, are word characters.
    Ascii,
    /// Every character with the Unicode `White_Space` property.
    Unicode,
}

/// What `$` is outside a parameter or a dollar-quoted string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DollarSign {
    /// A word character: `a$b` is one word. A word cannot start with it.
    WordCharacter,
    /// A token of its own: `a$b` is `a` `$` `b`.
    Symbol,
}

/// Which words are names. A name that starts with an ASCII letter and continues with ASCII
/// letters, digits and `_` is a name in every dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Names {
    /// Which non-ASCII characters a name may hold.
    pub repertoire: Repertoire,
    /// Whether a name may start with `_`.
    pub leading_underscore: LeadingUnderscore,
}

/// Which non-ASCII characters a name may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Repertoire {
    /// None: `café` is a malformed word.
    Ascii,
    /// The standard's: a name starts with a character of general category Lu, Ll, Lt, Lm, Lo or
    /// Nl, and continues with those, U+00B7, Mn, Mc, Nd, Pc or Cf.
    UnicodeStandard,
    /// Every non-ASCII character that is not whitespace, anywhere in a name.
    AnyNonAscii,
}

/// Whether a name may start with `_`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeadingUnderscore {
    Allowed,
    /// `_x` is a malformed word.
    Rejected,
}

/// The number forms beyond `1`, `1.5` and `1.5E3`, and what a digit-led run that is no number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NumberForms {
    /// Whether `.5` is a number.
    pub leading_point: PointNumbers,
    /// Whether `5.` is a number.
    pub trailing_point: PointNumbers,
    /// Which `0x`, `0o` and `0b` integers exist.
    pub radix_integers: RadixIntegers,
    /// Whether `_` may stand between digits: `1_000`.
    pub digit_separators: DigitSeparators,
    /// Whether a large-object length such as `10K` is one token.
    pub length_multipliers: LengthMultipliers,
    /// What a run that starts with a digit but is no number is (`1abc`).
    pub digit_led_run: DigitLedRun,
}

/// Whether a number may start (`.5`) or end (`5.`) with its point.
///
/// One extent rule applies wherever a form is declared: a number takes a trailing `.` only if the
/// next character is not another `.`, so `1..2` is `1` `..` `2`; and a `.` starts a number only if
/// it does not directly follow a name, quote, `)`, `]` or digit, so `t.5` is `t` `.` `5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointNumbers {
    /// The point is a `.` token of its own.
    Separate,
    /// The point belongs to the number.
    Number,
}

/// Which integers with a radix prefix exist. The prefix's letter may be either case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RadixIntegers {
    Absent,
    /// `0x1F` only.
    Hex,
    /// `0x1F`, `0o17` and `0b101`.
    HexOctalBinary,
}

/// Whether `_` may stand between digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DigitSeparators {
    Absent,
    /// One `_` between two digits, or after a radix prefix: `1_000`, `0x_FF`.
    Underscore,
}

/// Whether a large-object length (`10K`, `2G`) is one token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LengthMultipliers {
    Absent,
    /// An unsigned integer directly followed by `K`, `M`, `G`, `T` or `P`, in either case.
    Present,
}

/// What a run that starts with a digit, or a number's `.`, but is no number is: `1abc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DigitLedRun {
    /// One malformed `Number` token over the whole run.
    Error,
    /// One word.
    Word,
    /// The number ends where the declared number forms end, and the rest is scanned again:
    /// `1abc` is `1` then `abc`, and `0x1F` without radix integers is `0` then `x1F`.
    NumberThenWord,
}

/// A parameter placeholder a dialect may declare. [`ParameterStyle`](crate::ParameterStyle) is what
/// one token turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeclaredParameter {
    /// `$1`, `$2`.
    DollarNumber,
    /// `:name`.
    ColonName,
    /// `?` and `?2`.
    QuestionMark,
}

impl DeclaredParameter {
    const ALL: [Self; 3] = [Self::DollarNumber, Self::ColonName, Self::QuestionMark];

    const fn bit(self) -> u8 {
        match self {
            Self::DollarNumber => 1,
            Self::ColonName => 1 << 1,
            Self::QuestionMark => 1 << 2,
        }
    }
}

/// The set of parameter placeholders the dialect has:
/// `ParameterStyles::from([DeclaredParameter::DollarNumber])`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParameterStyles(u8);

impl ParameterStyles {
    /// No placeholders.
    pub const NONE: Self = Self(0);

    pub const fn contains(self, parameter: DeclaredParameter) -> bool {
        self.0 & parameter.bit() != 0
    }
}

impl<const N: usize> From<[DeclaredParameter; N]> for ParameterStyles {
    fn from(parameters: [DeclaredParameter; N]) -> Self {
        Self(parameters.into_iter().fold(0, |set, p| set | p.bit()))
    }
}

impl fmt::Debug for ParameterStyles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let declared = DeclaredParameter::ALL.into_iter();
        f.debug_set()
            .entries(declared.filter(|parameter| self.contains(*parameter)))
            .finish()
    }
}

/// What a prefixed string's content is, which the parser checks the content against. Declared with
/// the prefix, never read from its spelling: a dialect that spells its hex prefix `Q` says so here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringContent {
    /// Characters: `N'..'`, `E'..'`.
    Text,
    /// Hexadecimal digits: `X'0F'`.
    Hex,
    /// Binary digits: `B'0101'`.
    Bits,
    /// Characters with Unicode escapes, whose escape character an optional `UESCAPE` clause after
    /// the string names: `U&'d\0061ta'`.
    UnicodeEscapes(SurrogatePairs),
}

/// Whether a high and then a low surrogate escape, such as `\D83D\DE00`, together name one
/// character. A surrogate escape outside such a pair names no character in any dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurrogatePairs {
    /// They name no character: each is an error.
    Rejected,
    /// They name one character, as in UTF-16: `\D83D\DE00` is U+1F600.
    OneCharacter,
}

/// What a prefixed quoted identifier's content is. Declared with the prefix, never read from its
/// spelling, as [`StringContent`] is for strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdentifierContent {
    /// Characters, as in an unprefixed quoted identifier.
    Text,
    /// Characters with Unicode escapes, whose escape character an optional `UESCAPE` clause after
    /// the name names: `U&"d\0061ta"`.
    UnicodeEscapes(SurrogatePairs),
}

/// Letters written directly before a quote, kept in the case written and compared without regard
/// to case: ASCII letters and digits, optionally ending in `&`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PrefixSpelling(Box<str>);

impl PrefixSpelling {
    fn new(text: &str) -> Result<Self, InvalidQuotePrefix> {
        let letters = text.strip_suffix('&').unwrap_or(text);
        if letters.is_empty() || !letters.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(InvalidQuotePrefix(text.to_owned()));
        }
        Ok(Self(text.into()))
    }
}

/// A prefix that makes a quote a prefixed string literal (`N'..'`, `X'..'`, `U&'..'`), with what
/// its content is and what escapes a quote inside it. Both are stated, with no default: a prefix
/// brings its own escape rule, and `string_escapes` is the rule for unprefixed strings only.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StringPrefix {
    spelling: PrefixSpelling,
    content: StringContent,
    escapes: Escapes,
}

/// A prefix of a quoted identifier that is empty or is not ASCII letters and digits with an optional
/// final `&`. For a string prefix, [`InvalidStringPrefix::Spelling`] says the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidQuotePrefix(pub String);

impl fmt::Display for InvalidQuotePrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` cannot be written before a quote as a prefix (ASCII letters and digits, optionally ending in `&`)",
            self.0
        )
    }
}

impl std::error::Error for InvalidQuotePrefix {}

/// Why a string prefix cannot be declared ([`StringPrefix::new`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidStringPrefix {
    /// The spelling is empty or is not ASCII letters and digits with an optional final `&`.
    Spelling(String),
    /// [`StringContent::UnicodeEscapes`] with [`Escapes::DoubledOrBackslash`]: a backslash would
    /// be both a quote escape and the default Unicode escape character, so `\'` has two readings.
    /// Neither the standard nor a counted dialect has the pair (SQL:2023 5.3 SR3, SR11).
    UnicodeEscapesWithBackslashQuotes { spelling: String },
}

impl From<InvalidQuotePrefix> for InvalidStringPrefix {
    fn from(InvalidQuotePrefix(spelling): InvalidQuotePrefix) -> Self {
        Self::Spelling(spelling)
    }
}

impl fmt::Display for InvalidStringPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spelling(spelling) => InvalidQuotePrefix(spelling.clone()).fmt(f),
            Self::UnicodeEscapesWithBackslashQuotes { spelling } => write!(
                f,
                "`{spelling}` cannot be a string prefix: `UnicodeEscapes` content cannot have `DoubledOrBackslash` escapes: a backslash would be both a quote escape and the default Unicode escape character"
            ),
        }
    }
}

impl std::error::Error for InvalidStringPrefix {}

impl StringPrefix {
    /// A prefix whose content and escape rule can be read together. A pair that nothing defines is
    /// refused, not given a meaning.
    pub fn new(
        spelling: &str,
        content: StringContent,
        escapes: Escapes,
    ) -> Result<Self, InvalidStringPrefix> {
        let prefix = Self {
            spelling: PrefixSpelling::new(spelling)?,
            content,
            escapes,
        };
        match (content, escapes) {
            (StringContent::UnicodeEscapes(_), Escapes::DoubledOrBackslash) => {
                Err(InvalidStringPrefix::UnicodeEscapesWithBackslashQuotes {
                    spelling: spelling.to_owned(),
                })
            }
            (
                StringContent::Text | StringContent::Hex | StringContent::Bits,
                Escapes::Doubled | Escapes::DoubledOrBackslash,
            )
            | (StringContent::UnicodeEscapes(_), Escapes::Doubled) => Ok(prefix),
        }
    }

    /// The prefix as declared.
    pub fn spelling(&self) -> &str {
        &self.spelling.0
    }

    /// What a string with this prefix holds.
    pub fn content(&self) -> StringContent {
        self.content
    }

    /// What escapes a quote inside a string with this prefix, besides a doubled quote.
    pub fn escapes(&self) -> Escapes {
        self.escapes
    }

    /// Whether `text` is this prefix, in any case.
    pub fn is(&self, text: &str) -> bool {
        self.spelling.0.eq_ignore_ascii_case(text)
    }
}

/// A prefix written directly before a `"` that makes it a prefixed quoted identifier (`U&"x"`),
/// with what its content is. The content is stated, with no default.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdentifierPrefix {
    spelling: PrefixSpelling,
    content: IdentifierContent,
}

impl IdentifierPrefix {
    pub fn new(spelling: &str, content: IdentifierContent) -> Result<Self, InvalidQuotePrefix> {
        Ok(Self {
            spelling: PrefixSpelling::new(spelling)?,
            content,
        })
    }

    /// The prefix as declared.
    pub fn spelling(&self) -> &str {
        &self.spelling.0
    }

    /// What a quoted identifier with this prefix holds.
    pub fn content(&self) -> IdentifierContent {
        self.content
    }

    /// Whether `text` is this prefix, in any case.
    pub fn is(&self, text: &str) -> bool {
        self.spelling.0.eq_ignore_ascii_case(text)
    }
}

#[cfg(test)]
mod tests {
    use crate::Symbol;

    #[test]
    fn a_declared_symbol_matches_by_spelling() {
        let mut config = crate::test_config();
        config.symbols = vec![Symbol::Arrow];
        assert!(config.declares(&Symbol::Custom("->".into())));
        assert!(config.declares(&Symbol::custom("->").unwrap()));
        assert!(!config.declares(&Symbol::LongArrow));
    }

    use super::{
        CheckedLexicalConfig, DeclaredParameter, Escapes, IdentifierContent, IdentifierPrefix,
        IdentifierQuote, InvalidQuotePrefix, InvalidStringPrefix, LexicalConfig,
        LexicalConfigError, ParameterStyles, StringContent, StringPrefix, SurrogatePairs,
        WordPrefixConflict,
    };

    // The messages of the conflicts. Exhaustive, so that a new variant does not compile until it
    // is handled here (conventions.md R11).

    fn word_prefix_message(conflict: WordPrefixConflict) -> &'static str {
        match conflict {
            WordPrefixConflict::NotASymbol => "it is not a symbol",
            WordPrefixConflict::CommonSymbol => {
                "it is in the common lexical set, which no dialect changes"
            }
            WordPrefixConflict::Comment => "it starts a comment",
            WordPrefixConflict::Parameter => "a declared parameter style reads it first",
            WordPrefixConflict::IdentifierQuote => "a declared identifier quote reads it first",
        }
    }

    #[test]
    fn a_conflict_is_an_error_that_says_what_is_wrong() {
        fn said(error: impl std::error::Error + Send + Sync + 'static) -> String {
            error.to_string()
        }
        for conflict in [
            WordPrefixConflict::NotASymbol,
            WordPrefixConflict::CommonSymbol,
            WordPrefixConflict::Comment,
            WordPrefixConflict::Parameter,
            WordPrefixConflict::IdentifierQuote,
        ] {
            assert_eq!(said(conflict), word_prefix_message(conflict));
        }
    }

    #[test]
    fn a_prefix_is_ascii_letters_and_digits_with_an_optional_final_ampersand() {
        let string = |text| StringPrefix::new(text, StringContent::Text, Escapes::Doubled);
        for valid in ["N", "x", "U&", "e2"] {
            assert!(string(valid).is_ok(), "{valid}");
            assert!(
                IdentifierPrefix::new(valid, IdentifierContent::Text).is_ok(),
                "{valid}"
            );
        }
        for invalid in ["", "&", "U&&", "&U", "é", "a b", "_x"] {
            // One mistake, so one error, whichever kind of quote the prefix is for.
            let error = InvalidQuotePrefix(invalid.to_owned());
            assert_eq!(string(invalid), Err(error.clone().into()));
            assert_eq!(
                IdentifierPrefix::new(invalid, IdentifierContent::Text),
                Err(error.clone())
            );
            assert_eq!(
                error.to_string(),
                format!(
                    "`{invalid}` cannot be written before a quote as a prefix (ASCII letters and digits, optionally ending in `&`)"
                )
            );
        }
        assert!(string("U&").unwrap().is("u&"));
    }

    /// Exhaustive, so that a new variant does not compile until it is handled here
    /// (conventions.md R11).
    fn config_message(error: &LexicalConfigError) -> &'static str {
        match error {
            LexicalConfigError::InvalidWordPrefix { .. } => {
                "`.` cannot be a word prefix: it is in the common lexical set, which no dialect changes"
            }
            LexicalConfigError::BracketQuoteAndSymbol { .. } => {
                "`[` cannot be a symbol: the dialect also quotes names with `[ ]`, so `[` would have two readings"
            }
        }
    }

    fn string_prefix_message(error: &InvalidStringPrefix) -> &'static str {
        match error {
            InvalidStringPrefix::Spelling(_) => {
                "`é` cannot be written before a quote as a prefix (ASCII letters and digits, optionally ending in `&`)"
            }
            InvalidStringPrefix::UnicodeEscapesWithBackslashQuotes { .. } => {
                "`UE` cannot be a string prefix: `UnicodeEscapes` content cannot have `DoubledOrBackslash` escapes: a backslash would be both a quote escape and the default Unicode escape character"
            }
        }
    }

    fn assert_error<E: std::error::Error + Clone + PartialEq + Eq + Send + Sync + 'static>() {}

    fn checked(config: LexicalConfig) -> Result<(), LexicalConfigError> {
        CheckedLexicalConfig::try_from(config).map(drop)
    }

    /// `[ ]` quotes names, beside `symbols`.
    fn quoting_with_brackets(symbols: Vec<Symbol>) -> LexicalConfig {
        LexicalConfig {
            symbols,
            identifier_quotes: vec![IdentifierQuote::DoubleQuote, IdentifierQuote::Bracket],
            ..crate::test_config()
        }
    }

    #[test]
    fn a_checked_config_keeps_the_declaration() {
        let config = CheckedLexicalConfig::try_from(crate::test_config()).unwrap();
        assert_eq!(config.declared(), &crate::test_config());
    }

    #[test]
    fn a_word_prefix_of_the_common_set_is_refused() {
        let error = checked(LexicalConfig {
            word_prefixes: vec![Symbol::Dot],
            ..crate::test_config()
        })
        .unwrap_err();
        assert_eq!(
            error,
            LexicalConfigError::InvalidWordPrefix {
                prefix: Symbol::Dot,
                conflict: WordPrefixConflict::CommonSymbol,
            }
        );
        assert_eq!(error.to_string(), config_message(&error));
        assert_error::<LexicalConfigError>();
    }

    #[test]
    fn a_symbol_that_starts_with_a_bracket_is_refused_beside_bracket_quotes() {
        let error = checked(quoting_with_brackets(vec![Symbol::LBracket])).unwrap_err();
        assert_eq!(error.to_string(), config_message(&error));
        // However the symbol is written: `Symbol::Custom` can hold any spelling.
        for symbol in [Symbol::LBracket, Symbol::Custom("[<".into())] {
            assert_eq!(
                checked(quoting_with_brackets(vec![Symbol::Arrow, symbol.clone()])),
                Err(LexicalConfigError::BracketQuoteAndSymbol { symbol })
            );
        }
    }

    #[test]
    fn brackets_may_be_quotes_alone_or_symbols_alone() {
        assert_eq!(checked(quoting_with_brackets(vec![Symbol::Arrow])), Ok(()));
        let symbols_alone = LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote],
            ..quoting_with_brackets(vec![Symbol::LBracket, Symbol::RBracket])
        };
        assert_eq!(checked(symbols_alone), Ok(()));
    }

    #[test]
    fn unicode_escapes_never_pair_with_backslash_escaped_quotes() {
        use StringContent::{Bits, Hex, Text};
        let unicode = StringContent::UnicodeEscapes(SurrogatePairs::Rejected);
        let ue = |content, escapes| StringPrefix::new("UE", content, escapes);
        // A backslash would be both a quote escape and the default Unicode escape character, a
        // pair neither the standard nor a counted dialect defines (SQL:2023 5.3 SR3, SR11).
        assert_eq!(
            ue(unicode, Escapes::DoubledOrBackslash),
            Err(InvalidStringPrefix::UnicodeEscapesWithBackslashQuotes {
                spelling: "UE".to_owned()
            })
        );
        assert!(ue(unicode, Escapes::Doubled).is_ok());
        for content in [Text, Hex, Bits] {
            for escapes in [Escapes::Doubled, Escapes::DoubledOrBackslash] {
                assert!(ue(content, escapes).is_ok(), "{content:?} {escapes:?}");
            }
        }
    }

    #[test]
    fn an_invalid_string_prefix_says_what_is_wrong() {
        for error in [
            InvalidStringPrefix::Spelling("é".to_owned()),
            InvalidStringPrefix::UnicodeEscapesWithBackslashQuotes {
                spelling: "UE".to_owned(),
            },
        ] {
            assert_eq!(error.to_string(), string_prefix_message(&error));
        }
        assert_error::<InvalidStringPrefix>();
    }

    #[test]
    fn parameter_styles_are_a_set() {
        use DeclaredParameter::{ColonName, DollarNumber, QuestionMark};
        let two = ParameterStyles::from([QuestionMark, DollarNumber]);
        assert_eq!(
            two,
            ParameterStyles::from([DollarNumber, QuestionMark, DollarNumber])
        );
        assert_eq!(
            [DollarNumber, ColonName, QuestionMark].map(|parameter| two.contains(parameter)),
            [true, false, true]
        );
        assert_eq!(ParameterStyles::from([]), ParameterStyles::NONE);
        assert_eq!(format!("{two:?}"), "{DollarNumber, QuestionMark}");
    }

    #[test]
    fn a_string_prefix_states_its_content_and_escape_rule() {
        let prefix =
            StringPrefix::new("E", StringContent::Text, Escapes::DoubledOrBackslash).unwrap();
        assert_eq!(prefix.spelling(), "E");
        assert_eq!(prefix.content(), StringContent::Text);
        assert_eq!(prefix.escapes(), Escapes::DoubledOrBackslash);
    }
}
