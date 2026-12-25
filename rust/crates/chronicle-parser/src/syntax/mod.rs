//! A dialect's syntax: everything the parser reads to parse it (D90).
//!
//! A [`Syntax`] holds the dialect's grammar (operator levels, set operators, literal words, slot
//! sets, table sources, expression, join and statement forms, statement separators, token forms,
//! extensions and hooks) with the parts of the dialect the grammar is checked against and parsed
//! with: its [`Words`] (dispatch and the reserved-word checks), its [`LexicalConfig`] (lexing), its
//! [`TypeSpellings`] (the `data_type` grammar) and its [`DialectLabel`] (a parse names its
//! dialect). They are shared, not copied, so [`parse`](crate::parse) takes a `&Syntax` and nothing
//! else.
//!
//! A `Syntax` is built with [`Syntax::builder`], which validates the grammar against the words and
//! the lexing: a typo fails when the dialect is built, not in the middle of a parse. Dialect
//! authors build one through `chronicle-authoring`, which assembles a whole dialect.

#[cfg(test)]
mod builder_tests;
mod compile;
#[cfg(test)]
mod hook_tests;
mod literal_words;

use compile::Grammar;
pub(crate) use compile::Structure;
use compile::{GrammarInput, Replacement};
pub use literal_words::LiteralMeaning;

use crate::extension::{ExtensionSlot, ParserExtension};
use crate::hook::{HookPlace, HookSlot, HookType, SlotOwner, SlotPlace, SyntaxHook};
use crate::names::{ClauseKey, Name};
use crate::operator_form::{Form, Symbol, Word};
use crate::operators::{
    Level, LevelPlacement, Operator, OperatorTable, SetOperators, SetPlacement,
};
use crate::spec::{
    ClauseSlot, ClauseSpec, FormSlot, FormSpec, Role, Separator, SourceSlot, SourceSpec, Terminal,
    TokenForm, UnsupportedConstruct, UnsupportedPlace, UnsupportedSpec,
};
use crate::{ParseError, parse};
use chronicle_language::{DialectLabel, NameRules, TypeSpellings, Words};
use chronicle_lexer::{
    CheckedLexicalConfig, LexicalConfig, LexicalConfigError, WordPrefixConflict,
};
use chronicle_syntax::SyntaxKind;
use std::{error::Error, fmt, sync::Arc};

/// What a string whose prefix declares hex content (`X'0F'`) holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HexStrings {
    /// Any number of digits. This is what a dialect that states nothing has.
    #[default]
    AnyDigits,
    /// Whole bytes, of two digits each: SQLite's blobs, and Snowflake's binary constants.
    WholeBytes,
}

/// What the parser reads to parse one dialect. Cheap to clone (it is reference counted) and
/// `Send + Sync`.
#[derive(Clone)]
pub struct Syntax(Arc<Parts>);

#[derive(Debug, Clone)]
struct Parts {
    label: DialectLabel,
    words: Words,
    name_rules: NameRules,
    lexical: CheckedLexicalConfig,
    types: TypeSpellings,
    grammar: Grammar,
}

/// Two syntaxes are equal when they hold the same data, the name rules a parse does not read
/// included (how names fold, the default schema). The label is not compared: it is for showing,
/// not for telling dialects apart (D21).
impl PartialEq for Syntax {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.words == other.0.words
                && self.0.name_rules == other.0.name_rules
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

    /// How the dialect reads and writes names. The grammar reads one thing of them, how many parts a
    /// name may have.
    pub fn name_rules(&self) -> &NameRules {
        &self.0.name_rules
    }

    /// The lexical choices the dialect makes (what `[` means, ...).
    pub fn lexical(&self) -> &LexicalConfig {
        self.0.lexical.declared()
    }

    /// The same choices as [`lexical`](Self::lexical), checked when the syntax was built: what a
    /// [`Lexer`](chronicle_lexer::Lexer) takes.
    pub fn checked_lexical(&self) -> &CheckedLexicalConfig {
        &self.0.lexical
    }

    /// The data types the dialect spells.
    pub fn type_spellings(&self) -> &TypeSpellings {
        &self.0.types
    }

    /// Whether the grammar has a statement: a statement form, a statement hook or a query term.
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

    /// What `word`, written unquoted (ASCII case-insensitive), stands for where an operand begins,
    /// or `None` if the dialect does not declare it a literal word.
    pub fn literal_meaning(&self, word: &str) -> Option<LiteralMeaning> {
        self.0.grammar.literal_words.meaning(word)
    }

