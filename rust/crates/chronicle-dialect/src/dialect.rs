//! A SQL dialect as data: which words are keywords and which cannot be names, plus the syntax it
//! adds to the ANSI one: token forms (a punctuation prefix glued to a word), operator levels,
//! select clauses and table sources (see [`crate::spec`] and [`crate::operators`]).
//!
//! A [`Dialect`] is built with [`Dialect::builder`], which starts from the ANSI baseline (or any
//! other dialect, with [`DialectBuilder::extends`]) and states only the differences:
//!
//! ```
//! use chronicle_dialect::name;
//! use chronicle_dialect::operator_form::Word;
//! use chronicle_dialect::{Dialect, KeywordClass};
//!
//! use chronicle_dialect::operator_form::Symbol;
//! use chronicle_dialect::LexicalConfig;
//!
//! // `@` is a word prefix: lexing, which a dialect states in full (D91).
//! let lexing = LexicalConfig {
//!     word_prefixes: vec![Symbol::At],
//!     ..Dialect::ansi().lexical().clone()
//! };
//! let acme = Dialect::builder("acme", lexing)
//!     .extends(Dialect::ansi())
//!     .reserve([Word::other("QUALIFY")])       // a new reserved word
//!     .unreserve([Word::other("USER")])        // an ANSI word this dialect allows as a name
//!     .token_form(name!("stage"), Symbol::At)   // the grammar's name for `@stage`
//!     .build()?;
//!
//! assert_eq!(acme.keyword_class("qualify"), Some(KeywordClass::Reserved));
//! assert!(!acme.is_reserved_as_name("user"));
//! # Ok::<(), chronicle_dialect::DialectError>(())
//! ```
//!
//! `build` validates, so a typo fails when the dialect is constructed, not in the middle of a parse.

use crate::extension::{ExtensionSlot, ParserExtension};
use crate::hook::{HookSlot, SyntaxHook};
use crate::keywords::{self, KeywordClass};
use crate::names::{ClauseKey, LevelKey, Name};
use crate::operator_form::{Form, Symbol, Word};
use crate::operators::{
    Level, LevelPlacement, Operator, OperatorTable, SetOperators, SetPlacement,
};
use crate::spec::{
    ClauseSlot, ClauseSpec, FormSlot, FormSpec, Role, SourceSlot, SourceSpec, TokenForm,
};
use crate::syntax::{self, SyntaxConfig, SyntaxInput};
use crate::type_catalog::TypeSpec;
use chronicle_syntax::SyntaxKind;
use std::any::TypeId;
use std::{collections::BTreeMap, error::Error, fmt, sync::Arc, sync::LazyLock};

/// Words a name can never be, because a clause or statement begins with them. A dialect adds its own
/// reserved words to this set and can remove words from it with [`DialectBuilder::unreserve`].
///
/// This is deliberately smaller than the 376-word SQL reserved list: `date`, `user` and `value` are
/// reserved there but are accepted as names here. This is the decided policy: a dialect that wants more
/// calls `reserve`, and checking the full list is a lint rule (M13). See chronicle/decisions.md.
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

/// How a dialect treats one word, overriding the ANSI baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WordRule {
    class: Option<KeywordClass>,
    reserved_as_name: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct DialectConfig {
    name: Box<str>,
    /// Overrides of the ANSI baseline, keyed by upper-case spelling.
    words: BTreeMap<Box<str>, WordRule>,
    fold: Fold,
    default_schema: Option<Box<str>>,
    name_parts: u8,
    /// The identifier quotes whose text is a dotted path.
    quoted_paths: Vec<chronicle_lexer::IdentifierQuote>,
    syntax: SyntaxConfig,
}

/// How a dialect normalises an unquoted name before comparing it. A quoted name is always kept as
/// written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fold {
    /// `orders` and `ORDERS` both mean `ORDERS` (ANSI SQL, Snowflake).
    Upper,
    /// `orders` and `ORDERS` both mean `orders` (PostgreSQL).
    Lower,
    /// Unquoted names are kept as written, so `orders` and `ORDERS` differ.
    None,
}

/// How a dialect reads the text inside one identifier quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuotedName {
    /// The quoted text is one name part, dots included (`"a.b"` in PostgreSQL).
    OnePart,
    /// The quoted text is a dotted path of name parts (`` `my-project.test.table` `` in BigQuery).
    Path,
}

/// A SQL dialect. Cheap to clone (it is reference counted) and `Send + Sync`.
#[derive(Clone, PartialEq, Eq)]
pub struct Dialect(Arc<DialectConfig>);

impl Dialect {
    /// Start a dialect named `name` with its lexical choices. A dialect states all of its lexing,
    /// even when it extends another: there are no lexical defaults, and nothing lexical is
    /// inherited (D91).
    pub fn builder(name: &str, lexical: chronicle_lexer::LexicalConfig) -> DialectBuilder {
        DialectBuilder {
            name: name.to_owned(),
            lexical,
            base: None,
            reserve: Vec::new(),
            non_reserved: Vec::new(),
            unreserve: Vec::new(),
            fold: None,
            default_schema: None,
            name_parts: None,
            quoted_paths: Vec::new(),
            input: SyntaxInput::default(),
        }
    }

    /// The ANSI SQL baseline (ISO/IEC 9075), the default dialect.
    pub fn ansi() -> Self {
        static ANSI: LazyLock<Dialect> = LazyLock::new(|| {
            Dialect(Arc::new(DialectConfig {
                name: "ansi".into(),
                words: BTreeMap::new(),
                fold: Fold::Upper,
                default_schema: None,
                name_parts: 3,
                quoted_paths: Vec::new(),
                syntax: syntax::ansi(),
            }))
        });
        ANSI.clone()
    }

    /// The operators and their precedence, loosest level first.
    /// The data types this dialect spells, ANSI ones first.
    pub fn data_types(&self) -> &[TypeSpec] {
        &self.0.syntax.types
    }

    /// The lexical choices this dialect makes (what `[` means, ...).
    pub fn lexical(&self) -> &chronicle_lexer::LexicalConfig {
        &self.0.syntax.lexical
    }

    pub fn set_operators(&self) -> &SetOperators {
        &self.0.syntax.set_operators
    }

    pub fn operators(&self) -> &OperatorTable {
        &self.0.syntax.operators
    }

    /// The select clause slots after the select list, in the order a SELECT must have them.
    pub fn select_clauses(&self) -> &[ClauseSlot] {
        &self.0.syntax.clauses
    }

    /// The extension registered under `name`, if any.
    pub fn extension(&self, name: &Name) -> Option<&dyn ParserExtension> {
        self.0
            .syntax
            .extensions
            .iter()
            .find(|slot| &slot.name == name)
            .map(|slot| &*slot.extension)
    }

    /// The forms of statement other than a query, by first words.
    pub fn statement_forms(&self) -> &[FormSlot] {
        &self.0.syntax.statements
    }

    /// The forms of join in `FROM`, by first words.
    pub fn join_forms(&self) -> &[FormSlot] {
        &self.0.syntax.joins
    }

    /// The forms of expression (`CAST`, `CASE`, `EXTRACT`, and a dialect's own), by first words.
    pub fn expression_forms(&self) -> &[FormSlot] {
        &self.0.syntax.forms
    }

