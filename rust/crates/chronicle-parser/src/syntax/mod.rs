//! A dialect's syntax: everything the parser reads to parse it (D90).
//!
//! A [`Syntax`] holds the dialect's grammar (operator levels, set operators, clause slots, table
//! sources, expression, join and statement forms, token forms, extensions and hooks) with the parts
//! of the dialect the grammar is checked against and parsed with: its [`Words`] (dispatch and the
//! reserved-word checks), its [`LexicalConfig`] (lexing), its [`TypeSpellings`] (the `data_type`
//! grammar) and its [`DialectLabel`] (a parse names its dialect). They are shared, not copied, so
//! [`parse`](crate::parse) takes a `&Syntax` and nothing else.
//!
//! A `Syntax` is built with [`Syntax::builder`], which validates the grammar against the words and
//! the lexing: a typo fails when the dialect is built, not in the middle of a parse. Dialect
//! authors build one through `chronicle-authoring`, which assembles a whole dialect.

#[cfg(test)]
mod builder_tests;
mod compile;
#[cfg(test)]
mod hook_tests;

pub(crate) use compile::Grammar;
use compile::GrammarInput;

use crate::extension::{ExtensionSlot, ParserExtension};
use crate::hook::{HookSlot, SyntaxHook};
use crate::names::{ClauseKey, LevelKey, Name};
use crate::operator_form::{Form, Symbol, Word};
use crate::operators::{
    Level, LevelPlacement, Operator, OperatorTable, SetOperators, SetPlacement,
};
use crate::spec::{
    ClauseSlot, ClauseSpec, FormSlot, FormSpec, Role, SourceSlot, SourceSpec, TokenForm,
};
use chronicle_language::{DialectLabel, TypeSpellings, Words};
use chronicle_lexer::{
    LexicalConfig, LexicalConfigError, StringPrefix, StringPrefixConflict, WordPrefixConflict,
};
use chronicle_syntax::SyntaxKind;
use std::any::TypeId;
use std::{error::Error, fmt, sync::Arc};

/// What the parser reads to parse one dialect. Cheap to clone (it is reference counted) and
/// `Send + Sync`.
#[derive(Clone)]
pub struct Syntax(Arc<Parts>);

#[derive(Debug)]
struct Parts {
    label: DialectLabel,
    words: Words,
    lexical: LexicalConfig,
    types: TypeSpellings,
    grammar: Grammar,
}

/// Two syntaxes are equal when they parse alike. The label is not compared: it is for showing,
/// not for telling dialects apart (D21).
impl PartialEq for Syntax {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.words == other.0.words
                && self.0.lexical == other.0.lexical
                && self.0.types == other.0.types
                && self.0.grammar == other.0.grammar)
    }
}

impl Eq for Syntax {}

impl fmt::Debug for Syntax {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Syntax({})", self.0.label)
    }
}

impl Syntax {
    /// Start the syntax of the dialect `label` with its lexical choices. It has no grammar until
    /// one is added: [`SyntaxBuilder::extends`] starts from another dialect's syntax.
    pub fn builder(label: DialectLabel, lexical: LexicalConfig) -> SyntaxBuilder {
        SyntaxBuilder {
            label,
            lexical,
            base: Base::Nothing,
            input: GrammarInput::default(),
        }
    }

    /// The name of the dialect this syntax parses, for messages (D21).
    pub fn label(&self) -> &DialectLabel {
        &self.0.label
    }

    /// The words the dialect declares.
    pub fn words(&self) -> &Words {
        &self.0.words
    }

    /// The lexical choices the dialect makes (what `[` means, ...).
    pub fn lexical(&self) -> &LexicalConfig {
        &self.0.lexical
    }

    /// The data types the dialect spells.
    pub fn type_spellings(&self) -> &TypeSpellings {
        &self.0.types
    }

    /// Whether the grammar has a statement: a statement form or a statement hook.
    pub fn has_statements(&self) -> bool {
        self.0.grammar.has_statements()
    }

    /// The set operators (`UNION`, ...) and how tightly each binds.
    pub fn set_operators(&self) -> &SetOperators {
        &self.0.grammar.set_operators
    }

    /// The expression operators, by precedence level.
    pub fn operators(&self) -> &OperatorTable {
        &self.0.grammar.operators
    }

    /// The select clause slots after the select list, in the order a SELECT must have them.
    pub fn select_clauses(&self) -> &[ClauseSlot] {
        &self.0.grammar.clauses
    }

    /// The extension registered under `name`, if any.
    pub fn extension(&self, name: &Name) -> Option<&dyn ParserExtension> {
        self.0
            .grammar
            .extensions
            .iter()
            .find(|slot| &slot.name == name)
            .map(|slot| &*slot.extension)
    }

    /// The forms of statement other than a query, by first words.
    pub fn statement_forms(&self) -> &[FormSlot] {
        &self.0.grammar.statements
    }