    /// The clause slots of the set `Owner` owns, in order; empty if it owns none:
    /// `syntax.clauses_of::<ansi::Select>()`.
    pub fn clauses_of<Owner: SlotOwner>(&self) -> &[ClauseSlot] {
        self.slots_of(HookType::of::<Owner>())
    }

    /// The clause slots of the set `owner` owns, in order; empty if it owns none.
    pub(crate) fn slots_of(&self, owner: HookType) -> &[ClauseSlot] {
        let owner = self.0.grammar.current(owner);
        self.0
            .grammar
            .slot_sets
            .iter()
            .find(|set| set.owner == owner)
            .map_or(&[], |set| &set.slots)
    }

    /// The clause slots of every construct of a query: a query term's, and the query hook's.
    pub(crate) fn query_clauses(&self) -> impl Iterator<Item = &ClauseSlot> {
        let sets = self.0.grammar.slot_sets.iter();
        sets.filter(|set| set.of_a_query).flat_map(|set| &set.slots)
    }

    /// The hooks of each place, as indexes into [`hooks`](Self::hooks).
    pub(crate) fn places(&self) -> &compile::Places {
        &self.0.grammar.places
    }

    /// The words the dialect's query terms begin with. A term that begins with a bracket has none.
    pub(crate) fn query_term_words(&self) -> impl Iterator<Item = &Word> {
        let terms = self.places().query_terms.iter();
        terms.flat_map(|&index| self.hooks()[index].words())
    }

    /// The words the dialect's statements begin with: its query terms', its query hook's, then its
    /// other statements'.
    pub(crate) fn statement_words(&self) -> impl Iterator<Item = &Word> {
        let places = self.places();
        let hooks = places.query.iter().chain(&places.statements);
        let forms = self
            .statement_forms()
            .iter()
            .flat_map(|form| &form.dispatch);
        self.query_term_words()
            .chain(hooks.flat_map(|&index| self.hooks()[index].words()))
            .chain(forms.filter_map(|way| match way.first() {
                Some(Terminal::Word(word)) => Some(word),
                _ => None,
            }))
    }

    /// The words the grammar reads around its constructs.
    pub(crate) fn structure(&self) -> &Structure {
        &self.0.grammar.structure
    }

    /// What may stand between statements.
    pub fn separators(&self) -> &[Separator] {
        &self.0.grammar.separators
    }

    /// The constructs the dialect lists as not supported yet, a base's first (D93).
    pub fn unsupported(&self) -> &[UnsupportedSpec] {
        &self.0.grammar.unsupported
    }

    /// Whether the example of `spec` gives the warning of `spec` and no other error. No other
    /// construct is listed for this, so that one with the same words cannot stand in for it.
    fn check_example(&self, spec: &UnsupportedSpec) -> Result<(), SyntaxError> {
        let mut alone = self.clone();
        Arc::make_mut(&mut alone.0).grammar.unsupported = vec![spec.clone()];
        let construct = spec.construct.begins().clone();
        let parsed = parse(&spec.example, &alone);
        let mut errors = parsed.errors().iter();
        match errors.find(|error| !error.is_not_supported_yet()) {
            Some(error) => Err(SyntaxError::UnsupportedExampleFails {
                construct,
                error: error.clone(),
            }),
            None if parsed.errors().is_empty() => {
                Err(SyntaxError::SupportedConstructListed { construct })
            }
            None => Ok(()),
        }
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
                .hooks
                .iter()
                .find(|slot| slot.own_kind().is_some_and(|kind| kind.raw() == raw))
                .map(HookSlot::name),
        }
    }

    /// Whether `kind` is the core's or one this syntax allocated.
    pub(crate) fn allocates(&self, kind: SyntaxKind) -> bool {
        let grammar = &self.0.grammar;
        kind.raw()
            .checked_sub(SyntaxKind::CORE_END)
            .is_none_or(|index| {
                usize::from(index) < grammar.private_kinds.len() + grammar.hook_kinds
            })
    }

    /// The node kind hook type `H` builds, a core kind or the one allocated for it when this syntax
    /// was built, or `None` if it does not register it. For a replaced type it is the kind of the
    /// hook in its place.
    pub fn hook_kind<H: SyntaxHook>(&self) -> Option<SyntaxKind> {
        self.hook(HookType::of::<H>()).map(HookSlot::kind)
    }

    /// The hook of this type, or the one that replaced it, if this syntax registers it.
    pub(crate) fn hook(&self, hook: HookType) -> Option<&HookSlot> {
        let hook = self.0.grammar.current(hook);
        self.hooks().iter().find(|slot| slot.hook_type() == hook)
    }

    /// Every hook, in the order they were registered (a base dialect's first). Each says where it
    /// is chosen ([`HookSlot::place`]).
    pub fn hooks(&self) -> &[HookSlot] {
        &self.0.grammar.hooks
    }
}