    /// The extra forms a table in `FROM` can take, beyond a name or a subquery.
    pub fn table_sources(&self) -> &[SourceSlot] {
        &self.0.syntax.sources
    }

    /// The token forms this dialect's grammar names: a word prefix and the name rules use.
    pub fn token_forms(&self) -> &[TokenForm] {
        &self.0.syntax.token_forms
    }

    /// The node kind a token of the form `name` is wrapped in where it is parsed (`StageName` for
    /// `stage`), whether by a rule or a hook. `None` if this dialect declares no such form.
    pub fn token_form_kind(&self, name: &Name) -> Option<SyntaxKind> {
        let form = self.token_forms().iter().find(|form| &form.name == name)?;
        self.private_kind(form.kind_name().as_str())
            .map(SyntaxKind::from_raw)
    }

    /// The number allocated to a private node kind (at or above [`SyntaxKind::CORE_END`]).
    pub fn private_kind(&self, name: &str) -> Option<u16> {
        let index = self
            .0
            .syntax
            .private_kinds
            .iter()
            .position(|kind| kind.as_str() == name)?;
        u16::try_from(index)
            .ok()
            .and_then(|index| SyntaxKind::CORE_END.checked_add(index))
    }

    /// The name of a private node kind number, if this dialect allocated it: a declared node's
    /// name, or a hook's type name.
    pub fn private_kind_name(&self, raw: u16) -> Option<&str> {
        let index = usize::from(raw.checked_sub(SyntaxKind::CORE_END)?);
        let private = &self.0.syntax.private_kinds;
        match private.get(index) {
            Some(name) => Some(name.as_str()),
            None => self
                .0
                .syntax
                .statement_hooks
                .iter()
                .find(|slot| slot.kind().raw() == raw)
                .map(HookSlot::name),
        }
    }

    /// The node kind allocated for hook type `H` when this dialect was built, or `None` if the
    /// dialect does not register it.
    pub fn hook_kind<H: SyntaxHook>(&self) -> Option<SyntaxKind> {
        let id = TypeId::of::<H>();
        self.0
            .syntax
            .statement_hooks
            .iter()
            .find(|slot| slot.type_id() == id)
            .map(HookSlot::kind)
    }

    /// The statement hooks, in the order they were registered (a base dialect's first).
    pub fn statement_hooks(&self) -> &[HookSlot] {
        &self.0.syntax.statement_hooks
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// How this dialect normalises unquoted names.
    pub fn fold(&self) -> Fold {
        self.0.fold
    }

    /// The schema an unqualified relation name belongs to, or `None` when the session decides (the
    /// ANSI baseline). It is stored as declared and folded like an unquoted name when a key is
    /// made.
    pub fn default_schema(&self) -> Option<&str> {
        self.0.default_schema.as_deref()
    }

    /// The most parts a relation name may have: `catalog.schema.name` is 3 (the baseline).
    pub fn name_parts(&self) -> u8 {
        self.0.name_parts
    }

    /// How the text inside `quote` is read: one name part unless the dialect declared it a path
    /// with [`DialectBuilder::quoted_path`].
    pub fn quoted_name(&self, quote: chronicle_lexer::IdentifierQuote) -> QuotedName {
        if self.0.quoted_paths.contains(&quote) {
            QuotedName::Path
        } else {
            QuotedName::OnePart
        }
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
        Self::ansi()
    }
}

/// What kind of declaration an error is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Construct {
    Node,
    TokenForm,
    OperatorLevel,
    Type,
    SetOperator,
    Clause,
    TableSource,
    Extension,
    ExpressionForm,
    JoinForm,
    StatementForm,
}

impl Construct {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::TokenForm => "token form",
            Self::OperatorLevel => "operator level",
            Self::Type => "type",
            Self::SetOperator => "set operator",
            Self::Clause => "clause",
            Self::TableSource => "table source",
            Self::Extension => "extension",
            Self::ExpressionForm => "expression form",
            Self::JoinForm => "join form",
            Self::StatementForm => "statement form",
        }
    }
}

impl fmt::Display for Construct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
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
    /// A token form's prefix is not a word prefix in the dialect's `LexicalConfig`, so the lexer
    /// never makes the token the form names.
    UndeclaredWordPrefix {
        prefix: Symbol,
        form: Name,
    },
    /// A word prefix in the dialect's `LexicalConfig` can never make a prefixed word, or would
    /// change how the common lexical set is read.
    InvalidWordPrefix {
        prefix: Symbol,
        conflict: chronicle_lexer::WordPrefixConflict,
    },
    /// A string prefix in the dialect's `LexicalConfig` declares a content kind and an escape rule
    /// that cannot be read together.
    InvalidStringPrefix {
        prefix: chronicle_lexer::StringPrefix,
        conflict: chronicle_lexer::StringPrefixConflict,
    },
    /// A name (of a level, clause, source, token form, node or extension) is not well formed.
    InvalidName {
        what: Construct,
        name: String,
    },
    /// A name was declared twice.
    DuplicateName {
        what: Construct,
        name: String,
    },
    /// A placement names an operator level that does not exist.
    UnknownLevel {
        level: LevelKey,
    },
    /// A placement names a set operator that does not exist.
    UnknownSetOperator {
        operator: Word,
    },
    /// A placement names a select clause that does not exist.
    UnknownClause {
        clause: ClauseKey,
    },
    /// An operator form is empty, malformed, or a multi-word prefix or postfix operator.
    InvalidOperator {
        form: Form,
    },
    /// The same operator (same position and form) appears twice.
    DuplicateOperator {
        form: Form,
    },
    /// A rule or operator uses a word the dialect does not declare as a keyword.
    UndeclaredWord {
        word: Word,
        used_by: String,
    },
    /// An operator uses a symbol that is neither in the common lexical set nor declared in the
    /// dialect's lexical choices, so the lexer would never read it.
    UndeclaredSymbol {
        symbol: chronicle_lexer::Symbol,
        /// The operator or construct that uses it.
        used_by: String,
    },
    /// Punctuation that is empty or not ASCII punctuation.
    InvalidSymbol {
        symbol: String,
    },
    /// A rule refers to a token form the dialect did not declare.
    UnknownTokenForm {
        name: Name,
    },
    /// A role was used where it does not make sense.
    RoleMisused {
        role: Role,
        construct: String,
    },
    /// A rule does not begin with a word, symbol or token, so the parser cannot choose it by
    /// lookahead.
    RuleMustStartWithTerminal {
        construct: String,
    },
    /// Two forms begin with the same terminals within the lookahead.
    AmbiguousForms {
        first: String,
        second: String,
        lookahead: String,
    },
    TooManyLevels {
        max: usize,
    },
    /// The same hook type was registered twice. `hook` is its type name.
    DuplicateHook {
        hook: String,
    },
    /// A rule names an extension that was not registered.
    UnknownExtension {
        name: String,
    },
    /// [`DialectBuilder::name_parts`] was given a value outside 1 to 3: a relation key has a
    /// catalog, a schema and a name, no more and no fewer than one.
    InvalidNameParts {
        parts: u8,
    },
    /// [`DialectBuilder::quoted_path`] named a quote the dialect does not declare as an
    /// identifier quote.
    QuotedPathForUndeclaredQuote {
        quote: chronicle_lexer::IdentifierQuote,
    },
}

