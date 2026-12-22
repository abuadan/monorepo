//! A SQL dialect: its name, its language data (words, name rules, type spellings) and the syntax
//! the parser reads, assembled from a base and a list of differences (D90).
//!
//! A [`Dialect`] is built with [`Dialect::builder`]. There is no default base (D74): a dialect
//! names the one it starts from with [`DialectBuilder::extends`] and states only the differences,
//! or extends nothing and registers everything it parses.
//!
//! ```
//! use chronicle_authoring::name;
//! use chronicle_authoring::operator_form::Word;
//! use chronicle_authoring::{Dialect, KeywordClass};
//!
//! use chronicle_authoring::operator_form::Symbol;
//! use chronicle_authoring::LexicalConfig;
//! use chronicle_dialects::ansi;
//!
//! // `@` is a word prefix: lexing, which a dialect states in full (D91).
//! let lexing = LexicalConfig {
//!     word_prefixes: vec![Symbol::At],
//!     ..ansi::dialect().lexical().clone()
//! };
//! let acme = Dialect::builder("acme", lexing)
//!     .extends(&ansi::dialect())
//!     .reserve([Word::other("QUALIFY")])       // a new reserved word
//!     .unreserve([Word::other("USER")])        // an ANSI word this dialect allows as a name
//!     .token_form(name!("stage"), Symbol::At)   // the grammar's name for `@stage`
//!     .build()?;
//!
//! assert_eq!(acme.words().keyword_class("qualify"), Some(KeywordClass::Reserved));
//! assert!(!acme.words().is_reserved_as_name("user"));
//! # Ok::<(), chronicle_authoring::DialectError>(())
//! ```
//!
//! `build` validates, so a typo fails when the dialect is constructed, not in the middle of a parse.

use chronicle_language::{
    DialectLabel, Fold, NameRules, NameRulesBuilder, NameRulesError, TypeSpellings,
    TypeSpellingsBuilder, TypeSpellingsError, Words, WordsBuilder, WordsError,
};
use chronicle_lexer::IdentifierQuote;
use chronicle_parser::extension::ParserExtension;
use chronicle_parser::hook::{SlotOwner, SlotPlace, SyntaxHook};
use chronicle_parser::names::{ClauseKey, LevelKey, Name};
use chronicle_parser::operator_form::{Form, Symbol, Word};
use chronicle_parser::operators::{Level, LevelPlacement, Operator, SetPlacement};
use chronicle_parser::spec::{ClauseSpec, FormSpec, Role, Separator, SourceSpec};
use chronicle_parser::{Parse, Syntax, SyntaxBuilder, SyntaxError, ansi};
use std::{error::Error, fmt, sync::Arc};

pub use chronicle_parser::Construct;

#[derive(Debug, PartialEq, Eq)]
struct DialectConfig {
    name: Box<str>,
    name_rules: NameRules,
    /// The grammar with the words, lexing, type spellings and label it is read with.
    syntax: Syntax,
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
            identifier_quotes: lexical.identifier_quotes.clone(),
            base: Base::Nothing,
            words: Words::builder(),
            name_rules: NameRules::builder(),
            quoted_paths: Vec::new(),
            types: TypeSpellings::builder(),
            syntax: Syntax::builder(DialectLabel::new(name), lexical),
        }
    }

    /// Parse `source` with this dialect's syntax.
    pub fn parse(&self, source: &str) -> Parse {
        chronicle_parser::parse(source, &self.0.syntax)
    }

    /// What the parser reads to parse this dialect. For tools and tests that inspect the grammar;
    /// to parse, call [`Dialect::parse`].
    pub fn syntax(&self) -> &Syntax {
        &self.0.syntax
    }

    /// The data types this dialect spells, in declaration order: those of the dialect it extends
    /// first, then its own. A dialect with no base has only its own (D74).
    pub fn type_spellings(&self) -> &TypeSpellings {
        self.0.syntax.type_spellings()
    }

    /// The words this dialect declares.
    pub fn words(&self) -> &Words {
        self.0.syntax.words()
    }

    /// How this dialect reads and writes names.
    pub fn name_rules(&self) -> &NameRules {
        &self.0.name_rules
    }

    /// This dialect's name, for messages: it can be shown but not compared (D21).
    pub fn label(&self) -> &DialectLabel {
        self.0.syntax.label()
    }

    /// The lexical choices this dialect makes (what `[` means, ...).
    pub fn lexical(&self) -> &chronicle_lexer::LexicalConfig {
        self.0.syntax.lexical()
    }

    /// The name the dialect was built with, as written.
    pub fn name(&self) -> &str {
        &self.0.name
    }
}