/// The grammar a builder starts from.
#[derive(Debug, Clone)]
enum Base {
    /// No grammar: only what the dialect registers (D74).
    Nothing,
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

    /// Set the word that can introduce an alias: `AS`. A dialect without one has bare aliases only.
    pub fn alias_word(mut self, word: impl Into<Word>) -> Self {
        self.input.alias_word = Some(word.into());
        self
    }

    /// Set the words that say whether duplicates count (SQL's set quantifiers, `ALL` and
    /// `DISTINCT`): one may follow a set operator or begin the arguments of a call.
    pub fn set_quantifiers<W: Into<Word>>(mut self, words: impl IntoIterator<Item = W>) -> Self {
        self.input.set_quantifiers = Some(words.into_iter().map(Into::into).collect());
        self
    }

    /// State which set quantifiers may follow the set operator `operator`, where not every one the
    /// dialect has does: `UNION ALL`, but no `EXCEPT ALL`.
    pub fn operator_quantifiers<W: Into<Word>>(
        mut self,
        operator: impl Into<Word>,
        quantifiers: impl IntoIterator<Item = W>,
    ) -> Self {
        let quantifiers = quantifiers.into_iter().map(Into::into).collect();
        self.input
            .operator_quantifiers
            .push((operator.into(), quantifiers));
        self
    }

    /// State what a string whose prefix declares hex content holds, if not any number of digits
    /// ([`HexStrings::AnyDigits`]).
    pub fn hex_strings(mut self, holds: HexStrings) -> Self {
        self.input.hex_strings = Some(holds);
        self
    }

    /// Let any call take one query in place of its arguments, with no brackets of its own:
    /// `f(SELECT 1)`. A dialect where only some words do, such as `EXISTS`, has a hook for those.
    pub fn query_arguments(mut self) -> Self {
        self.input.query_arguments = true;
        self
    }

    /// Let `words`, each of which a query of the dialect begins with, be names wherever no query can
    /// begin. Where one can, the word begins it: with `WITH` listed, `SELECT with` is a column, and
    /// `(with)` is a query that is not finished. Without this, such a word must be reserved.
    pub fn query_words_as_names<W: Into<Word>>(
        mut self,
        words: impl IntoIterator<Item = W>,
    ) -> Self {
        let words = words.into_iter().map(Into::into);
        self.input.query_words_as_names.extend(words);
        self
    }

    /// Set the word after a string or name with Unicode escapes that names its escape character:
    /// `UESCAPE`.
    pub fn unicode_escape_word(mut self, word: impl Into<Word>) -> Self {
        self.input.unicode_escape_word = Some(word.into());
        self
    }

    /// Set the words inside a query that, when misspelt, are read as a name (`SELECT x FORM t`), so
    /// that an error can say which one was meant.
    pub fn clause_words<W: Into<Word>>(mut self, words: impl IntoIterator<Item = W>) -> Self {
        self.input.clause_words = Some(words.into_iter().map(Into::into).collect());
        self
    }

    /// Declare `words` literal words: where an operand begins, each is what `meaning` says and not a
    /// name, unless it is quoted or a `.` or `(` follows it. Each must be a word of the dialect,
    /// reserved or not, and have one meaning.
    pub fn literal_words<W: Into<Word>>(
        mut self,
        meaning: LiteralMeaning,
        words: impl IntoIterator<Item = W>,
    ) -> Self {
        let words = words.into_iter().map(|word| (word.into(), meaning));
        self.input.literal_words.extend(words);
        self
    }

    /// Drop literal words of the base, which are then names here. This comes before the words the
    /// dialect declares with [`literal_words`](Self::literal_words), whatever the order of the calls.
    pub fn without_literal_words<W: Into<Word>>(
        mut self,
        words: impl IntoIterator<Item = W>,
    ) -> Self {
        let words = words.into_iter().map(Into::into);
        self.input.dropped_literal_words.extend(words);
        self
    }

