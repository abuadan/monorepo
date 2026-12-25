//! For the parser's tests: a builder that puts a [`Syntax`] together the way a dialect does, from
//! the words, types and grammar of `test_sql` plus a test's differences. Dialects themselves are
//! assembled in `chronicle-authoring`, which the parser cannot depend on.

use crate::hook::{SlotOwner, SlotPlace, SyntaxHook};
use crate::names::Name;
use crate::operator_form::{Symbol, Word};
use crate::spec::{
    ClauseSpec, FormSpec, Separator, SourceSpec, UnsupportedConstruct, UnsupportedPlace,
};
use crate::{Syntax, SyntaxBuilder, SyntaxError};
use chronicle_language::{
    DialectLabel, KeywordClass, NamePlaces, NameRulesBuilder, OptionalNames, TypeSpellingsBuilder,
    WordsBuilder,
};
use chronicle_lexer::LexicalConfig;

pub(crate) struct TestDialect {
    words: WordsBuilder,
    name_rules: NameRulesBuilder,
    types: TypeSpellingsBuilder,
    syntax: SyntaxBuilder,
}

impl TestDialect {
    /// A syntax named `name` over the words, types and grammar of `test_sql`.
    pub(crate) fn builder(name: &str, lexical: LexicalConfig) -> Self {
        Self {
            words: WordsBuilder::default(),
            name_rules: NameRulesBuilder::default(),
            types: TypeSpellingsBuilder::default(),
            syntax: Syntax::builder(DialectLabel::new(name), lexical),
        }
        .extends(crate::test_sql::syntax())
    }

    pub(crate) fn extends(mut self, base: Syntax) -> Self {
        self.words = WordsBuilder::default().extends(base.words());
        self.name_rules = NameRulesBuilder::default().extends(base.name_rules());
        self.types = TypeSpellingsBuilder::default().extends(base.type_spellings());
        self.syntax = self.syntax.extends(&base);
        self
    }

    pub(crate) fn reserve<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.words = self.words.reserve(words);
        self
    }

    pub(crate) fn non_reserved<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.words = self.words.non_reserved(words);
        self
    }

    pub(crate) fn word(
        mut self,
        word: impl Into<Word>,
        class: KeywordClass,
        as_name: NamePlaces,
    ) -> Self {
        self.words = self.words.word(word, class, as_name);
        self
    }

    pub(crate) fn optional_names(mut self, optional_names: OptionalNames) -> Self {
        self.words = self.words.optional_names(optional_names);
        self
    }

    pub(crate) fn token_form(mut self, name: Name, prefix: Symbol) -> Self {
        self.syntax = self.syntax.token_form(name, prefix);
        self
    }

    pub(crate) fn select_clause<Owner: SlotOwner>(mut self, clause: ClauseSpec) -> Self {
        self.syntax = self.syntax.select_clause::<Owner>(clause);
        self
    }

    pub(crate) fn statement_form(mut self, form: FormSpec) -> Self {
        self.syntax = self.syntax.statement_form(form);
        self
    }

    pub(crate) fn join_form(mut self, form: FormSpec) -> Self {
        self.syntax = self.syntax.join_form(form);
        self
    }

    pub(crate) fn statement(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.statement(hook);
        self
    }

    pub(crate) fn clause<Owner: SlotOwner>(
        mut self,
        hook: impl SyntaxHook,
        place: impl Into<SlotPlace>,
    ) -> Self {
        self.syntax = self.syntax.clause::<Owner>(hook, place);
        self
    }

    pub(crate) fn expression(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.expression(hook);
        self
    }

    pub(crate) fn prefix(mut self, level: impl Into<Name>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.prefix(level, hook);
        self
    }

    pub(crate) fn infix(mut self, level: impl Into<Name>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.infix(level, hook);
        self
    }

    pub(crate) fn postfix(mut self, level: impl Into<Name>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.postfix(level, hook);
        self
    }

    pub(crate) fn table_factor(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.table_factor(hook);
        self
    }

    pub(crate) fn join(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.join(hook);
        self
    }

    pub(crate) fn query_term(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.query_term(hook);
        self
    }

    pub(crate) fn query_words_as_names<W: Into<Word>>(
        mut self,
        words: impl IntoIterator<Item = W>,
    ) -> Self {
        self.syntax = self.syntax.query_words_as_names(words);
        self
    }

    pub(crate) fn query(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.query(hook);
        self
    }

    pub(crate) fn replace<Replaced: SyntaxHook>(mut self, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.replace::<Replaced>(hook);
        self
    }

    pub(crate) fn separator(mut self, separator: Separator) -> Self {
        self.syntax = self.syntax.separator(separator);
        self
    }

    pub(crate) fn not_supported_yet(
        mut self,
        construct: impl Into<UnsupportedConstruct>,
        place: UnsupportedPlace,
        example: &str,
    ) -> Self {
        self.syntax = self.syntax.not_supported_yet(construct, place, example);
        self
    }

    pub(crate) fn expression_form(mut self, form: FormSpec) -> Self {
        self.syntax = self.syntax.expression_form(form);
        self
    }

    pub(crate) fn table_source(mut self, source: SourceSpec) -> Self {
        self.syntax = self.syntax.table_source(source);
        self
    }

    /// The syntax, or the parser's error. A test's word or type data is valid.
    pub(crate) fn build(self) -> Result<Syntax, SyntaxError> {
        let words = self.words.build().expect("a test's words are valid");
        let types = self
            .types
            .build()
            .expect("a test's type spellings are valid");
        let name_rules = self
            .name_rules
            .build()
            .expect("a test's name rules are valid");
        self.syntax.build(words, name_rules, types)
    }
}