/// Parse `source` with `dialect`'s syntax: [`Dialect::parse`] as a free function.
pub fn parse(source: &str, dialect: &Dialect) -> Parse {
    dialect.parse(source)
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

/// Why a dialect could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialectError {
    /// The name is empty or only whitespace.
    EmptyName,
    /// The dialect extends no other dialect and registers no statement, so it has nothing to
    /// parse (D74).
    NoStatements,
    /// Not a valid keyword spelling: letters, digits, `_` and `-`, starting with a letter.
    InvalidWord { word: String },
    /// Listed more than once across `reserve`, `non_reserved` and `unreserve`.
    ConflictingWord { word: String },
    /// A token form's prefix is not a word prefix in the dialect's `LexicalConfig`, so the lexer
    /// never makes the token the form names.
    UndeclaredWordPrefix { prefix: Symbol, form: Name },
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
    InvalidName { what: Construct, name: String },
    /// A name was declared twice.
    DuplicateName { what: Construct, name: String },
    /// A placement names an operator level that does not exist.
    UnknownLevel { level: LevelKey },
    /// A placement names a set operator that does not exist.
    UnknownSetOperator { operator: Word },
    /// A placement names a select clause that does not exist.
    UnknownClause { clause: ClauseKey },
    /// An operator form is empty, malformed, or a multi-word prefix or postfix operator.
    InvalidOperator { form: Form },
    /// The same operator (same position and form) appears twice.
    DuplicateOperator { form: Form },
    /// A rule or operator uses a word the dialect does not declare as a keyword.
    UndeclaredWord { word: Word, used_by: String },
    /// An operator uses a symbol that is neither in the common lexical set nor declared in the
    /// dialect's lexical choices, so the lexer would never read it.
    UndeclaredSymbol {
        symbol: chronicle_lexer::Symbol,
        /// The operator or construct that uses it.
        used_by: String,
    },
    /// Punctuation that is empty or not ASCII punctuation.
    InvalidSymbol { symbol: String },
    /// A rule refers to a token form the dialect did not declare.
    UnknownTokenForm { name: Name },
    /// A role was used where it does not make sense.
    RoleMisused { role: Role, construct: String },
    /// A rule does not begin with a word, symbol or token, so the parser cannot choose it by
    /// lookahead.
    RuleMustStartWithTerminal { construct: String },
    /// Two forms begin with the same terminals within the lookahead.
    AmbiguousForms {
        first: String,
        second: String,
        lookahead: String,
    },
    /// A query term hook begins with a word the dialect does not reserve, so a column of that name
    /// in brackets (`(series)`) would be read as a query. `hook` is the hook's type name.
    QueryTermNotReserved { hook: String, word: Word },
    /// The operator table has more precedence levels than the parser supports, `max`.
    TooManyLevels { max: usize },
    /// The dialect's private node kinds and hook kinds together need more numbers than a node
    /// kind has: at most `max`.
    TooManyNodeKinds { max: usize },
    /// The same hook type was registered twice. `hook` is its type name.
    DuplicateHook { hook: String },
    /// A rule names an extension that was not registered.
    UnknownExtension { name: String },
    /// A clause was added to the slot set of a hook type the dialect does not register. `owner` is
    /// its type name.
    UnknownSlotOwner { owner: String },
    /// [`DialectBuilder::name_parts`] was given a value outside 1 to 3: a relation key has a
    /// catalog, a schema and a name, no more and no fewer than one.
    InvalidNameParts { parts: u8 },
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
            Self::NoStatements => {
                f.write_str("a dialect that extends no other dialect must register a statement")
            }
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
            Self::UnknownSlotOwner { owner } => write!(
                f,
                "a clause belongs to the hook `{owner}`, which is not registered"
            ),
            Self::UnknownExtension { name } => write!(
                f,
                "a rule uses the extension `{name}`, which was not registered with `extension`"
            ),
            Self::UnknownLevel { level } => write!(f, "there is no operator level named `{level}`"),
            Self::UnknownSetOperator { operator } => {
                write!(f, "there is no set operator named `{}`", operator.text())
            }
            Self::UnknownClause { clause } => {
                write!(f, "there is no clause `{clause}` to place another beside")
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
            Self::QueryTermNotReserved { hook, word } => write!(
                f,
                "the query term `{hook}` begins with `{0}`, which the dialect does not reserve; reserve it, or a column named `{0}` in brackets would be read as a query",
                word.text()
            ),
            Self::TooManyLevels { max } => {
                write!(f, "a dialect can have at most {max} operator levels")
            }
            Self::TooManyNodeKinds { max } => {
                write!(f, "a dialect can have at most {max} node kinds of its own")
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
    /// The lexing's identifier quotes, which name rules write names with.
    identifier_quotes: Vec<IdentifierQuote>,
    base: Base,
    words: WordsBuilder,
    name_rules: NameRulesBuilder,
    /// Kept beside `name_rules` too, to check each against the dialect's identifier quotes.
    quoted_paths: Vec<IdentifierQuote>,
    types: TypeSpellingsBuilder,
    syntax: SyntaxBuilder,
}

/// What a dialect starts from.
#[derive(Debug, Clone)]
enum Base {
    /// Nothing: the dialect has only what it registers (D74).
    Nothing,
    /// SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. The
    /// parser's ANSI parts.
    AnsiGrammar,
    Dialect(Dialect),
}

impl DialectBuilder {
    /// Start from `base`: its words, name rules, type spellings and syntax are inherited, and this
    /// dialect states its differences. Its lexing is not inherited (D91).
    pub fn extends(mut self, base: &Dialect) -> Self {
        self.base = Base::Dialect(base.clone());
        self
    }

    /// SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. Start
    /// from the ANSI parts the parser holds (its words, name rules, type spellings and grammar
    /// tables). Only `chronicle_dialects::ansi` calls this; every other dialect extends a dialect.
    pub fn ansi_grammar(mut self) -> Self {
        self.base = Base::AnsiGrammar;
        self
    }

    /// Words that are reserved keywords in this dialect and cannot be names.
    pub fn reserve<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.words = self.words.reserve(words);
        self
    }

    /// Words that are keywords in this dialect but may still be names.
    pub fn non_reserved<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.words = self.words.non_reserved(words);
        self
    }

    /// Base words this dialect allows as names; they keep their keyword class.
    pub fn unreserve<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.words = self.words.unreserve(words);
        self
    }

    /// Name a prefixed word: `name` is how rules refer to a `PrefixedWord` token with `prefix`
    /// (`stage` for `@stage`). The prefix must be one of the dialect's word prefixes.
    pub fn token_form(mut self, name: Name, prefix: Symbol) -> Self {
        self.syntax = self.syntax.token_form(name, prefix);
        self
    }

    /// Add an operator level, placed relative to an existing one.
    pub fn operator_level(mut self, level: Level, placement: LevelPlacement) -> Self {
        self.syntax = self.syntax.operator_level(level, placement);
        self
    }

    /// Add an operator to an existing level.
    pub fn operator(mut self, level: impl Into<LevelKey>, operator: Operator) -> Self {
        self.syntax = self.syntax.operator(level, operator);
        self
    }

    /// Add a data type spelling.
    pub fn data_type(mut self, spec: chronicle_language::TypeSpec) -> Self {
        self.types = self.types.spelling(spec);
        self
    }

    /// How unquoted names fold (inherited when not set).
    pub fn fold(mut self, fold: Fold) -> Self {
        self.name_rules = self.name_rules.fold(fold);
        self
    }

    /// SCAFFOLD(M21-03): remove when binding options state the schemas an engine searches (D50).
    /// The schema an unqualified name resolves in.
    pub fn default_schema(mut self, schema: &str) -> Self {
        self.name_rules = self.name_rules.default_schema(schema);
        self
    }

    /// How many parts a relation name may have, 1 to 3.
    pub fn name_parts(mut self, parts: u8) -> Self {
        self.name_rules = self.name_rules.name_parts(parts);
        self
    }

    /// Read a name quoted with `quote` as a dotted path rather than one part.
    pub fn quoted_path(mut self, quote: IdentifierQuote) -> Self {
        self.quoted_paths.push(quote);
        self.name_rules = self.name_rules.quoted_path(quote);
        self
    }

    /// Add a set operator, placed relative to an existing one.
    pub fn set_operator(mut self, word: impl Into<Word>, placement: SetPlacement) -> Self {
        self.syntax = self.syntax.set_operator(word, placement);
        self
    }

    /// Add a clause to SELECT, placed relative to an existing clause.
    pub fn select_clause(mut self, clause: ClauseSpec) -> Self {
        self.syntax = self.syntax.select_clause(clause);
        self
    }

    /// Add a statement form, chosen by its first words.
    pub fn statement_form(mut self, form: FormSpec) -> Self {
        self.syntax = self.syntax.statement_form(form);
        self
    }

    /// Add a join form to `FROM`, chosen by its first words.
    pub fn join_form(mut self, form: FormSpec) -> Self {
        self.syntax = self.syntax.join_form(form);
        self
    }

    /// Add a statement parsed by a hook, chosen by the hook's first words (D73).
    pub fn statement(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.statement(hook);
        self
    }

    /// Add a clause parsed by a hook to the slot set `Owner` owns, at `place` among the clauses it
    /// has: `.clause::<ansi::Select>(Qualify, After(CoreClause::Having))`. The set is keyed by the
    /// type that owns it and a clause by its hook's type, so neither has a name (D90).
    pub fn clause<Owner: SlotOwner>(
        mut self,
        hook: impl SyntaxHook,
        place: impl Into<SlotPlace>,
    ) -> Self {
        self.syntax = self.syntax.clause::<Owner>(hook, place);
        self
    }

    /// Add an expression that stands by itself, parsed by a hook.
    pub fn expression(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.expression(hook);
        self
    }

    /// Add an expression form that takes the operand on its right, binding as `level` does. A plain
    /// prefix operator belongs in the operator table ([`operator`](Self::operator)).
    pub fn prefix(mut self, level: impl Into<LevelKey>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.prefix(level, hook);
        self
    }

    /// Add a form between operands that the operator table cannot express, binding as `level` does.
    pub fn infix(mut self, level: impl Into<LevelKey>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.infix(level, hook);
        self
    }

    /// Add a form after an operand that the operator table cannot express, binding as `level` does.
    pub fn postfix(mut self, level: impl Into<LevelKey>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.postfix(level, hook);
        self
    }

    /// Add a form a table in `FROM` can take, parsed by a hook. The engine reads the alias after it.
    pub fn table_factor(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.table_factor(hook);
        self
    }

    /// Add a join to `FROM`, parsed by a hook.
    pub fn join(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.join(hook);
        self
    }

    /// Add a form, parsed by a hook, that can stand where a `SELECT` does: as a query statement, a
    /// subquery or an operand of a set operator.
    pub fn query_term(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.query_term(hook);
        self
    }

    /// Enable a separator between statements, beside those of the base: `;`, or a batch word such
    /// as T-SQL's `GO`. A dialect that extends nothing has none until it enables one.
    pub fn separator(mut self, separator: Separator) -> Self {
        self.syntax = self.syntax.separator(separator);
        self
    }

    /// Register an extension under `name`, for rules to run with `Primitive::Extension`.
    pub fn extension(mut self, name: Name, extension: impl ParserExtension + 'static) -> Self {
        self.syntax = self.syntax.extension(name, extension);
        self
    }

    /// Add an expression form, chosen by its first words.
    pub fn expression_form(mut self, form: FormSpec) -> Self {
        self.syntax = self.syntax.expression_form(form);
        self
    }

    /// Add a form a table in `FROM` can take.
    pub fn table_source(mut self, source: SourceSpec) -> Self {
        self.syntax = self.syntax.table_source(source);
        self
    }

    /// Check every part against the others and assemble the dialect; each layer's errors come out
    /// as [`DialectError`] variants.
    pub fn build(self) -> Result<Dialect, DialectError> {
        if self.name.trim().is_empty() {
            return Err(DialectError::EmptyName);
        }
        let (mut name_rules, mut words, mut types, mut syntax) =
            (self.name_rules, self.words, self.types, self.syntax);
        match &self.base {
            Base::Nothing => {}
            Base::AnsiGrammar => {
                name_rules = name_rules.extends(&ansi::name_rules());
                words = words.extends(&ansi::words());
                types = types.extends(&ansi::type_spellings());
                syntax = syntax.ansi_grammar();
            }
            Base::Dialect(base) => {
                name_rules = name_rules.extends(base.name_rules());
                words = words.extends(base.words());
                types = types.extends(base.type_spellings());
                syntax = syntax.extends(base.syntax());
            }
        }
        let name_rules = name_rules
            .identifier_quotes(self.identifier_quotes.iter().copied())
            .build()?;
        let syntax = syntax.build(words.build()?, types.build()?)?;
        if !syntax.has_statements() {
            return Err(DialectError::NoStatements);
        }
        if let Some(quote) = self
            .quoted_paths
            .into_iter()
            .find(|quote| !self.identifier_quotes.contains(quote))
        {
            return Err(DialectError::QuotedPathForUndeclaredQuote { quote });
        }
        Ok(Dialect(Arc::new(DialectConfig {
            name: self.name.into_boxed_str(),
            name_rules,
            syntax,
        })))
    }
}

