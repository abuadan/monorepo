//! For the parser's tests: a builder that puts a [`Syntax`] together the way a dialect does, from
//! ANSI's words, type spellings and grammar plus a test's differences. Dialects themselves are
//! assembled in `chronicle-authoring`, which the parser cannot depend on.

use crate::extension::ParserExtension;
use crate::hook::{SlotOwner, SlotPlace, SyntaxHook};
use crate::names::{LevelKey, Name};
use crate::operator_form::{Symbol, Word};
use crate::operators::{Level, LevelPlacement, Operator, SetPlacement};
use crate::spec::{ClauseSpec, FormSpec, Separator, SourceSpec};
use crate::{Syntax, SyntaxBuilder, SyntaxError, ansi};
use chronicle_language::{DialectLabel, TypeSpec, TypeSpellingsBuilder, WordsBuilder};
use chronicle_lexer::LexicalConfig;

pub(crate) struct TestDialect {
    words: WordsBuilder,
    types: TypeSpellingsBuilder,
    syntax: SyntaxBuilder,
}

impl TestDialect {
    /// A syntax named `name` over ANSI's words, type spellings and grammar.
    pub(crate) fn builder(name: &str, lexical: LexicalConfig) -> Self {
        Self {
            words: WordsBuilder::default(),
            types: TypeSpellingsBuilder::default(),
            syntax: Syntax::builder(DialectLabel::new(name), lexical),
        }
        .extends(ansi::syntax())
    }

    pub(crate) fn extends(mut self, base: Syntax) -> Self {
        self.words = WordsBuilder::default().extends(base.words());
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

    pub(crate) fn unreserve<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.words = self.words.unreserve(words);
        self
    }

    pub(crate) fn data_type(mut self, spec: TypeSpec) -> Self {
        self.types = self.types.spelling(spec);
        self
    }

    pub(crate) fn token_form(mut self, name: Name, prefix: Symbol) -> Self {
        self.syntax = self.syntax.token_form(name, prefix);
        self
    }

    pub(crate) fn operator_level(mut self, level: Level, placement: LevelPlacement) -> Self {
        self.syntax = self.syntax.operator_level(level, placement);
        self
    }

    pub(crate) fn operator(mut self, level: impl Into<LevelKey>, operator: Operator) -> Self {
        self.syntax = self.syntax.operator(level, operator);
        self
    }

    pub(crate) fn set_operator(mut self, word: impl Into<Word>, placement: SetPlacement) -> Self {
        self.syntax = self.syntax.set_operator(word, placement);
        self
    }

    pub(crate) fn select_clause(mut self, clause: ClauseSpec) -> Self {
        self.syntax = self.syntax.select_clause(clause);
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

    pub(crate) fn prefix(mut self, level: impl Into<LevelKey>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.prefix(level, hook);
        self
    }

    pub(crate) fn infix(mut self, level: impl Into<LevelKey>, hook: impl SyntaxHook) -> Self {
        self.syntax = self.syntax.infix(level, hook);
        self
    }

    pub(crate) fn postfix(mut self, level: impl Into<LevelKey>, hook: impl SyntaxHook) -> Self {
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

    pub(crate) fn separator(mut self, separator: Separator) -> Self {
        self.syntax = self.syntax.separator(separator);
        self
    }

    pub(crate) fn extension(
        mut self,
        name: Name,
        extension: impl ParserExtension + 'static,
    ) -> Self {
        self.syntax = self.syntax.extension(name, extension);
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
        self.syntax.build(words, types)
    }
}