impl fmt::Display for DialectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => f.write_str("a dialect needs a name"),
            Self::InvalidNameParts { parts } => write!(
                f,
                "a relation name has 1 to 3 parts (catalog, schema, name), not {parts}"
            ),
            Self::QuotedPathForUndeclaredQuote { quote } => write!(
                f,
                "{} is declared as a quoted path but is not one of the dialect's identifier quotes",
                quote.quote("name")
            ),
            Self::InvalidWord { word } => write!(
                f,
                "`{word}` is not a valid keyword spelling (letters, digits, `_` and `-`, starting with a letter)"
            ),
            Self::ConflictingWord { word } => write!(
                f,
                "`{word}` is listed more than once across reserve, non_reserved and unreserve"
            ),
            Self::InvalidWordPrefix { prefix, conflict } => {
                write!(f, "`{}` cannot be a word prefix: {conflict}", prefix.text())
            }
            Self::InvalidStringPrefix { prefix, conflict } => write!(
                f,
                "`{}` cannot be a string prefix: {conflict}",
                prefix.spelling()
            ),
            Self::UndeclaredWordPrefix { prefix, form } => write!(
                f,
                "the token form `{form}` uses the prefix `{}`, which is not a word prefix; declare it in the dialect's `LexicalConfig::word_prefixes`",
                prefix.text()
            ),
            Self::InvalidName { what, name } => write!(
                f,
                "`{name}` is not a valid {what} name (nodes are CamelCase; everything else is lower_snake_case)"
            ),
            Self::DuplicateName { what, name } => {
                write!(f, "the {what} name `{name}` is declared more than once")
            }
            Self::DuplicateHook { hook } => {
                write!(f, "the hook `{hook}` is registered more than once")
            }
            Self::UnknownExtension { name } => write!(
                f,
                "a rule uses the extension `{name}`, which was not registered with `extension`"
            ),
            Self::UnknownLevel { level } => write!(f, "there is no operator level named `{level}`"),
            Self::UnknownSetOperator { operator } => {
                write!(f, "there is no set operator named `{}`", operator.text())
            }
            Self::UnknownClause { clause } => {
                write!(f, "there is no select clause named `{clause}`")
            }
            Self::InvalidOperator { form } => write!(
                f,
                "`{form}` is not a valid operator (words or punctuation; prefix and postfix operators are a single token)"
            ),
            Self::DuplicateOperator { form } => {
                write!(f, "the operator `{form}` is declared more than once")
            }
            Self::UndeclaredWord { word, used_by } => write!(
                f,
                "{used_by} uses the word `{}`, which this dialect does not declare; add it with `reserve` or `non_reserved`",
                word.text()
            ),
            Self::UndeclaredSymbol { symbol, used_by } => write!(
                f,
                "{used_by} uses the symbol `{symbol}`, which is not in the common lexical set; declare it in the dialect's `LexicalConfig::symbols`"
            ),
            Self::InvalidSymbol { symbol } => {
                write!(
                    f,
                    "`{symbol}` is not valid punctuation (ASCII punctuation, not empty)"
                )
            }
            Self::UnknownTokenForm { name } => {
                write!(
                    f,
                    "no token form named `{name}`; declare it with `token_form`"
                )
            }
            Self::RoleMisused { role, construct } => {
                write!(f, "the role `{}` does not fit `{construct}`", role.name())
            }
            Self::RuleMustStartWithTerminal { construct } => write!(
                f,
                "`{construct}` must begin with a word, symbol or token so the parser can choose it by lookahead"
            ),
            Self::AmbiguousForms {
                first,
                second,
                lookahead,
            } => write!(
                f,
                "`{first}` and `{second}` both begin with `{lookahead}`, so the parser cannot tell them apart"
            ),
            Self::TooManyLevels { max } => {
                write!(f, "a dialect can have at most {max} operator levels")
            }
        }
    }
}

impl Error for DialectError {}

/// Builds a [`Dialect`] from a base and a list of differences.
#[must_use]
#[derive(Debug, Clone)]
pub struct DialectBuilder {
    name: String,
    lexical: chronicle_lexer::LexicalConfig,
    base: Option<Dialect>,
    reserve: Vec<Word>,
    non_reserved: Vec<Word>,
    unreserve: Vec<Word>,
    fold: Option<Fold>,
    default_schema: Option<String>,
    name_parts: Option<u8>,
    quoted_paths: Vec<chronicle_lexer::IdentifierQuote>,
    input: SyntaxInput,
}

impl DialectBuilder {
    /// Start from `base` instead of the ANSI baseline. Its words, syntax and prefixes are
    /// inherited; its lexing is not.
    pub fn extends(mut self, base: Dialect) -> Self {
        self.base = Some(base);
        self
    }