impl From<WordsError> for DialectError {
    fn from(error: WordsError) -> Self {
        match error {
            WordsError::InvalidWord { word } => Self::InvalidWord { word },
            WordsError::ConflictingWord { word } => Self::ConflictingWord { word },
        }
    }
}

impl From<NameRulesError> for DialectError {
    fn from(error: NameRulesError) -> Self {
        match error {
            NameRulesError::InvalidNameParts { parts } => Self::InvalidNameParts { parts },
        }
    }
}

impl From<TypeSpellingsError> for DialectError {
    fn from(error: TypeSpellingsError) -> Self {
        match error {
            TypeSpellingsError::InvalidSpelling { spelling } => Self::InvalidName {
                what: Construct::Type,
                name: spelling,
            },
            TypeSpellingsError::DuplicateSpelling { spelling } => Self::DuplicateName {
                what: Construct::Type,
                name: spelling,
            },
        }
    }
}

impl From<SyntaxError> for DialectError {
    fn from(error: SyntaxError) -> Self {
        match error {
            SyntaxError::InvalidWordPrefix { prefix, conflict } => {
                Self::InvalidWordPrefix { prefix, conflict }
            }
            SyntaxError::InvalidStringPrefix { prefix, conflict } => {
                Self::InvalidStringPrefix { prefix, conflict }
            }
            SyntaxError::UndeclaredWordPrefix { prefix, form } => {
                Self::UndeclaredWordPrefix { prefix, form }
            }
            SyntaxError::InvalidName { what, name } => Self::InvalidName { what, name },
            SyntaxError::DuplicateName { what, name } => Self::DuplicateName { what, name },
            SyntaxError::UnknownLevel { level } => Self::UnknownLevel { level },
            SyntaxError::UnknownSetOperator { operator } => Self::UnknownSetOperator { operator },
            SyntaxError::UnknownClause { clause } => Self::UnknownClause { clause },
            SyntaxError::InvalidOperator { form } => Self::InvalidOperator { form },
            SyntaxError::DuplicateOperator { form } => Self::DuplicateOperator { form },
            SyntaxError::UndeclaredWord { word, used_by } => Self::UndeclaredWord { word, used_by },
            SyntaxError::UndeclaredSymbol { symbol, used_by } => {
                Self::UndeclaredSymbol { symbol, used_by }
            }
            SyntaxError::InvalidSymbol { symbol } => Self::InvalidSymbol { symbol },
            SyntaxError::UnknownTokenForm { name } => Self::UnknownTokenForm { name },
            SyntaxError::RoleMisused { role, construct } => Self::RoleMisused { role, construct },
            SyntaxError::RuleMustStartWithTerminal { construct } => {
                Self::RuleMustStartWithTerminal { construct }
            }
            SyntaxError::AmbiguousForms {
                first,
                second,
                lookahead,
            } => Self::AmbiguousForms {
                first,
                second,
                lookahead,
            },
            SyntaxError::QueryTermNotReserved { hook, word } => {
                Self::QueryTermNotReserved { hook, word }
            }
            SyntaxError::TooManyLevels { max } => Self::TooManyLevels { max },
            SyntaxError::TooManyNodeKinds { max } => Self::TooManyNodeKinds { max },
            SyntaxError::DuplicateHook { hook } => Self::DuplicateHook { hook },
            SyntaxError::UnknownExtension { name } => Self::UnknownExtension { name },
            SyntaxError::UnknownSlotOwner { owner } => Self::UnknownSlotOwner { owner },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::QuotedName;
    use crate::names::NodeName;
    use crate::names::{AnsiLevel, ClauseKey};
    use crate::operator_form::{Form, Symbol, Word};
    use crate::operators::{Assoc, OpKind};
    use crate::spec::{self, Anchor, CoreClause, NodeRef};
    use chronicle_language::{Keyword, KeywordClass};
    use chronicle_lexer::DollarQuotes;
    use chronicle_parser::{name, node_name};
    use chronicle_syntax::SyntaxKind;

    /// SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. The ANSI
    /// dialect, as `chronicle_dialects::ansi::dialect` builds it.
    fn ansi() -> Dialect {
        Dialect::builder("ansi", chronicle_parser::ansi::lexical())
            .ansi_grammar()
            .build()
            .unwrap()
    }

    /// ANSI's lexing with the word prefixes `prefixes`.
    fn lexing_with(prefixes: &[Symbol]) -> chronicle_lexer::LexicalConfig {
        chronicle_lexer::LexicalConfig {
            word_prefixes: prefixes.to_vec(),
            ..ansi().lexical().clone()
        }
    }

    /// `ansi`'s lexing, plus `symbols` declared.
    fn declaring(symbols: &[Symbol]) -> chronicle_lexer::LexicalConfig {
        let ansi = ansi().lexical().clone();
        chronicle_lexer::LexicalConfig {
            symbols: [ansi.symbols.clone(), symbols.to_vec()].concat(),
            ..ansi
        }
    }

    #[test]
    fn the_ansi_baseline_matches_the_keyword_tables() {
        let ansi = ansi();
        assert_eq!(ansi.name(), "ansi");
        assert_eq!(
            ansi.words().keyword_class("select"),
            Some(KeywordClass::Reserved)
        );
        assert_eq!(
            ansi.words().keyword_class("ABSOLUTE"),
            Some(KeywordClass::NonReserved)
        );
        assert_eq!(ansi.words().keyword_class("qualify"), None);
        assert_eq!(ansi.words().keyword_class("frobnicate"), None);
        assert!(ansi.words().is_reserved_as_name("From"));
        // Reserved in SQL:2023 but allowed as a name here, as before.
        assert_eq!(
            ansi.words().keyword_class("date"),
            Some(KeywordClass::Reserved)
        );
        assert!(!ansi.words().is_reserved_as_name("date"));
        assert!(!ansi.words().is_reserved_as_name("qualify"));
        assert!(ansi.syntax().token_forms().is_empty());
    }

    #[test]
    fn a_dialect_states_only_its_differences() {
        let acme = Dialect::builder("acme", lexing_with(&[Symbol::At]))
            .extends(&ansi())
            .reserve([Word::other("sample")])
            .non_reserved([Word::other("Vector")])
            .unreserve([Word::other("set"), Word::other("user")])
            .token_form(name!("at"), Symbol::At)
            .build()
            .unwrap();
        assert_eq!(
            acme.words().keyword_class("SAMPLE"),
            Some(KeywordClass::Reserved)
        );
        assert!(acme.words().is_reserved_as_name("sample"));
        assert_eq!(
            acme.words().keyword_class("vector"),
            Some(KeywordClass::NonReserved)
        );
        assert!(!acme.words().is_reserved_as_name("vector"));
        // `SET` stays a keyword but may be a name; `USER` is untouched apart from that.
        assert_eq!(
            acme.words().keyword_class("set"),
            Some(KeywordClass::Reserved)
        );
        assert!(!acme.words().is_reserved_as_name("SET"));
        assert_eq!(
            acme.words().keyword_class("user"),
            Some(KeywordClass::Reserved)
        );
        assert!(!acme.words().is_reserved_as_name("user"));
        assert_eq!(acme.syntax().token_forms()[0].prefix, Symbol::At);
        // Everything else is the baseline.
        assert!(acme.words().is_reserved_as_name("select"));
        assert_eq!(acme.words().keyword_class("qualify"), None);
    }

    /// A dialect states its whole lexing; extending another inherits its syntax, never its lexing
    /// (D91).
    #[test]
    fn lexing_is_stated_by_each_dialect_and_never_inherited() {
        assert_eq!(ansi().lexical().dollar_quotes, DollarQuotes::Absent);
        let quoting_lexical = chronicle_lexer::LexicalConfig {
            dollar_quotes: DollarQuotes::Strings,
            ..ansi().lexical().clone()
        };
        let quoting = Dialect::builder("quoting", quoting_lexical.clone())
            .extends(&ansi())
            .build()
            .unwrap();
        assert_eq!(quoting.lexical(), &quoting_lexical);
        let child = Dialect::builder("child", ansi().lexical().clone())
            .extends(&quoting)
            .build()
            .unwrap();
        assert_eq!(child.lexical().dollar_quotes, DollarQuotes::Absent);
    }

    #[test]
    fn unquoted_names_fold_to_upper_case_unless_the_dialect_says_otherwise() {
        assert_eq!(ansi().name_rules().fold(), Fold::Upper);
        let lower = Dialect::builder("lower", ansi().lexical().clone())
            .extends(&ansi())
            .fold(Fold::Lower)
            .build()
            .unwrap();
        assert_eq!(lower.name_rules().fold(), Fold::Lower);
        let child = Dialect::builder("child", ansi().lexical().clone())
            .extends(&lower)
            .build()
            .unwrap();
        assert_eq!(child.name_rules().fold(), Fold::Lower);
        let exact = Dialect::builder("exact", ansi().lexical().clone())
            .extends(&child)
            .fold(Fold::None)
            .build()
            .unwrap();
        assert_eq!(exact.name_rules().fold(), Fold::None);
    }

    #[test]
    fn default_schema_and_name_parts_are_declared_and_inherited() {
        assert_eq!(ansi().name_rules().default_schema(), None);
        assert_eq!(ansi().name_rules().name_parts(), 3);
        let base = Dialect::builder("base", ansi().lexical().clone())
            .extends(&ansi())
            .default_schema("public")
            .name_parts(2)
            .build()
            .unwrap();
        assert_eq!(base.name_rules().default_schema(), Some("public"));
        assert_eq!(base.name_rules().name_parts(), 2);
        let child = Dialect::builder("child", ansi().lexical().clone())
            .extends(&base)
            .build()
            .unwrap();
        assert_eq!(child.name_rules().default_schema(), Some("public"));
        assert_eq!(child.name_rules().name_parts(), 2);
        let grandchild = Dialect::builder("grandchild", ansi().lexical().clone())
            .extends(&child)
            .default_schema("main")
            .name_parts(3)
            .build()
            .unwrap();
        assert_eq!(grandchild.name_rules().default_schema(), Some("main"));
        assert_eq!(grandchild.name_rules().name_parts(), 3);
    }

    #[test]
    fn name_parts_outside_one_to_three_is_rejected() {
        for parts in [0, 4, 255] {
            assert_eq!(
                Dialect::builder("d", ansi().lexical().clone())
                    .extends(&ansi())
                    .name_parts(parts)
                    .build()
                    .unwrap_err(),
                DialectError::InvalidNameParts { parts }
            );
        }
        for parts in 1..=3 {
            assert!(
                Dialect::builder("d", ansi().lexical().clone())
                    .extends(&ansi())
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
                ..ansi().lexical().clone()
            },
        )
        .extends(&ansi())
        .quoted_path(Backtick)
        .build()
        .unwrap();
        assert_eq!(
            bigquery.name_rules().quoted_name(Backtick),
            QuotedName::Path
        );
        assert_eq!(
            bigquery.name_rules().quoted_name(DoubleQuote),
            QuotedName::OnePart
        );
        assert_eq!(
            ansi().name_rules().quoted_name(DoubleQuote),
            QuotedName::OnePart
        );
        let child = Dialect::builder("child", bigquery.lexical().clone())
            .extends(&bigquery)
            .build()
            .unwrap();
        assert_eq!(child.name_rules().quoted_name(Backtick), QuotedName::Path);
        assert_eq!(
            Dialect::builder("d", ansi().lexical().clone())
                .extends(&ansi())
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
                ..ansi().lexical().clone()
            },
        )
        .extends(&ansi())
        .quoted_path(Backtick)
        .build()
        .unwrap();
        let child = Dialect::builder(
            "child",
            chronicle_lexer::LexicalConfig {
                identifier_quotes: vec![DoubleQuote],
                ..ansi().lexical().clone()
            },
        )
        .extends(&base)
        .build()
        .unwrap();
        assert_eq!(
            child.name_rules().quoted_name(Backtick),
            QuotedName::OnePart
        );
    }

    #[test]
    fn extends_inherits_a_base_and_later_layers_win() {
        let base = Dialect::builder("base", lexing_with(&[Symbol::At]))
            .extends(&ansi())
            .reserve([Word::other("QUALIFY")])
            .token_form(name!("at"), Symbol::At)
            .build()
            .unwrap();
        let derived = Dialect::builder(
            "derived",
            lexing_with(&[Symbol::At, Symbol::custom("#").unwrap()]),
        )
        .extends(&base.clone())
        .unreserve([Word::other("qualify")])
        .token_form(name!("hash"), Symbol::custom("#").unwrap())
        .build()
        .unwrap();
        assert!(base.words().is_reserved_as_name("qualify"));
        assert!(!derived.words().is_reserved_as_name("qualify"));
        assert_eq!(
            derived.words().keyword_class("qualify"),
            Some(KeywordClass::Reserved)
        );
        assert_eq!(derived.syntax().token_forms().len(), 2);
    }

    #[test]
    fn build_rejects_mistakes_with_a_message_that_names_them() {
        let err = |builder: DialectBuilder| builder.build().unwrap_err();
        assert_eq!(
            err(Dialect::builder("  ", ansi().lexical().clone()).extends(&ansi())),
            DialectError::EmptyName
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .reserve([Word::other("not a word")])),
            DialectError::InvalidWord {
                word: "NOT A WORD".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .reserve([Word::other("1abc")])),
            DialectError::InvalidWord {
                word: "1ABC".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .reserve([Word::other("SAMPLE")])
                .unreserve([Word::other("sample")])),
            DialectError::ConflictingWord {
                word: "SAMPLE".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .reserve([Word::other("A"), Word::other("a")])),
            DialectError::ConflictingWord { word: "A".into() }
        );
        // A token form names a word prefix the lexing declares; otherwise the lexer never makes
        // the token it names.
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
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
    fn a_dialect_prints_its_name() {
        assert_eq!(ansi().to_string(), "ansi");
    }

    fn names(dialect: &Dialect) -> Vec<String> {
        dialect
            .syntax()
            .select_clauses()
            .iter()
            .map(|slot| slot.key().to_string())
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
        let ansi = ansi();
        assert_eq!(
            names(&ansi),
            [
                "from", "where", "group_by", "having", "window", "order_by", "limit"
            ]
        );
        assert!(ansi.syntax().table_sources().is_empty());
        assert_eq!(ansi.syntax().private_kind("StageName"), None);
        let levels: Vec<_> = ansi
            .syntax()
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
            .extends(&ansi())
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
            .syntax()
            .operators()
            .levels()
            .iter()
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(levels[6..9], ["additive", "pipe", "multiplicative"]);
        let table = flux.syntax().operators();
        let pipe = table.longest_match(OpKind::Infix, &["|>"]).unwrap().1;
        let plus = table.longest_match(OpKind::Infix, &["+"]).unwrap().1;
        let times = table.longest_match(OpKind::Infix, &["*"]).unwrap().1;
        assert!(plus.right < pipe.left && pipe.right < times.left);
        let (_, _, used) = table
            .longest_match(OpKind::Infix, &["is", "of", "type", "x"])
            .unwrap();
        assert_eq!(used, 3);
        assert_eq!(
            flux.syntax().private_kind("PipeExpr"),
            Some(SyntaxKind::CORE_END)
        );
        // The base is not changed by a derived dialect.
        assert!(
            ansi()
                .syntax()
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
            .extends(&ansi())
            .operator_level(a, LevelPlacement::TighterThan(AnsiLevel::Additive.into()))
            .operator_level(b, LevelPlacement::TighterThan(AnsiLevel::Additive.into()))
            .build()
            .unwrap();
        let order = |d: &Dialect| -> Vec<String> {
            d.syntax()
                .operators()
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
            .extends(&base)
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
        let ok = Dialect::builder("x", ansi().lexical().clone())
            .extends(&ansi())
            .reserve([Word::other("SAMPLE")])
            .select_clause(grouped(NodeRef::Private(node_name!("SampleSize"))))
            .build()
            .unwrap();
        assert!(ok.syntax().private_kind("SampleSize").is_some());
        // A clause role cannot be used for a node inside a rule, and a role meant for inside a
        // rule cannot be a clause.
        let bad = Dialect::builder("x", ansi().lexical().clone())
            .extends(&ansi())
            .reserve([Word::other("SAMPLE")])
            .select_clause(grouped(NodeRef::Role(Role::Where)))
            .build();
        assert!(
            matches!(bad, Err(DialectError::RoleMisused { .. })),
            "{bad:?}"
        );
        let bad = Dialect::builder("x", ansi().lexical().clone())
            .extends(&ansi())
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
        let dialect = Dialect::builder("x", ansi().lexical().clone())
            .extends(&ansi())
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
        let clause = |name: &str, anchor| {
            ClauseSpec::new(
                Name::new(name).unwrap(),
                anchor,
                NodeRef::Private(NodeName::new(&format!("{}Clause", name.to_uppercase())).unwrap()),
                spec::seq([spec::word(Word::other(name)), spec::expr()]),
            )
        };
        let dialect = Dialect::builder("x", ansi().lexical().clone())
            .extends(&ansi())
            .reserve([Word::other("SAMPLE"), Word::other("LOOKUP")])
            .select_clause(clause("sample", Anchor::Before(CoreClause::Where.into())))
            .select_clause(clause("lookup", Anchor::After(name!("sample").into())))
            .build()
            .unwrap();
        assert_eq!(names(&dialect)[..4], ["from", "sample", "lookup", "where"]);
        let derived = Dialect::builder("y", ansi().lexical().clone())
            .extends(&dialect)
            .build()
            .unwrap();
        assert_eq!(names(&derived)[1], "sample");
        assert_eq!(
            derived.syntax().private_kind("LOOKUPClause"),
            Some(SyntaxKind::CORE_END + 1)
        );
    }

    #[test]
    fn syntax_mistakes_are_rejected_with_a_message_that_names_them() {
        let clause = |name: &str, anchor: Anchor, node: NodeRef, rule: spec::Rule| {
            ClauseSpec::new(Name::new(name).unwrap(), anchor, node, rule)
        };
        let after = |name: &str| Anchor::After(ClauseKey::from(Name::new(name).unwrap()));
        let private = |name: &str| NodeRef::Private(NodeName::new(name).unwrap());
        let err = |b: DialectBuilder| b.build().unwrap_err();
        let sample_rule = || spec::seq([spec::word(Word::other("SAMPLE")), spec::expr()]);
        let sampled = || {
            Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .reserve([Word::other("SAMPLE")])
        };

        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .operator_level(
                    pipe_level(),
                    LevelPlacement::TighterThan(name!("nope").into())
                )),
            DialectError::UnknownLevel {
                level: LevelKey::from(name!("nope"))
            }
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .operator(
                    name!("nope"),
                    Operator::infix(Symbol::custom("??").unwrap())
                )),
            DialectError::UnknownLevel {
                level: LevelKey::from(name!("nope"))
            }
        );
        // An operator may use only a symbol the dialect's lexing reads.
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .operator(AnsiLevel::Additive, Operator::infix(Symbol::PipeForward))),
            DialectError::UndeclaredSymbol {
                symbol: Symbol::PipeForward,
                used_by: "the operator `|>`".to_owned(),
            }
        );
        assert!(
            Dialect::builder("x", declaring(&[Symbol::PipeForward]))
                .extends(&ansi())
                .operator(AnsiLevel::Additive, Operator::infix(Symbol::PipeForward))
                .build()
                .is_ok()
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .operator(AnsiLevel::Additive, Operator::infix(Symbol::Plus))),
            DialectError::DuplicateOperator {
                form: Symbol::Plus.into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .operator(
                    AnsiLevel::Additive,
                    Operator::infix(Word::other("FROBNICATE"))
                )),
            DialectError::UndeclaredWord {
                word: Word::other("FROBNICATE"),
                used_by: "operator `FROBNICATE`".into()
            }
        );
        assert_eq!(
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .operator(
                    AnsiLevel::Additive,
                    Operator::prefix(Form::words([Keyword::Is, Keyword::Not]))
                )),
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
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .select_clause(clause(
                    "sample",
                    after("having"),
                    private("Sample"),
                    sample_rule()
                ))),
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
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .select_clause(clause(
                    "again",
                    after("having"),
                    private("Again"),
                    spec::seq([
                        spec::word(Keyword::Group),
                        spec::word(Keyword::By),
                        spec::expr()
                    ])
                ))),
            DialectError::AmbiguousForms {
                first: "group_by".into(),
                second: "again".into(),
                lookahead: "GROUP BY".into()
            }
        );
        // But a longer form beginning with a core word is fine: `LIMIT BY`.
        assert!(
            Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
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
            err(Dialect::builder("x", ansi().lexical().clone())
                .extends(&ansi())
                .table_source(SourceSpec::new(
                    name!("s"),
                    private("S"),
                    spec::token(name!("stage"))
                ))),
            DialectError::UnknownTokenForm {
                name: name!("stage")
            }
        );
        assert_eq!(
            err(Dialect::builder(
                "x",
                lexing_with(&[Symbol::At, Symbol::custom("#").unwrap()])
            )
            .extends(&ansi())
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
        SourceSpec::new(
            Name::new(name).unwrap(),
            NodeRef::Private(NodeName::new(node).unwrap()),
            spec::token(Name::new(form).unwrap()),
        )
    }

    #[test]
    fn two_token_forms_with_one_prefix_collide_in_the_same_grammar_position() {
        let both = Dialect::builder("x", lexing_with(&[Symbol::At]))
            .extends(&ansi())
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
            .extends(&ansi())
            .token_form(name!("stage"), Symbol::At)
            .token_form(name!("variable"), Symbol::At)
            .table_source(stage_source("stage_source", "StageSource", "stage"))
            .select_clause(ClauseSpec::new(
                name!("variable_clause"),
                Anchor::After(CoreClause::Having.into()),
                NodeRef::Private(node_name!("VariableClause")),
                spec::seq([spec::token(name!("variable")), spec::expr()]),
            ))
            .build();
        assert!(dialect.is_ok(), "{dialect:?}");
    }

    #[test]
    fn a_token_form_prefix_matches_a_word_prefix_by_spelling() {
        // `Symbol::Custom("@")` and `Symbol::At` are the same spelling, as the lexer reads them.
        let custom_at = Symbol::Custom("@".into());
        assert!(
            Dialect::builder("x", lexing_with(std::slice::from_ref(&custom_at)))
                .extends(&ansi())
                .token_form(name!("stage"), Symbol::At)
                .build()
                .is_ok()
        );
        let both = Dialect::builder("x", lexing_with(&[Symbol::At]))
            .extends(&ansi())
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
            Dialect::builder("x", lexing_with(&[Symbol::Dot]))
                .extends(&ansi())
                .build(),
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
            ..ansi().lexical().clone()
        };
        let error = Dialect::builder("x", declaring(ue(Escapes::DoubledOrBackslash)))
            .extends(&ansi())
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
                .extends(&ansi())
                .build()
                .is_ok()
        );
    }

    /// `VACUUM [schema]`: a statement hook that needs one word.
    #[derive(Debug)]
    struct Vacuum;

    impl chronicle_parser::hook::SyntaxHook for Vacuum {
        fn first_words(&self) -> chronicle_parser::hook::FirstWords {
            chronicle_parser::hook::FirstWords::word(Word::other("VACUUM"))
        }

        fn parse(
            &self,
            p: &mut chronicle_parser::hook::ParserApi<'_>,
        ) -> Result<(), chronicle_parser::hook::Reported> {
            p.wrap(p.node_self(), |p| {
                p.expect(&spec::Terminal::Word(Word::other("VACUUM")))
            })
        }
    }

    /// A dialect that extends nothing holds only what it registers (D74): its one word and its
    /// one statement, and none of ANSI's words, operator levels or statement forms.
    #[test]
    fn a_dialect_with_no_base_holds_only_what_it_registers() {
        let vacuum = Dialect::builder("vacuum", ansi().lexical().clone())
            .non_reserved([Word::other("VACUUM")])
            .statement(Vacuum)
            .build()
            .unwrap();
        assert!(vacuum.words().is_declared("vacuum"));
        assert!(!vacuum.words().is_declared("select"));
        assert_eq!(vacuum.words().keyword_class("from"), None);
        assert!(vacuum.syntax().operators().levels().is_empty());
        assert!(vacuum.syntax().statement_forms().is_empty());
        assert!(vacuum.syntax().select_clauses().is_empty());
        assert_eq!(vacuum.syntax().hooks().len(), 1);
        assert!(vacuum.parse("VACUUM").errors().is_empty());
        assert!(!vacuum.parse("SELECT 1").errors().is_empty());
    }

    /// Every place's builder method registers the hook at that place.
    #[test]
    fn a_hook_is_registered_at_the_place_its_method_names() {
        use chronicle_parser::hook::{After, HookPlace, HookType};
        let base = || {
            Dialect::builder("vacuum", ansi().lexical().clone())
                .extends(&ansi())
                .reserve([Word::other("VACUUM")])
        };
        let level = || LevelKey::from(AnsiLevel::Unary);
        let having = || After(CoreClause::Having);
        let is_clause = |place: &HookPlace| {
            matches!(place, HookPlace::Clause { owner, at }
                if HookType::name(owner) == "Select" && *at == having().into())
        };
        let place = |builder: DialectBuilder| {
            let dialect = builder.build().unwrap();
            dialect.syntax().hooks()[0].place().clone()
        };
        assert!(is_clause(&place(
            base().clause::<ansi::Select>(Vacuum, having())
        )));
        for (builder, expected) in [
            (base().statement(Vacuum), HookPlace::Statement),
            (base().expression(Vacuum), HookPlace::Expression),
            (base().prefix(level(), Vacuum), HookPlace::Prefix(level())),
            (base().infix(level(), Vacuum), HookPlace::Infix(level())),
            (base().postfix(level(), Vacuum), HookPlace::Postfix(level())),
            (base().table_factor(Vacuum), HookPlace::TableFactor),
            (base().join(Vacuum), HookPlace::Join),
            (base().query_term(Vacuum), HookPlace::QueryTerm),
        ] {
            assert_eq!(place(builder), expected);
        }
        let batches = base()
            .separator(Separator::BatchLine(Word::other("VACUUM")))
            .build()
            .unwrap();
        assert_eq!(batches.syntax().separators().len(), 2);
    }

    /// A dialect whose node kinds do not fit the numbers above the core's fails `build()` with
    /// `DialectError::TooManyNodeKinds`, never a saturated kind (M20-16).
    #[test]
    fn a_dialect_with_more_node_kinds_than_fit_fails_to_build() {
        let free = usize::from(u16::MAX - SyntaxKind::CORE_END) + 1;
        // `Big` and the `free - 1` nodes inside it take every number, so the hook does not fit.
        let nodes = (0..free - 1).map(|index| {
            let node = NodeName::new(&format!("N{index}")).unwrap();
            spec::node(NodeRef::Private(node), spec::word(Word::other("BIG")))
        });
        let big = FormSpec::new(
            name!("big"),
            NodeRef::Private(node_name!("Big")),
            spec::seq(std::iter::once(spec::word(Word::other("BIG"))).chain(nodes)),
        );
        let built = Dialect::builder("big", ansi().lexical().clone())
            .reserve([Word::other("BIG"), Word::other("VACUUM")])
            .statement_form(big)
            .statement(Vacuum)
            .build();
        assert!(
            matches!(built, Err(DialectError::TooManyNodeKinds { max }) if max == free),
            "{built:?}"
        );
    }

    /// The same dialect extending ANSI has ANSI's words, levels and statements too.
    #[test]
    fn a_dialect_that_extends_ansi_has_ansi_too() {
        let vacuum = Dialect::builder("vacuum", ansi().lexical().clone())
            .extends(&ansi())
            .non_reserved([Word::other("VACUUM")])
            .statement(Vacuum)
            .build()
            .unwrap();
        assert!(vacuum.words().is_declared("vacuum"));
        assert_eq!(
            vacuum.words().keyword_class("select"),
            Some(KeywordClass::Reserved)
        );
        assert_eq!(
            vacuum.syntax().operators().levels().len(),
            ansi().syntax().operators().levels().len()
        );
        assert_eq!(
            vacuum.syntax().statement_forms().len(),
            ansi().syntax().statement_forms().len()
        );
        assert!(vacuum.parse("VACUUM").errors().is_empty());
        assert!(vacuum.parse("SELECT 1").errors().is_empty());
    }

    /// A dialect that extends nothing and registers no statement has nothing to parse (D74).
    #[test]
    fn a_dialect_with_no_base_and_no_statement_fails_to_build() {
        let empty = Dialect::builder("empty", ansi().lexical().clone())
            .non_reserved([Word::other("VACUUM")])
            .build();
        assert_eq!(empty, Err(DialectError::NoStatements));
        assert_eq!(
            DialectError::NoStatements.to_string(),
            "a dialect that extends no other dialect must register a statement"
        );
    }

    /// Each layer's validation comes out as a variant of the one `DialectError` (R3): the parser's
    /// (a duplicate hook), the lexer's (an invalid word prefix) and authoring's own.
    #[test]
    fn every_layer_s_error_is_a_variant_of_dialect_error() {
        let parser = Dialect::builder("x", ansi().lexical().clone())
            .extends(&ansi())
            .non_reserved([Word::other("VACUUM")])
            .statement(Vacuum)
            .statement(Vacuum)
            .build();
        assert!(
            matches!(&parser, Err(DialectError::DuplicateHook { hook }) if hook == "Vacuum"),
            "{parser:?}"
        );
        let lexer = Dialect::builder("x", lexing_with(&[Symbol::Dot]))
            .extends(&ansi())
            .build();
        assert_eq!(
            lexer,
            Err(DialectError::InvalidWordPrefix {
                prefix: Symbol::Dot,
                conflict: chronicle_lexer::WordPrefixConflict::CommonSymbol,
            })
        );
        let authoring = Dialect::builder(" ", ansi().lexical().clone())
            .extends(&ansi())
            .build();
        assert_eq!(authoring, Err(DialectError::EmptyName));
    }

    #[test]
    fn a_dialect_is_cheap_to_clone_and_crosses_threads() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<Dialect>();
        assert_send_sync::<DialectBuilder>();
        assert_send_sync::<DialectError>();
        let dialect = ansi();
        let name = std::thread::spawn({
            let dialect = dialect.clone();
            move || dialect.name().to_owned()
        })
        .join()
        .unwrap();
        assert_eq!(name, "ansi");
    }
}