    /// The forms of join in `FROM`, by first words.
    pub fn join_forms(&self) -> &[FormSlot] {
        &self.0.grammar.joins
    }

    /// The forms of expression (`CAST`, `CASE`, `EXTRACT`, and a dialect's own), by first words.
    pub fn expression_forms(&self) -> &[FormSlot] {
        &self.0.grammar.forms
    }

    /// The extra forms a table in `FROM` can take, beyond a name or a subquery.
    pub fn table_sources(&self) -> &[SourceSlot] {
        &self.0.grammar.sources
    }

    /// The token forms the grammar names: a word prefix and the name rules use.
    pub fn token_forms(&self) -> &[TokenForm] {
        &self.0.grammar.token_forms
    }

    /// The node kind a token of the form `name` is wrapped in where it is parsed (`StageName` for
    /// `stage`), whether by a rule or a hook. `None` if the grammar declares no such form.
    pub fn token_form_kind(&self, name: &Name) -> Option<SyntaxKind> {
        let form = self.token_forms().iter().find(|form| &form.name == name)?;
        self.private_kind(form.kind_name().as_str())
            .map(SyntaxKind::from_raw)
    }

    /// The number allocated to a private node kind (at or above [`SyntaxKind::CORE_END`]).
    pub fn private_kind(&self, name: &str) -> Option<u16> {
        let index = self
            .0
            .grammar
            .private_kinds
            .iter()
            .position(|kind| kind.as_str() == name)?;
        u16::try_from(index)
            .ok()
            .and_then(|index| SyntaxKind::CORE_END.checked_add(index))
    }

    /// The name of a private node kind number, if this syntax allocated it: a declared node's
    /// name, or a hook's type name.
    pub fn private_kind_name(&self, raw: u16) -> Option<&str> {
        let index = usize::from(raw.checked_sub(SyntaxKind::CORE_END)?);
        let grammar = &self.0.grammar;
        match grammar.private_kinds.get(index) {
            Some(name) => Some(name.as_str()),
            None => grammar
                .statement_hooks
                .iter()
                .find(|slot| slot.kind().raw() == raw)
                .map(HookSlot::name),
        }
    }

    /// The node kind allocated for hook type `H` when this syntax was built, or `None` if it does
    /// not register it.
    pub fn hook_kind<H: SyntaxHook>(&self) -> Option<SyntaxKind> {
        let id = TypeId::of::<H>();
        self.0
            .grammar
            .statement_hooks
            .iter()
            .find(|slot| slot.type_id() == id)
            .map(HookSlot::kind)
    }

    /// The statement hooks, in the order they were registered (a base dialect's first).
    pub fn statement_hooks(&self) -> &[HookSlot] {
        &self.0.grammar.statement_hooks
    }
}

/// The grammar a builder starts from.
#[derive(Debug, Clone)]
enum Base {
    /// No grammar: only what the dialect registers (D74).
    Nothing,
    /// SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. ANSI's
    /// grammar tables, which the parser holds until ANSI is a dialect that registers its
    /// constructs.
    Ansi,
    /// Another dialect's grammar.
    Syntax(Syntax),
}

/// Builds a [`Syntax`] from a base grammar and a list of additions.
#[must_use]
#[derive(Debug, Clone)]
pub struct SyntaxBuilder {
    label: DialectLabel,
    lexical: LexicalConfig,
    base: Base,
    input: GrammarInput,
}

impl SyntaxBuilder {
    /// Start from `base`'s grammar. Its lexing is not inherited (D91); its words come with the
    /// dialect's own, given to [`build`](Self::build).
    pub fn extends(mut self, base: &Syntax) -> Self {
        self.base = Base::Syntax(base.clone());
        self
    }

    /// SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. Start
    /// from the ANSI grammar tables the parser holds. Only the ANSI dialect calls this; every other
    /// dialect extends a dialect.
    pub fn ansi_grammar(mut self) -> Self {
        self.base = Base::Ansi;
        self
    }

    /// Name a prefixed word: `name` is how rules refer to a `PrefixedWord` token with `prefix`
    /// (`stage` for `@stage`). The prefix must be one of the dialect's word prefixes.
    pub fn token_form(mut self, name: Name, prefix: Symbol) -> Self {
        self.input.token_forms.push(TokenForm { name, prefix });
        self
    }

    /// Add an operator level, placed relative to an existing one.
    pub fn operator_level(mut self, level: Level, placement: LevelPlacement) -> Self {
        self.input.level_inserts.push((level, placement));
        self
    }

    /// Add an operator to an existing level.
    pub fn operator(mut self, level: impl Into<LevelKey>, operator: Operator) -> Self {
        self.input.operator_adds.push((level.into(), operator));
        self
    }

    /// Add a set operator, placed relative to an existing one.
    pub fn set_operator(mut self, word: impl Into<Word>, placement: SetPlacement) -> Self {
        self.input.set_operator_adds.push((word.into(), placement));
        self
    }