    /// Name a prefixed word: `name` is how rules refer to a `PrefixedWord` token with `prefix`
    /// (`stage` for `@stage`). The prefix must be one of the dialect's word prefixes.
    pub fn token_form(mut self, name: Name, prefix: Symbol) -> Self {
        self.input.token_forms.push(TokenForm { name, prefix });
        self
    }

    /// Add an operator level.
    pub fn operator_level(mut self, level: Level, placement: LevelPlacement) -> Self {
        self.input.level_inserts.push((level, placement));
        self
    }

    /// Add an operator to an existing level.
    pub fn operator(mut self, level: impl Into<Name>, operator: Operator) -> Self {
        self.input.operator_adds.push((level.into(), operator));
        self
    }

    /// Add a set operator.
    pub fn set_operator(mut self, word: impl Into<Word>, placement: SetPlacement) -> Self {
        self.input.set_operator_adds.push((word.into(), placement));
        self
    }

    /// Add a clause that a rule describes to the slot set `Owner` owns, placed relative to an
    /// existing clause: `.select_clause::<ansi::Select>(..)`.
    pub fn select_clause<Owner: SlotOwner>(mut self, clause: ClauseSpec) -> Self {
        self.input.clauses.push((HookType::of::<Owner>(), clause));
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
    pub fn statement(self, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::Statement)
    }

    /// Add a clause to the slot set `Owner` owns, at `place` among the clauses it has:
    /// `.clause::<ansi::Select>(Qualify, After(ansi::Having))`. The set is keyed by the type
    /// that owns it and a clause by its hook's type, so neither has a name (D90).
    pub fn clause<Owner: SlotOwner>(
        self,
        hook: impl SyntaxHook,
        place: impl Into<SlotPlace>,
    ) -> Self {
        let place = HookPlace::Clause {
            owner: HookType::of::<Owner>(),
            at: place.into(),
        };
        self.hook(hook, place)
    }