/// Each layer's error keeps its text when it becomes a [`DialectError`]: the variants are flattened
/// (R3), so their `Display` is written out again here, and this pins the two to each other.
#[cfg(test)]
mod display_parity {
    use super::{Construct, DialectError, SyntaxError};
    use chronicle_language::{Keyword, NameRulesError, TypeSpellingsError, Word, WordsError};
    use chronicle_lexer::{
        Escapes, LexicalConfigError, StringContent, StringPrefix, StringPrefixConflict, Symbol,
        WordPrefixConflict,
    };
    use chronicle_parser::name;
    use chronicle_parser::names::{AnsiLevel, ClauseKey, LevelKey};
    use chronicle_parser::operator_form::Form;
    use chronicle_parser::spec::Role;
    use std::fmt::{Debug, Display};

    fn assert_same_text<E: Display + Debug + Clone + Into<DialectError>>(errors: &[E]) {
        for error in errors {
            let converted: DialectError = error.clone().into();
            assert_eq!(converted.to_string(), error.to_string(), "{error:?}");
        }
    }

    fn string_prefix() -> StringPrefix {
        StringPrefix::new(
            "UE",
            StringContent::UnicodeEscapes,
            Escapes::DoubledOrBackslash,
        )
        .unwrap()
    }

    #[test]
    fn words_errors() {
        assert_same_text(&[
            WordsError::InvalidWord { word: "1x".into() },
            WordsError::ConflictingWord {
                word: "qualify".into(),
            },
        ]);
    }