    /// Add a clause to SELECT, placed relative to an existing clause.
    pub fn select_clause(mut self, clause: ClauseSpec) -> Self {
        self.input.clauses.push(clause);
        self
    }

    /// Add a statement form, chosen by its first words.
    pub fn statement_form(mut self, form: FormSpec) -> Self {
        self.input.statements.push(form);
        self
    }

    /// Add a join form to `FROM`, chosen by its first words.
    pub fn join_form(mut self, form: FormSpec) -> Self {
        self.input.joins.push(form);
        self
    }

    /// Add a statement parsed by a hook, chosen by the hook's first words (D73).
    pub fn statement(mut self, hook: impl SyntaxHook) -> Self {
        self.input.statement_hooks.push(HookSlot::new(hook));
        self
    }

    /// Register an extension under `name`, for rules to run with `Primitive::Extension`.
    pub fn extension(mut self, name: Name, extension: impl ParserExtension + 'static) -> Self {
        self.input.extensions.push(ExtensionSlot {
            name,
            extension: Arc::new(extension),
        });
        self
    }

    /// Add an expression form, chosen by its first words.
    pub fn expression_form(mut self, form: FormSpec) -> Self {
        self.input.forms.push(form);
        self
    }

    /// Add a form a table in `FROM` can take.
    pub fn table_source(mut self, source: SourceSpec) -> Self {
        self.input.sources.push(source);
        self
    }

    /// Validate the grammar against `words` and the lexing, and build the syntax. `words` and
    /// `types` are the dialect's whole word and type data, its base's included.
    pub fn build(self, words: Words, types: TypeSpellings) -> Result<Syntax, SyntaxError> {
        let base = match self.base {
            Base::Nothing => Grammar::empty(),
            Base::Ansi => crate::ansi::grammar(),
            Base::Syntax(syntax) => syntax.0.grammar.clone(),
        };
        let grammar = compile::compile(&base, &self.lexical, &words, self.input)?;
        Ok(Syntax(Arc::new(Parts {
            label: self.label,
            words,
            lexical: self.lexical,
            types,
            grammar,
        })))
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

/// Why a syntax could not be built: its lexing cannot be read as declared, or its grammar does not
/// fit its words, its lexing or itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyntaxError {
    /// A word prefix in the dialect's `LexicalConfig` can never make a prefixed word, or would
    /// change how the common lexical set is read (from [`LexicalConfigError`]).
    InvalidWordPrefix {
        prefix: Symbol,
        conflict: WordPrefixConflict,
    },
    /// A string prefix in the dialect's `LexicalConfig` declares a content kind and an escape rule
    /// that cannot be read together (from [`LexicalConfigError`]).
    InvalidStringPrefix {
        prefix: StringPrefix,
        conflict: StringPrefixConflict,
    },
    /// A token form's prefix is not a word prefix in the dialect's `LexicalConfig`, so the lexer
    /// never makes the token the form names.
    UndeclaredWordPrefix { prefix: Symbol, form: Name },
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
        symbol: Symbol,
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
    /// The operator table has more precedence levels than the parser supports, `max`.
    TooManyLevels { max: usize },
    /// The dialect's private node kinds and hook kinds together need more numbers than a node
    /// kind has: at most `max`.
    TooManyNodeKinds { max: usize },
    /// The same hook type was registered twice. `hook` is its type name.
    DuplicateHook { hook: String },
    /// A rule names an extension that was not registered.
    UnknownExtension { name: String },
}

impl From<LexicalConfigError> for SyntaxError {
    fn from(error: LexicalConfigError) -> Self {
        match error {
            LexicalConfigError::InvalidWordPrefix { prefix, conflict } => {
                Self::InvalidWordPrefix { prefix, conflict }
            }
            LexicalConfigError::InvalidStringPrefix { prefix, conflict } => {
                Self::InvalidStringPrefix { prefix, conflict }
            }
        }
    }
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWordPrefix { prefix, conflict } => LexicalConfigError::InvalidWordPrefix {
                prefix: prefix.clone(),
                conflict: *conflict,
            }
            .fmt(f),
            Self::InvalidStringPrefix { prefix, conflict } => {
                LexicalConfigError::InvalidStringPrefix {
                    prefix: prefix.clone(),
                    conflict: *conflict,
                }
                .fmt(f)
            }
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
            Self::InvalidSymbol { symbol } => write!(
                f,
                "`{symbol}` is not valid punctuation (ASCII punctuation, not empty)"
            ),
            Self::UnknownTokenForm { name } => write!(
                f,
                "no token form named `{name}`; declare it with `token_form`"
            ),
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
            Self::TooManyNodeKinds { max } => {
                write!(f, "a dialect can have at most {max} node kinds of its own")
            }
        }
    }
}

impl Error for SyntaxError {}