    /// Add an expression that stands by itself, such as `TRY_CAST(x AS int)`.
    pub fn expression(self, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::Expression)
    }

    /// Add an expression form that takes the operand on its right
    /// ([`ParserApi::operand`](crate::hook::ParserApi::operand)), binding as `level` does. A plain
    /// prefix operator belongs in the operator table ([`operator`](Self::operator)).
    pub fn prefix(self, level: impl Into<Name>, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::Prefix(level.into()))
    }

    /// Add a form that stands between operands and that the operator table cannot express, binding
    /// as `level` does.
    pub fn infix(self, level: impl Into<Name>, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::Infix(level.into()))
    }

    /// Add a form that ends an operand and that the operator table cannot express, binding as
    /// `level` does.
    pub fn postfix(self, level: impl Into<Name>, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::Postfix(level.into()))
    }

    /// Add a form a table in `FROM` can take. The engine reads the alias after it.
    pub fn table_factor(self, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::TableFactor)
    }

    /// Add a join to `FROM`.
    pub fn join(self, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::Join)
    }

    /// Add a form that can stand where a `SELECT` does: as a query statement, a subquery or an
    /// operand of a set operator.
    pub fn query_term(self, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::QueryTerm)
    }

    /// Set how a query is built around its terms: what stands before them (`WITH`) and after them
    /// (`ORDER BY` after a set operation). A dialect has one at most; without one, a query is its
    /// terms and set operators alone.
    pub fn query(self, hook: impl SyntaxHook) -> Self {
        self.hook(hook, HookPlace::Query)
    }

    /// Put `hook` in the place of a hook the base has: `.replace::<ansi::Fetch>(Fetch)`. It is chosen
    /// where that one was, by its own first words, and owns the clauses that one owned. Whatever
    /// names the replaced type then means this one: [`ParserApi::node`](crate::hook::ParserApi),
    /// [`After`](crate::hook::After), the owner of a slot set.
    pub fn replace<Replaced: SyntaxHook>(mut self, hook: impl SyntaxHook) -> Self {
        self.input
            .replacements
            .push(Replacement::new::<Replaced, _>(hook));
        self
    }

    fn hook(mut self, hook: impl SyntaxHook, place: HookPlace) -> Self {
        self.input.hooks.push(HookSlot::new(hook, place));
        self
    }

    /// Enable a separator between statements, beside those of the base.
    pub fn separator(mut self, separator: Separator) -> Self {
        self.input.separators.push(separator);
        self
    }

    /// List a construct the dialect's database has and this dialect does not read yet, beside those
    /// of the base (D93). Where `construct`, at `place`, stops a parse, the statement gives a warning
    /// and not a syntax error, and is read no further. A parse that succeeds never asks. A construct
    /// that stands in two places is listed twice. The warning names it by the words it begins with;
    /// where the dialect reads those elsewhere, give it a name ([`UnsupportedConstruct::named`]).
    ///
    /// `example` is one statement with the construct in it and nothing else the dialect does not
    /// read. [`build`](Self::build) parses it, and fails if this entry does not give its warning
    /// there, or something else is wrong with it. So a construct cannot stay listed once the dialect
    /// reads it.
    ///
    /// An inherited construct is dropped if this dialect reads its example with no error. Otherwise
    /// it stays listed, and never fails the build.
    pub fn not_supported_yet(
        mut self,
        construct: impl Into<UnsupportedConstruct>,
        place: UnsupportedPlace,
        example: &str,
    ) -> Self {
        self.input
            .unsupported
            .push(UnsupportedSpec::new(construct, place, example));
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

    /// Validate the grammar against `words` and the lexing, and build the syntax. `words`,
    /// `name_rules` and `types` are the dialect's whole data of each kind, its base's included.
    pub fn build(
        self,
        words: Words,
        name_rules: NameRules,
        types: TypeSpellings,
    ) -> Result<Syntax, SyntaxError> {
        let lexical = CheckedLexicalConfig::try_from(self.lexical)?;
        let base = match self.base {
            Base::Nothing => Grammar::empty(),
            Base::Syntax(syntax) => syntax.0.grammar.clone(),
        };
        let inherited = base.unsupported.len();
        let grammar = compile::compile(&base, lexical.declared(), &words, self.input)?;
        let mut syntax = Syntax(Arc::new(Parts {
            label: self.label,
            words,
            name_rules,
            lexical,
            types,
            grammar,
        }));
        let (from_base, own) = syntax.unsupported().split_at(inherited);
        for spec in own {
            syntax.check_example(spec)?;
        }
        // An extension may read what its base does not. An example that fails for another reason
        // says nothing about that, and the extension did not write it.
        let mut list = from_base.to_vec();
        list.retain(|spec| !parse(&spec.example, &syntax).errors().is_empty());
        if list.len() < inherited {
            list.extend_from_slice(own);
            Arc::make_mut(&mut syntax.0).grammar.unsupported = list;
        }
        Ok(syntax)
    }
}

/// What kind of declaration an error is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Construct {
    Node,
    TokenForm,
    OperatorLevel,
    SetOperator,
    Clause,
    TableSource,
    Extension,
    ExpressionForm,
    JoinForm,
    StatementForm,
    Separator,
}

impl Construct {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::TokenForm => "token form",
            Self::OperatorLevel => "operator level",
            Self::SetOperator => "set operator",
            Self::Clause => "clause",
            Self::TableSource => "table source",
            Self::Extension => "extension",
            Self::ExpressionForm => "expression form",
            Self::JoinForm => "join form",
            Self::StatementForm => "statement form",
            Self::Separator => "statement separator",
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
    /// The dialect quotes names with `[ ]` and also declares a symbol that starts with `[`, so `[`
    /// would have two readings (from [`LexicalConfigError`]).
    BracketQuoteAndSymbol { symbol: Symbol },
    /// A token form's prefix is not a word prefix in the dialect's `LexicalConfig`, so the lexer
    /// never makes the token the form names.
    UndeclaredWordPrefix { prefix: Symbol, form: Name },
    /// A name (of a level, clause, source, token form, node or extension) is not well formed.
    InvalidName { what: Construct, name: String },
    /// A name was declared twice.
    DuplicateName { what: Construct, name: String },
    /// A placement names an operator level that does not exist.
    UnknownLevel { level: Name },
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
    /// A query term hook begins with a word the dialect does not reserve, so a column of that name
    /// in brackets (`(series)`) would be read as a query. `hook` is the hook's type name.
    QueryTermNotReserved { hook: String, word: Word },
    /// A word was declared a name where no query can begin, and no query of the dialect begins with
    /// it.
    NoQueryBeginsWith { word: Word },
    /// The operator table has more precedence levels than the parser supports, `max`.
    TooManyLevels { max: usize },
    /// The dialect's private node kinds and hook kinds together need more numbers than a node
    /// kind has: at most `max`.
    TooManyNodeKinds { max: usize },
    /// The same hook type was registered twice. `hook` is its type name.
    DuplicateHook { hook: String },
    /// A hook was registered that another has replaced. Both are type names.
    ReplacedHook { hook: String, by: String },
    /// A hook replaces one the dialect does not inherit. Both are type names with their paths,
    /// because a hook and its replacement often have the same name.
    NothingToReplace { replaced: String, by: String },
    /// Two hooks were registered as the dialect's one query hook. Both are type names.
    SecondQueryHook { first: String, second: String },
    /// A hook says it builds a core node kind, and the kind it names is not one. `hook` is its type
    /// name.
    NotACoreKind { hook: String },
    /// A clause was added to the slot set of a hook type the dialect does not register. `owner` is
    /// its type name.
    UnknownSlotOwner { owner: String },
    /// A rule names an extension that was not registered.
    UnknownExtension { name: String },
    /// A literal word was declared with two meanings, by the dialect or by it and its base.
    ConflictingLiteralWord {
        word: Word,
        first: LiteralMeaning,
        second: LiteralMeaning,
    },
    /// A dialect drops a literal word it does not inherit, or drops one twice.
    UnknownLiteralWord { word: Word },
    /// A construct is listed as not supported yet, and the dialect reads its example.
    SupportedConstructListed { construct: Form },
    /// The example of a construct listed as not supported yet does not show it: it gives `error`,
    /// and not (or not only) the construct's warning.
    UnsupportedExampleFails { construct: Form, error: ParseError },
}