    #[test]
    fn name_rules_errors() {
        assert_same_text(&[NameRulesError::InvalidNameParts { parts: 4 }]);
    }

    #[test]
    fn type_spellings_errors() {
        assert_same_text(&[
            TypeSpellingsError::InvalidSpelling {
                spelling: "1int".into(),
            },
            TypeSpellingsError::DuplicateSpelling {
                spelling: "int".into(),
            },
        ]);
    }

    #[test]
    fn lexical_config_errors() {
        let errors = [
            LexicalConfigError::InvalidWordPrefix {
                prefix: Symbol::Dot,
                conflict: WordPrefixConflict::CommonSymbol,
            },
            LexicalConfigError::InvalidStringPrefix {
                prefix: string_prefix(),
                conflict: StringPrefixConflict::UnicodeEscapesWithBackslashQuotes,
            },
        ];
        for error in errors {
            let through_syntax = DialectError::from(SyntaxError::from(error.clone()));
            assert_eq!(through_syntax.to_string(), error.to_string(), "{error:?}");
        }
    }

    /// Every variant, so a new one is added here too.
    fn every_syntax_error() -> Vec<SyntaxError> {
        let errors = vec![
            SyntaxError::InvalidWordPrefix {
                prefix: Symbol::Dot,
                conflict: WordPrefixConflict::CommonSymbol,
            },
            SyntaxError::InvalidStringPrefix {
                prefix: string_prefix(),
                conflict: StringPrefixConflict::UnicodeEscapesWithBackslashQuotes,
            },
            SyntaxError::UndeclaredWordPrefix {
                prefix: Symbol::At,
                form: name!("stage"),
            },
            SyntaxError::InvalidName {
                what: Construct::Clause,
                name: "Bad".into(),
            },
            SyntaxError::DuplicateName {
                what: Construct::Node,
                name: "Pragma".into(),
            },
            SyntaxError::UnknownLevel {
                level: LevelKey::Ansi(AnsiLevel::Or),
            },
            SyntaxError::UnknownSetOperator {
                operator: Word::other("minus"),
            },
            SyntaxError::UnknownClause {
                clause: ClauseKey::Custom(name!("qualify")),
            },
            SyntaxError::InvalidOperator {
                form: Form::words(Vec::<Word>::new()),
            },
            SyntaxError::DuplicateOperator {
                form: Symbol::Plus.into(),
            },
            SyntaxError::UndeclaredWord {
                word: Keyword::Select.into(),
                used_by: "the operator `x`".into(),
            },
            SyntaxError::UndeclaredSymbol {
                symbol: Symbol::custom("??").unwrap(),
                used_by: "the operator `??`".into(),
            },
            SyntaxError::InvalidSymbol { symbol: "a".into() },
            SyntaxError::UnknownTokenForm {
                name: name!("hash"),
            },
            SyntaxError::RoleMisused {
                role: Role::WindowFilter,
                construct: "pragma".into(),
            },
            SyntaxError::RuleMustStartWithTerminal {
                construct: "pragma".into(),
            },
            SyntaxError::AmbiguousForms {
                first: "a".into(),
                second: "b".into(),
                lookahead: "X".into(),
            },
            SyntaxError::QueryTermNotReserved {
                hook: "Series".into(),
                word: Word::other("series"),
            },
            SyntaxError::TooManyLevels { max: 64 },
            SyntaxError::TooManyNodeKinds { max: 65_446 },
            SyntaxError::DuplicateHook {
                hook: "Pragma".into(),
            },
            SyntaxError::UnknownSlotOwner {
                owner: "Export".into(),
            },
            SyntaxError::UnknownExtension {
                name: "variable".into(),
            },
        ];
        for error in &errors {
            match error {
                SyntaxError::InvalidWordPrefix { .. }
                | SyntaxError::InvalidStringPrefix { .. }
                | SyntaxError::UndeclaredWordPrefix { .. }
                | SyntaxError::InvalidName { .. }
                | SyntaxError::DuplicateName { .. }
                | SyntaxError::UnknownLevel { .. }
                | SyntaxError::UnknownSetOperator { .. }
                | SyntaxError::UnknownClause { .. }
                | SyntaxError::InvalidOperator { .. }
                | SyntaxError::DuplicateOperator { .. }
                | SyntaxError::UndeclaredWord { .. }
                | SyntaxError::UndeclaredSymbol { .. }
                | SyntaxError::InvalidSymbol { .. }
                | SyntaxError::UnknownTokenForm { .. }
                | SyntaxError::RoleMisused { .. }
                | SyntaxError::RuleMustStartWithTerminal { .. }
                | SyntaxError::AmbiguousForms { .. }
                | SyntaxError::QueryTermNotReserved { .. }
                | SyntaxError::TooManyLevels { .. }
                | SyntaxError::TooManyNodeKinds { .. }
                | SyntaxError::DuplicateHook { .. }
                | SyntaxError::UnknownSlotOwner { .. }
                | SyntaxError::UnknownExtension { .. } => {}
            }
        }
        errors
    }

    #[test]
    fn syntax_errors() {
        assert_same_text(&every_syntax_error());
    }
}