    /// Words that are reserved keywords in this dialect and cannot be names.
    pub fn reserve<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.reserve.extend(words.into_iter().map(Into::into));
        self
    }

    /// Words that are keywords in this dialect but can still be used as names.
    pub fn non_reserved<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.non_reserved.extend(words.into_iter().map(Into::into));
        self
    }

    /// Words that this dialect allows as names even though the base does not.
    pub fn unreserve<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.unreserve.extend(words.into_iter().map(Into::into));
        self
    }

    /// Declare a token form: the grammar's name for a `PrefixedWord` token with `prefix`, which
    /// rules refer to by `name`. The prefix is lexical: the dialect's `LexicalConfig` declares it
    /// in `word_prefixes`, so that `@stage` is one token. Where a rule parses the token, it is
    /// wrapped in a node named after the form (`stage` gives `StageName`) (D91).
    pub fn token_form(mut self, name: Name, prefix: Symbol) -> Self {
        self.input.token_forms.push(TokenForm { name, prefix });
        self
    }

    /// Add an operator precedence level, placed relative to an existing one. Levels placed
    /// relative to the same level are applied in the order declared, so the later one sits
    /// nearer to it.
    pub fn operator_level(mut self, level: Level, placement: LevelPlacement) -> Self {
        self.input.level_inserts.push((level, placement));
        self
    }

    /// Add an operator to an existing level (including one added by this builder).
    pub fn operator(mut self, level: impl Into<LevelKey>, operator: Operator) -> Self {
        self.input.operator_adds.push((level.into(), operator));
        self
    }

    /// Add a type spelling, such as BigQuery's `INT64`.
    pub fn data_type(mut self, spec: TypeSpec) -> Self {
        self.input.types.push(spec);
        self
    }

    /// How unquoted names are normalised; inherited from the base if not given ([`Fold::Upper`] in
    /// ANSI SQL).
    pub fn fold(mut self, fold: Fold) -> Self {
        self.fold = Some(fold);
        self
    }

    /// The schema an unqualified relation name belongs to (`"public"` for PostgreSQL, `"PUBLIC"`
    /// for Snowflake), in any case: it is folded with the dialect's [`Fold`] when a key is made.
    /// Inherited from the base if not given. The ANSI baseline has none, so the session
    /// decides.
    pub fn default_schema(mut self, schema: &str) -> Self {
        self.default_schema = Some(schema.to_owned());
        self
    }

    /// The most parts a relation name may have (SQLite has 2: no catalog level); inherited from
    /// the base if not given (3 in ANSI SQL).
    ///
    /// [`build`](Self::build) rejects a value outside 1 to 3 with [`DialectError::InvalidNameParts`].
    pub fn name_parts(mut self, parts: u8) -> Self {
        self.name_parts = Some(parts);
        self
    }

    /// Read the text inside `quote` as a dotted path of name parts rather than one part (BigQuery:
    /// `` `my-project.test.table` `` is `` `my-project`.test.table ``). Adds to the base's paths.
    ///
    /// [`build`](Self::build) rejects a quote the dialect does not declare as an identifier quote
    /// with [`DialectError::QuotedPathForUndeclaredQuote`].
    pub fn quoted_path(mut self, quote: chronicle_lexer::IdentifierQuote) -> Self {
        self.quoted_paths.push(quote);
        self
    }

    /// Add a set operator such as Oracle's `MINUS`, placed relative to one that exists. Reserve
    /// the word too, or it reads as an alias.
    pub fn set_operator(mut self, word: impl Into<Word>, placement: SetPlacement) -> Self {
        self.input.set_operator_adds.push((word.into(), placement));
        self
    }

    /// Add a select clause, placed relative to an existing one.
    pub fn select_clause(mut self, clause: ClauseSpec) -> Self {
        self.input.clauses.push(clause);
        self
    }

    /// Add a form of statement, chosen by the words it begins with.
    pub fn statement_form(mut self, form: FormSpec) -> Self {
        self.input.statements.push(form);
        self
    }

    /// Add a form of join, chosen by the words it begins with.
    pub fn join_form(mut self, form: FormSpec) -> Self {
        self.input.joins.push(form);
        self
    }

    /// Add a statement parsed by a [`SyntaxHook`], chosen by its first words. The hook's node kind
    /// is allocated for its type when the dialect is built.
    pub fn statement(mut self, hook: impl SyntaxHook) -> Self {
        self.input.statement_hooks.push(HookSlot::new(hook));
        self
    }

    /// Register Rust code that a rule can run with [`crate::spec::extension`].
    pub fn extension(mut self, name: Name, extension: impl ParserExtension + 'static) -> Self {
        self.input.extensions.push(ExtensionSlot {
            name,
            extension: Arc::new(extension),
        });
        self
    }

    /// Add a form of expression, chosen by the words it begins with.
    pub fn expression_form(mut self, form: FormSpec) -> Self {
        self.input.forms.push(form);
        self
    }

    /// Add a form a table in `FROM` can take.
    pub fn table_source(mut self, source: SourceSpec) -> Self {
        self.input.sources.push(source);
        self
    }

    pub fn build(self) -> Result<Dialect, DialectError> {
        if self.name.trim().is_empty() {
            return Err(DialectError::EmptyName);
        }
        if let Some(parts) = self.name_parts.filter(|parts| !(1..=3).contains(parts)) {
            return Err(DialectError::InvalidNameParts { parts });
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut normalized = |words: &[Word]| -> Result<Vec<Box<str>>, DialectError> {
            words
                .iter()
                .map(|word| {
                    let upper = word.text().to_owned();
                    if !is_valid_word(&upper) {
                        return Err(DialectError::InvalidWord { word: upper });
                    }
                    if !seen.insert(upper.clone()) {
                        return Err(DialectError::ConflictingWord { word: upper });
                    }
                    Ok(upper.into_boxed_str())
                })
                .collect()
        };
        let reserve = normalized(&self.reserve)?;
        let non_reserved = normalized(&self.non_reserved)?;
        let unreserve = normalized(&self.unreserve)?;

        let base = self.base.unwrap_or_else(Dialect::ansi);
        let mut words = base.0.words.clone();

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
        let declared = |word: &str| match words.get(word) {
            Some(rule) => rule.class.is_some(),
            None => keywords::classify(word).is_some(),
        };
        let syntax = syntax::compile(&base.0.syntax, self.lexical, self.input, &declared)?;
        // A base's path rule has nothing to apply to when the child no longer declares its quote.
        let mut quoted_paths: Vec<_> = base
            .0
            .quoted_paths
            .iter()
            .copied()
            .filter(|quote| syntax.lexical.has_quote(*quote))
            .collect();
        for quote in self.quoted_paths {
            if !syntax.lexical.has_quote(quote) {
                return Err(DialectError::QuotedPathForUndeclaredQuote { quote });
            }
            if !quoted_paths.contains(&quote) {
                quoted_paths.push(quote);
            }
        }
        Ok(Dialect(Arc::new(DialectConfig {
            name: self.name.into_boxed_str(),
            words,
            fold: self.fold.unwrap_or(base.0.fold),
            default_schema: self
                .default_schema
                .map(String::into_boxed_str)
                .or_else(|| base.0.default_schema.clone()),
            name_parts: self.name_parts.unwrap_or(base.0.name_parts),
            quoted_paths,
            syntax,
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
    use crate::Keyword;
    use crate::names::NodeName;
    use crate::names::{AnsiLevel, ClauseKey};
    use crate::operator_form::{Form, Symbol, Word};
    use crate::operators::{Assoc, OpKind};
    use crate::spec::{self, Anchor, CoreClause, NodeRef};
    use crate::{name, node_name};
    use chronicle_lexer::DollarQuotes;

    /// ANSI's lexing with the word prefixes `prefixes`.
    fn lexing_with(prefixes: &[Symbol]) -> chronicle_lexer::LexicalConfig {
        chronicle_lexer::LexicalConfig {
            word_prefixes: prefixes.to_vec(),
            ..Dialect::ansi().lexical().clone()
        }
    }

    /// `ansi`'s lexing, plus `symbols` declared.
    fn declaring(symbols: &[Symbol]) -> chronicle_lexer::LexicalConfig {
        let ansi = Dialect::ansi().lexical().clone();
        chronicle_lexer::LexicalConfig {
            symbols: [ansi.symbols.clone(), symbols.to_vec()].concat(),
            ..ansi
        }
    }

    #[test]
    fn the_ansi_baseline_matches_the_keyword_tables() {
        let ansi = Dialect::ansi();
        assert_eq!(ansi.name(), "ansi");
        assert_eq!(ansi.keyword_class("select"), Some(KeywordClass::Reserved));
        assert_eq!(
            ansi.keyword_class("ABSOLUTE"),
            Some(KeywordClass::NonReserved)
        );
        assert_eq!(ansi.keyword_class("qualify"), None);
        assert_eq!(ansi.keyword_class("frobnicate"), None);
        assert!(ansi.is_reserved_as_name("From"));
        // Reserved in SQL:2023 but allowed as a name here, as before.
        assert_eq!(ansi.keyword_class("date"), Some(KeywordClass::Reserved));
        assert!(!ansi.is_reserved_as_name("date"));
        assert!(!ansi.is_reserved_as_name("qualify"));
        assert!(ansi.token_forms().is_empty());
    }

    #[test]
    fn a_dialect_states_only_its_differences() {
        let acme = Dialect::builder("acme", lexing_with(&[Symbol::At]))
            .reserve([Word::other("sample")])
            .non_reserved([Word::other("Vector")])
            .unreserve([Word::other("set"), Word::other("user")])
            .token_form(name!("at"), Symbol::At)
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
        assert_eq!(acme.token_forms()[0].prefix, Symbol::At);
        // Everything else is the baseline.
        assert!(acme.is_reserved_as_name("select"));
        assert_eq!(acme.keyword_class("qualify"), None);
    }

    /// A dialect states its whole lexing; extending another inherits its syntax, never its lexing
    /// (D91).
    #[test]
    fn lexing_is_stated_by_each_dialect_and_never_inherited() {
        assert_eq!(
            Dialect::ansi().lexical().dollar_quotes,
            DollarQuotes::Absent
        );
        let quoting_lexical = chronicle_lexer::LexicalConfig {
            dollar_quotes: DollarQuotes::Strings,
            ..Dialect::ansi().lexical().clone()
        };
        let quoting = Dialect::builder("quoting", quoting_lexical.clone())
            .build()
            .unwrap();
        assert_eq!(quoting.lexical(), &quoting_lexical);
        let child = Dialect::builder("child", Dialect::ansi().lexical().clone())
            .extends(quoting)
            .build()
            .unwrap();
        assert_eq!(child.lexical().dollar_quotes, DollarQuotes::Absent);
    }

    #[test]
    fn unquoted_names_fold_to_upper_case_unless_the_dialect_says_otherwise() {
        assert_eq!(Dialect::ansi().fold(), Fold::Upper);
        let lower = Dialect::builder("lower", Dialect::ansi().lexical().clone())
            .fold(Fold::Lower)
            .build()
            .unwrap();
        assert_eq!(lower.fold(), Fold::Lower);
        let child = Dialect::builder("child", Dialect::ansi().lexical().clone())
            .extends(lower)
            .build()
            .unwrap();
        assert_eq!(child.fold(), Fold::Lower);
        let exact = Dialect::builder("exact", Dialect::ansi().lexical().clone())
            .extends(child)
            .fold(Fold::None)
            .build()
            .unwrap();
        assert_eq!(exact.fold(), Fold::None);
    }

    #[test]
    fn default_schema_and_name_parts_are_declared_and_inherited() {
        assert_eq!(Dialect::ansi().default_schema(), None);
        assert_eq!(Dialect::ansi().name_parts(), 3);
        let base = Dialect::builder("base", Dialect::ansi().lexical().clone())
            .default_schema("public")
            .name_parts(2)
            .build()
            .unwrap();
        assert_eq!(base.default_schema(), Some("public"));
        assert_eq!(base.name_parts(), 2);
        let child = Dialect::builder("child", Dialect::ansi().lexical().clone())
            .extends(base)
            .build()
            .unwrap();
        assert_eq!(child.default_schema(), Some("public"));
        assert_eq!(child.name_parts(), 2);
        let grandchild = Dialect::builder("grandchild", Dialect::ansi().lexical().clone())
            .extends(child)
            .default_schema("main")
            .name_parts(3)
            .build()
            .unwrap();
        assert_eq!(grandchild.default_schema(), Some("main"));
        assert_eq!(grandchild.name_parts(), 3);
    }

    #[test]
    fn name_parts_outside_one_to_three_is_rejected() {
        for parts in [0, 4, 255] {
            assert_eq!(
                Dialect::builder("d", Dialect::ansi().lexical().clone())
                    .name_parts(parts)
                    .build()
                    .unwrap_err(),
                DialectError::InvalidNameParts { parts }
            );
        }
        for parts in 1..=3 {
            assert!(
                Dialect::builder("d", Dialect::ansi().lexical().clone())
                    .name_parts(parts)
                    .build()
                    .is_ok()
            );
        }
    }

    #[test]
    fn a_quote_reads_as_one_part_unless_declared_a_path() {
        use chronicle_lexer::IdentifierQuote::{Backtick, Bracket, DoubleQuote};
        let bigquery = Dialect::builder(
            "bq",
            chronicle_lexer::LexicalConfig {
                identifier_quotes: vec![Backtick],
                ..Dialect::ansi().lexical().clone()
            },
        )
        .quoted_path(Backtick)
        .build()
        .unwrap();
        assert_eq!(bigquery.quoted_name(Backtick), QuotedName::Path);
        assert_eq!(bigquery.quoted_name(DoubleQuote), QuotedName::OnePart);
        assert_eq!(
            Dialect::ansi().quoted_name(DoubleQuote),
            QuotedName::OnePart
        );
        let child = Dialect::builder("child", bigquery.lexical().clone())
            .extends(bigquery)
            .build()
            .unwrap();
        assert_eq!(child.quoted_name(Backtick), QuotedName::Path);
        assert_eq!(
            Dialect::builder("d", Dialect::ansi().lexical().clone())
                .quoted_path(Bracket)
                .build()
                .unwrap_err(),
            DialectError::QuotedPathForUndeclaredQuote { quote: Bracket }
        );
    }

    #[test]
    fn an_inherited_quoted_path_is_dropped_when_the_child_replaces_the_quotes() {
        use chronicle_lexer::IdentifierQuote::{Backtick, DoubleQuote};
        let base = Dialect::builder(
            "bq",
            chronicle_lexer::LexicalConfig {
                identifier_quotes: vec![Backtick],
                ..Dialect::ansi().lexical().clone()
            },
        )
        .quoted_path(Backtick)
        .build()
        .unwrap();
        let child = Dialect::builder(
            "child",
            chronicle_lexer::LexicalConfig {
                identifier_quotes: vec![DoubleQuote],
                ..Dialect::ansi().lexical().clone()
            },
        )
        .extends(base)
        .build()
        .unwrap();
        assert_eq!(child.quoted_name(Backtick), QuotedName::OnePart);
    }

    #[test]
    fn extends_inherits_a_base_and_later_layers_win() {
        let base = Dialect::builder("base", lexing_with(&[Symbol::At]))
            .reserve([Word::other("QUALIFY")])
            .token_form(name!("at"), Symbol::At)
            .build()
            .unwrap();
        let derived = Dialect::builder(
            "derived",
            lexing_with(&[Symbol::At, Symbol::custom("#").unwrap()]),
        )
        .extends(base.clone())
        .unreserve([Word::other("qualify")])
        .token_form(name!("hash"), Symbol::custom("#").unwrap())
        .build()
        .unwrap();
        assert!(base.is_reserved_as_name("qualify"));
        assert!(!derived.is_reserved_as_name("qualify"));
        assert_eq!(
            derived.keyword_class("qualify"),
            Some(KeywordClass::Reserved)
        );
        assert_eq!(derived.token_forms().len(), 2);
    }

    #[test]
    fn build_rejects_mistakes_with_a_message_that_names_them() {
        let err = |builder: DialectBuilder| builder.build().unwrap_err();
        assert_eq!(
            err(Dialect::builder("  ", Dialect::ansi().lexical().clone())),
            DialectError::EmptyName
        );
        assert_eq!(
            err(Dialect::builder("x", Dialect::ansi().lexical().clone())
                .reserve([Word::other("not a word")])),
            DialectError::InvalidWord {
                word: "NOT A WORD".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", Dialect::ansi().lexical().clone())
                .reserve([Word::other("1abc")])),
            DialectError::InvalidWord {
                word: "1ABC".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", Dialect::ansi().lexical().clone())
                .reserve([Word::other("SAMPLE")])
                .unreserve([Word::other("sample")])),
            DialectError::ConflictingWord {
                word: "SAMPLE".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", Dialect::ansi().lexical().clone())
                .reserve([Word::other("A"), Word::other("a")])),
            DialectError::ConflictingWord { word: "A".into() }
        );
        // A token form names a word prefix the lexing declares; otherwise the lexer never makes
        // the token it names.
        assert_eq!(
            err(Dialect::builder("x", Dialect::ansi().lexical().clone())
                .token_form(name!("stage"), Symbol::At)),
            DialectError::UndeclaredWordPrefix {
                prefix: Symbol::At,
                form: name!("stage")
            }
        );
        assert!(
            DialectError::ConflictingWord { word: "w".into() }
                .to_string()
                .contains("`w`")
        );
    }

    #[test]
    fn a_dialect_prints_its_name_and_the_default_is_ansi() {
        assert_eq!(Dialect::ansi().to_string(), "ansi");
        assert_eq!(Dialect::default(), Dialect::ansi());
    }

    fn names(dialect: &Dialect) -> Vec<&str> {
        dialect
            .select_clauses()
            .iter()
            .map(|slot| slot.key.as_str())
            .collect()
    }

    fn pipe_level() -> Level {
        Level::new(
            name!("pipe"),
            Assoc::Left,
            [Operator::infix(Symbol::PipeForward).node(node_name!("PipeExpr"))],
        )
    }

    #[test]
    fn ansi_has_the_core_clause_order_and_operator_levels_and_nothing_private() {
        let ansi = Dialect::ansi();
        assert_eq!(
            names(&ansi),
            [
                "from", "where", "group_by", "having", "window", "order_by", "limit"
            ]
        );
        assert!(ansi.table_sources().is_empty());
        assert_eq!(ansi.private_kind("StageName"), None);
        let levels: Vec<_> = ansi
            .operators()
            .levels()
            .iter()
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(
            levels,
            [
                "or",
                "and",
                "not",
                "is",
                "comparison",
                "predicate",
                "additive",
                "multiplicative",
                "unary",
                "cast"
            ]
        );
    }

    #[test]
    fn a_dialect_adds_precedence_relative_to_existing_levels_and_operators_to_levels() {
        let flux = Dialect::builder("flux", declaring(&[Symbol::PipeForward]))
            .operator_level(
                pipe_level(),
                LevelPlacement::TighterThan(AnsiLevel::Additive.into()),
            )
            .operator(
                AnsiLevel::Comparison,
                Operator::infix(Form::words([
                    Word::other("IS"),
                    Word::other("OF"),
                    Word::other("TYPE"),
                ])),
            )
            .non_reserved([Word::other("OF"), Word::other("TYPE")])
            .build()
            .unwrap();
        let levels: Vec<_> = flux
            .operators()
            .levels()
            .iter()
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(levels[6..9], ["additive", "pipe", "multiplicative"]);
        let table = flux.operators();
        let pipe = table.longest_match(OpKind::Infix, &["|>"]).unwrap().1;
        let plus = table.longest_match(OpKind::Infix, &["+"]).unwrap().1;
        let times = table.longest_match(OpKind::Infix, &["*"]).unwrap().1;
        assert!(plus.right < pipe.left && pipe.right < times.left);
        let (_, _, used) = table
            .longest_match(OpKind::Infix, &["is", "of", "type", "x"])
            .unwrap();
        assert_eq!(used, 3);
        assert_eq!(flux.private_kind("PipeExpr"), Some(SyntaxKind::CORE_END));
        // The base is not changed by a derived dialect.
        assert!(
            Dialect::ansi()
                .operators()
                .longest_match(OpKind::Infix, &["|>"])
                .is_none()
        );
    }

    #[test]
    fn levels_placed_against_the_same_level_apply_in_order_and_extension_stacks() {
        let a = Level::new(name!("a"), Assoc::Left, [Operator::infix(Symbol::Contains)]);
        let b = Level::new(
            name!("b"),
            Assoc::Left,
            [Operator::infix(Symbol::ContainedBy)],
        );
        let lexical = declaring(&[Symbol::Contains, Symbol::ContainedBy]);
        let base = Dialect::builder("base", lexical.clone())
            .operator_level(a, LevelPlacement::TighterThan(AnsiLevel::Additive.into()))
            .operator_level(b, LevelPlacement::TighterThan(AnsiLevel::Additive.into()))
            .build()
            .unwrap();
        let order = |d: &Dialect| -> Vec<String> {
            d.operators()
                .levels()
                .iter()
                .map(|l| l.name.to_string())
                .collect()
        };
        // The later declaration sits nearer the anchor.
        assert_eq!(
            order(&base)[6..10],
            ["additive", "b", "a", "multiplicative"]
        );
        let derived = Dialect::builder("derived", lexical)
            .extends(base)
            .operator_level(
                Level::new(name!("c"), Assoc::Right, [Operator::infix(Symbol::Caret)]),
                LevelPlacement::LooserThan(AnsiLevel::Multiplicative.into()),
            )
            .build()
            .unwrap();
        assert_eq!(
            order(&derived)[6..11],
            ["additive", "b", "a", "c", "multiplicative"]
        );
    }

    #[test]
    fn nodes_inside_a_rule_register_private_kinds_and_check_roles() {
        let grouped = |node: NodeRef| {
            ClauseSpec::new(
                name!("sample"),
                Anchor::After(CoreClause::Having.into()),
                NodeRef::Private(node_name!("SampleClause")),
                spec::seq([
                    spec::word(Word::other("SAMPLE")),
                    spec::node(node, spec::expr()),
                ]),
            )
        };
        let ok = Dialect::builder("x", Dialect::ansi().lexical().clone())
            .reserve([Word::other("SAMPLE")])
            .select_clause(grouped(NodeRef::Private(node_name!("SampleSize"))))
            .build()
            .unwrap();
        assert!(ok.private_kind("SampleSize").is_some());
        // A clause role cannot be used for a node inside a rule, and a role meant for inside a
        // rule cannot be a clause.
        let bad = Dialect::builder("x", Dialect::ansi().lexical().clone())
            .reserve([Word::other("SAMPLE")])
            .select_clause(grouped(NodeRef::Role(Role::Where)))
            .build();
        assert!(
            matches!(bad, Err(DialectError::RoleMisused { .. })),
            "{bad:?}"
        );
        let bad = Dialect::builder("x", Dialect::ansi().lexical().clone())
            .reserve([Word::other("SAMPLE")])
            .select_clause(ClauseSpec::new(
                name!("sample"),
                Anchor::After(CoreClause::Having.into()),
                NodeRef::Role(Role::SortItem),
                spec::seq([spec::word(Word::other("SAMPLE")), spec::expr()]),
            ))
            .build();
        assert!(
            matches!(bad, Err(DialectError::RoleMisused { .. })),
            "{bad:?}"
        );
        for role in Role::ALL {
            assert_eq!(Role::from_name(role.name()), Some(*role));
        }
    }

    #[test]
    fn a_clause_and_a_source_may_share_a_name_and_a_first_word() {
        // They are chosen in different places, so they never compete.
        let dialect = Dialect::builder("x", Dialect::ansi().lexical().clone())
            .reserve([Word::other("SAMPLE")])
            .select_clause(ClauseSpec::new(
                name!("sample"),
                Anchor::After(CoreClause::Having.into()),
                NodeRef::Private(node_name!("SampleClause")),
                spec::seq([spec::word(Word::other("SAMPLE")), spec::expr()]),
            ))
            .table_source(SourceSpec::new(
                name!("sample"),
                NodeRef::Private(node_name!("SampleSource")),
                spec::seq([spec::word(Word::other("SAMPLE")), spec::name()]),
            ))
            .build();
        assert!(dialect.is_ok(), "{dialect:?}");
    }

    #[test]
    fn clauses_are_placed_before_or_after_and_inherited() {
        let clause = |name: &str, anchor| ClauseSpec {
            name: Name::new(name).unwrap(),
            anchor,
            node: NodeRef::Private(
                NodeName::new(&format!("{}Clause", name.to_uppercase())).unwrap(),
            ),
            rule: spec::seq([spec::word(Word::other(name)), spec::expr()]),
        };
        let dialect = Dialect::builder("x", Dialect::ansi().lexical().clone())
            .reserve([Word::other("SAMPLE"), Word::other("LOOKUP")])
            .select_clause(clause("sample", Anchor::Before(CoreClause::Where.into())))
            .select_clause(clause("lookup", Anchor::After(name!("sample").into())))
            .build()
            .unwrap();
        assert_eq!(names(&dialect)[..4], ["from", "sample", "lookup", "where"]);
        let derived = Dialect::builder("y", Dialect::ansi().lexical().clone())
            .extends(dialect)
            .build()
            .unwrap();
        assert_eq!(names(&derived)[1], "sample");
        assert_eq!(
            derived.private_kind("LOOKUPClause"),
            Some(SyntaxKind::CORE_END + 1)
        );
    }

    #[test]
    fn syntax_mistakes_are_rejected_with_a_message_that_names_them() {
        let clause = |name: &str, anchor: Anchor, node: NodeRef, rule: spec::Rule| ClauseSpec {
            name: Name::new(name).unwrap(),
            anchor,
            node,
            rule,
        };
        let after = |name: &str| Anchor::After(ClauseKey::from(Name::new(name).unwrap()));
        let private = |name: &str| NodeRef::Private(NodeName::new(name).unwrap());
        let err = |b: DialectBuilder| b.build().unwrap_err();
        let sample_rule = || spec::seq([spec::word(Word::other("SAMPLE")), spec::expr()]);
        let sampled = || {
            Dialect::builder("x", Dialect::ansi().lexical().clone())
                .reserve([Word::other("SAMPLE")])
        };

        assert_eq!(
            err(
                Dialect::builder("x", Dialect::ansi().lexical().clone()).operator_level(
                    pipe_level(),
                    LevelPlacement::TighterThan(name!("nope").into())
                )
            ),
            DialectError::UnknownLevel {
                level: LevelKey::from(name!("nope"))
            }
        );
        assert_eq!(
            err(
                Dialect::builder("x", Dialect::ansi().lexical().clone()).operator(
                    name!("nope"),
                    Operator::infix(Symbol::custom("??").unwrap())
                )
            ),
            DialectError::UnknownLevel {
                level: LevelKey::from(name!("nope"))
            }
        );
        // An operator may use only a symbol the dialect's lexing reads.
        assert_eq!(
            err(Dialect::builder("x", Dialect::ansi().lexical().clone())
                .operator(AnsiLevel::Additive, Operator::infix(Symbol::PipeForward))),
            DialectError::UndeclaredSymbol {
                symbol: Symbol::PipeForward,
                used_by: "the operator `|>`".to_owned(),
            }
        );
        assert!(
            Dialect::builder("x", declaring(&[Symbol::PipeForward]))
                .operator(AnsiLevel::Additive, Operator::infix(Symbol::PipeForward))
                .build()
                .is_ok()
        );
        assert_eq!(
            err(Dialect::builder("x", Dialect::ansi().lexical().clone())
                .operator(AnsiLevel::Additive, Operator::infix(Symbol::Plus))),
            DialectError::DuplicateOperator {
                form: Symbol::Plus.into()
            }
        );
        assert_eq!(
            err(
                Dialect::builder("x", Dialect::ansi().lexical().clone()).operator(
                    AnsiLevel::Additive,
                    Operator::infix(Word::other("FROBNICATE"))
                )
            ),
            DialectError::UndeclaredWord {
                word: Word::other("FROBNICATE"),
                used_by: "operator `FROBNICATE`".into()
            }
        );
        assert_eq!(
            err(
                Dialect::builder("x", Dialect::ansi().lexical().clone()).operator(
                    AnsiLevel::Additive,
                    Operator::prefix(Form::words([Keyword::Is, Keyword::Not]))
                )
            ),
            DialectError::InvalidOperator {
                form: Form::words([Keyword::Is, Keyword::Not])
            }
        );
        assert_eq!(
            err(sampled().select_clause(clause(
                "sample",
                after("nope"),
                private("Sample"),
                sample_rule()
            ))),
            DialectError::UnknownClause {
                clause: ClauseKey::from(name!("nope"))
            }
        );
        assert_eq!(
            err(
                Dialect::builder("x", Dialect::ansi().lexical().clone()).select_clause(clause(
                    "sample",
                    after("having"),
                    private("Sample"),
                    sample_rule()
                ))
            ),
            DialectError::UndeclaredWord {
                word: Word::other("SAMPLE"),
                used_by: "sample".into()
            }
        );
        assert_eq!(
            err(sampled().select_clause(clause(
                "sample",
                after("having"),
                NodeRef::Role(Role::TableSource),
                sample_rule()
            ))),
            DialectError::RoleMisused {
                role: Role::TableSource,
                construct: "sample".into()
            }
        );
        assert_eq!(
            err(sampled().select_clause(clause(
                "sample",
                after("having"),
                private("Sample"),
                spec::seq([spec::expr(), spec::word(Word::other("SAMPLE"))])
            ))),
            DialectError::RuleMustStartWithTerminal {
                construct: "sample".into()
            }
        );
        assert_eq!(
            err(sampled().select_clause(clause(
                "sample",
                after("having"),
                private("Sample"),
                spec::seq([
                    spec::word(Word::other("SAMPLE")),
                    spec::token(name!("nope"))
                ])
            ))),
            DialectError::UnknownTokenForm {
                name: name!("nope")
            }
        );
        assert_eq!(
            err(sampled().select_clause(clause(
                "sample",
                after("having"),
                private("Sample"),
                spec::seq([
                    spec::word(Word::other("SAMPLE")),
                    spec::list(spec::expr(), Symbol::Custom(", ".into()))
                ])
            ))),
            DialectError::InvalidSymbol {
                symbol: ", ".into()
            }
        );
        // A malformed clause or node name cannot be built at all.
        assert!(Name::new("Bad Name").is_err());
        assert!(NodeName::new("sample").is_err());
        // Same private node used twice.
        assert_eq!(
            err(sampled()
                .select_clause(clause(
                    "one",
                    after("having"),
                    private("Sample"),
                    sample_rule()
                ))
                .select_clause(clause(
                    "two",
                    after("having"),
                    private("Sample"),
                    spec::seq([
                        spec::word(Word::other("SAMPLE")),
                        spec::word(Word::other("TWO"))
                    ])
                ))),
            DialectError::DuplicateName {
                what: Construct::Node,
                name: "Sample".into()
            }
        );
        // Two clauses that begin alike within the lookahead.
        assert_eq!(
            err(sampled()
                .select_clause(clause(
                    "one",
                    after("having"),
                    private("One"),
                    sample_rule()
                ))
                .select_clause(clause(
                    "two",
                    after("having"),
                    private("Two"),
                    sample_rule()
                ))),
            DialectError::AmbiguousForms {
                first: "two".into(),
                second: "one".into(), // slot order: the later clause sits nearer HAVING
                lookahead: "SAMPLE".into()
            }
        );
        // A clause cannot shadow a core clause.
        assert_eq!(
            err(
                Dialect::builder("x", Dialect::ansi().lexical().clone()).select_clause(clause(
                    "again",
                    after("having"),
                    private("Again"),
                    spec::seq([
                        spec::word(Keyword::Group),
                        spec::word(Keyword::By),
                        spec::expr()
                    ])
                ))
            ),
            DialectError::AmbiguousForms {
                first: "group_by".into(),
                second: "again".into(),
                lookahead: "GROUP BY".into()
            }
        );
        // But a longer form beginning with a core word is fine: `LIMIT BY`.
        assert!(
            Dialect::builder("x", Dialect::ansi().lexical().clone())
                .select_clause(clause(
                    "limit_by",
                    after("limit"),
                    private("LimitBy"),
                    spec::seq([
                        spec::word(Word::other("LIMIT")),
                        spec::word(Keyword::By),
                        spec::expr()
                    ])
                ))
                .build()
                .is_ok()
        );
        assert_eq!(
            err(
                Dialect::builder("x", Dialect::ansi().lexical().clone()).table_source(SourceSpec {
                    name: name!("s"),
                    node: private("S"),
                    rule: spec::token(name!("stage"))
                })
            ),
            DialectError::UnknownTokenForm {
                name: name!("stage")
            }
        );
        assert_eq!(
            err(Dialect::builder(
                "x",
                lexing_with(&[Symbol::At, Symbol::custom("#").unwrap()])
            )
            .token_form(name!("stage"), Symbol::At)
            .token_form(name!("stage"), Symbol::custom("#").unwrap())),
            DialectError::DuplicateName {
                what: Construct::TokenForm,
                name: "stage".into()
            }
        );
        assert!(
            DialectError::UnknownLevel {
                level: LevelKey::from(name!("nope"))
            }
            .to_string()
            .contains("`nope`")
        );
    }

    fn stage_source(name: &str, node: &str, form: &str) -> SourceSpec {
        SourceSpec {
            name: Name::new(name).unwrap(),
            node: NodeRef::Private(NodeName::new(node).unwrap()),
            rule: spec::token(Name::new(form).unwrap()),
        }
    }

    #[test]
    fn two_token_forms_with_one_prefix_collide_in_the_same_grammar_position() {
        let both = Dialect::builder("x", lexing_with(&[Symbol::At]))
            .token_form(name!("stage"), Symbol::At)
            .token_form(name!("variable"), Symbol::At)
            .table_source(stage_source("stage_source", "StageSource", "stage"))
            .table_source(stage_source(
                "variable_source",
                "VariableSource",
                "variable",
            ))
            .build();
        // One `@word` token cannot say which; the message names the token, not a form.
        assert_eq!(
            both,
            Err(DialectError::AmbiguousForms {
                first: "stage_source".into(),
                second: "variable_source".into(),
                lookahead: "@<word>".into(),
            })
        );
    }

    #[test]
    fn two_token_forms_with_one_prefix_in_different_positions_do_not_collide() {
        // `@stage` as a table, and `@variable value` as a clause after HAVING (D91).
        let dialect = Dialect::builder("x", lexing_with(&[Symbol::At]))
            .token_form(name!("stage"), Symbol::At)
            .token_form(name!("variable"), Symbol::At)
            .table_source(stage_source("stage_source", "StageSource", "stage"))
            .select_clause(ClauseSpec {
                name: name!("variable_clause"),
                anchor: Anchor::After(CoreClause::Having.into()),
                node: NodeRef::Private(node_name!("VariableClause")),
                rule: spec::seq([spec::token(name!("variable")), spec::expr()]),
            })
            .build();
        assert!(dialect.is_ok(), "{dialect:?}");
    }

    #[test]
    fn a_token_form_prefix_matches_a_word_prefix_by_spelling() {
        // `Symbol::Custom("@")` and `Symbol::At` are the same spelling, as the lexer reads them.
        let custom_at = Symbol::Custom("@".into());
        assert!(
            Dialect::builder("x", lexing_with(std::slice::from_ref(&custom_at)))
                .token_form(name!("stage"), Symbol::At)
                .build()
                .is_ok()
        );
        let both = Dialect::builder("x", lexing_with(&[Symbol::At]))
            .token_form(name!("stage"), Symbol::At)
            .token_form(name!("variable"), custom_at)
            .table_source(stage_source("stage_source", "StageSource", "stage"))
            .table_source(stage_source(
                "variable_source",
                "VariableSource",
                "variable",
            ))
            .build();
        assert!(
            matches!(both, Err(DialectError::AmbiguousForms { .. })),
            "{both:?}"
        );
    }

    #[test]
    fn a_word_prefix_that_can_never_work_fails_the_build() {
        use chronicle_lexer::WordPrefixConflict;
        assert_eq!(
            Dialect::builder("x", lexing_with(&[Symbol::Dot])).build(),
            Err(DialectError::InvalidWordPrefix {
                prefix: Symbol::Dot,
                conflict: WordPrefixConflict::CommonSymbol,
            })
        );
        let error = DialectError::InvalidWordPrefix {
            prefix: Symbol::Dot,
            conflict: WordPrefixConflict::CommonSymbol,
        };
        assert!(error.to_string().contains("`.` cannot be a word prefix"));
    }

    #[test]
    fn a_string_prefix_pairing_unicode_escapes_with_backslash_quotes_fails_the_build() {
        use chronicle_lexer::{Escapes, StringContent, StringPrefix, StringPrefixConflict};
        let ue = |escapes| StringPrefix::new("UE", StringContent::UnicodeEscapes, escapes).unwrap();
        let declaring = |prefix: StringPrefix| chronicle_lexer::LexicalConfig {
            string_prefixes: vec![prefix],
            ..Dialect::ansi().lexical().clone()
        };
        let error = Dialect::builder("x", declaring(ue(Escapes::DoubledOrBackslash)))
            .extends(Dialect::ansi())
            .build()
            .unwrap_err();
        assert_eq!(
            error,
            DialectError::InvalidStringPrefix {
                prefix: ue(Escapes::DoubledOrBackslash),
                conflict: StringPrefixConflict::UnicodeEscapesWithBackslashQuotes,
            }
        );
        let message = error.to_string();
        for named in ["`UE`", "UnicodeEscapes", "DoubledOrBackslash"] {
            assert!(message.contains(named), "{message}");
        }
        assert!(
            Dialect::builder("x", declaring(ue(Escapes::Doubled)))
                .extends(Dialect::ansi())
                .build()
                .is_ok()
        );
    }

    #[test]
    fn a_dialect_is_cheap_to_clone_and_crosses_threads() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<Dialect>();
        assert_send_sync::<DialectBuilder>();
        assert_send_sync::<DialectError>();
        let dialect = Dialect::ansi();
        let name = std::thread::spawn({
            let dialect = dialect.clone();
            move || dialect.name().to_owned()
        })
        .join()
        .unwrap();
        assert_eq!(name, "ansi");
    }
}