impl From<LexicalConfigError> for SyntaxError {
    fn from(error: LexicalConfigError) -> Self {
        match error {
            LexicalConfigError::InvalidWordPrefix { prefix, conflict } => {
                Self::InvalidWordPrefix { prefix, conflict }
            }
            LexicalConfigError::BracketQuoteAndSymbol { symbol } => {
                Self::BracketQuoteAndSymbol { symbol }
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
            Self::BracketQuoteAndSymbol { symbol } => LexicalConfigError::BracketQuoteAndSymbol {
                symbol: symbol.clone(),
            }
            .fmt(f),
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
            Self::ReplacedHook { hook, by } => write!(
                f,
                "the hook `{hook}` was replaced by `{by}`, and cannot be registered beside it"
            ),
            Self::NothingToReplace { replaced, by } => write!(
                f,
                "`{by}` replaces the hook `{replaced}`, which the dialect does not inherit"
            ),
            Self::SecondQueryHook { first, second } => write!(
                f,
                "the dialect has two query hooks, `{first}` and `{second}`; it can have one"
            ),
            Self::NotACoreKind { hook } => write!(
                f,
                "the hook `{hook}` names a core node kind that does not exist; leave `core_kind` out to get a kind of its own"
            ),
            Self::UnknownSlotOwner { owner } => write!(
                f,
                "a clause belongs to the hook `{owner}`, which is not registered"
            ),
            Self::UnknownExtension { name } => write!(
                f,
                "a rule uses the extension `{name}`, which was not registered with `extension`"
            ),
            Self::ConflictingLiteralWord {
                word,
                first,
                second,
            } => write!(
                f,
                "the literal word `{}` is declared both as {first} and as {second}; a word has one meaning, and an inherited one must be dropped with `without_literal_words` first",
                word.text()
            ),
            Self::UnknownLiteralWord { word } => write!(
                f,
                "the literal word `{}` cannot be dropped: it is not inherited, or it is dropped twice",
                word.text()
            ),
            Self::SupportedConstructListed { construct } => write!(
                f,
                "`{construct}` is listed as not supported yet, but the dialect reads its example; remove it from the list"
            ),
            Self::UnsupportedExampleFails { construct, error } => {
                let span = error.span();
                write!(
                    f,
                    "the example of `{construct}`, listed as not supported yet, must give that warning and nothing else, but at bytes {}..{}: {error}",
                    u32::from(span.start()),
                    u32::from(span.end())
                )
            }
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
            Self::QueryTermNotReserved { hook, word } => write!(
                f,
                "the query term `{hook}` begins with `{0}`, which the dialect does not reserve; reserve it, or a column named `{0}` in brackets would be read as a query",
                word.text()
            ),
            Self::NoQueryBeginsWith { word } => write!(
                f,
                "`{}` is listed as a word of a query that can be a name, but no query of the dialect begins with it",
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

impl Error for SyntaxError {}
