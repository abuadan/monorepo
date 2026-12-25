//! The engine: parses the constructs a dialect declares, by interpreting its rules.
//!
//! ```text
//! dialect_clauses = { clause_from_the_dialect }      each at most once, in the dialect's slot order
//! table_source    = a form the dialect declares for a table in FROM
//! ```
//!
//! Nothing here knows a dialect's words. The dialect's ordered clause slots
//! (`Syntax::clauses_of`) say what can follow in a construct, and its table sources
//! (`Syntax::table_sources`) say what else a table can be. A construct is a form with a [`Rule`] or
//! a hook. This module chooses one by its first tokens (the longest match wins), checks order and
//! repetition for clauses, and interprets a form's rule; [`super::hooks`] runs a hook. It always
//! consumes at least one token for an accepted clause, because every rule begins with a terminal
//! (checked when the dialect is built).
//!
//! `Extension` rules run the Rust code the dialect registered under that name.

use super::{expr, from, hooks, name, query};
use crate::Syntax;
use crate::extension::{ExtensionContext, ExtensionFailed};
use crate::hook::{Entry, HookSlot, LiteralForm};
use crate::names::{Name, NodeName};
use crate::operator_form::Symbol;
use crate::parser::{Parser, Recover, is_literal, is_number, is_quoted_or_literal};
use crate::spec::{
    ClauseSlot, FormSlot, NodeRef, Primitive, Role, Rule, Separator, SlotClause, Terminal,
    TokenForm,
};
use crate::{Expectation, ParseError};
use chronicle_lexer::{Shape, TextRange, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

/// Parse the clauses of `slots` that follow, in any number.
///
/// Each clause is parsed under a recovery guard: a clause that is repeated, out of order or
/// malformed is reported and skipped up to the next clause, and the rest still parses.
pub(super) fn parse_clauses(parser: &mut Parser<'_>, slots: &[ClauseSlot]) {
    let syntax = parser.syntax();
    // Slots seen so far in this construct, with how and where each began.
    let mut seen: Vec<(Choice, TextRange)> = Vec::new();
    // Where the clause before this one failed, if it did.
    let mut failed_at = None;
    let boundary = |parser: &Parser<'_>| {
        query::at_clause_boundary(parser) || clause_at(parser, slots).is_some()
    };
    let key = |choice: &Choice| slots[choice.index].key_as_written(choice.way);
    while parser.peek().is_some() {
        let Some(choice) = clause_at(parser, slots) else {
            break;
        };
        let index = choice.index;
        if failed_at.take() == Some(parser.position())
            && let Some((begun, _)) = seen.last()
            && begun.index == index
            && is_later_part(&slots[index], begun.way, choice.way)
        {
            // `OFFSET 2 FETCH FIRST 5 ROWS ONLY`, with no `ROWS`: the error is reported, and the
            // rest belongs to the clause that failed.
            parser.skip(Recover::Clause, boundary);
            continue;
        }
        parser.guard(Recover::Clause, boundary, |parser| {
            let Some(token) = parser.peek() else {
                return Ok(());
            };
            if let Some(&(_, first)) = seen.iter().find(|(seen, _)| seen.index == index) {
                return Err(ParseError::duplicate_clause(token, &key(&choice), first));
            }
            if let Some((later, span)) = seen.iter().find(|(seen, _)| seen.index > index) {
                return Err(ParseError::clause_out_of_order(
                    token,
                    &key(&choice),
                    &key(later),
                    *span,
                ));
            }
            seen.push((choice, token.span()));
            let parsed = match &slots[index].clause {
                SlotClause::Rule(spec) => parse_construct(parser, syntax, &spec.node, &spec.rule),
                SlotClause::Hook(clause) => match syntax.hook(clause.hook()) {
                    Some(hook) => hooks::run_hook(parser, hook, Entry::Start),
                    // The builder registers a clause's hook with its slot.
                    None => Err(parser.error(Expectation::Named(clause.words().into()))),
                },
            };
            if parsed.is_err() {
                failed_at = Some(parser.position());
            }
            parsed
        });
    }
}

/// Whether what begins `slot` in its way `next` can be a later part of the clause that began in its
/// way `begun`: the `FETCH` of `OFFSET .. FETCH ..`. A clause's hook lists its ways in the order it is
/// written in, and one that begins with the same word is the clause again.
fn is_later_part(slot: &ClauseSlot, begun: usize, next: usize) -> bool {
    let first = |way: usize| slot.dispatch.get(way).and_then(|words| words.first());
    next > begun && first(next) != first(begun)
}

/// The slot whose clause begins at the next tokens, and how.
fn clause_at<'s>(
    parser: &Parser<'_>,
    slots: impl IntoIterator<Item = &'s ClauseSlot>,
) -> Option<Choice> {
    choose(
        parser,
        0,
        slots.into_iter().map(|slot| slot.dispatch.as_slice()),
        Partial::Choose,
    )
}

/// Whether the next tokens begin a clause of a query, which tells a bare alias apart from the
/// clause that follows.
pub(super) fn at_query_clause(parser: &Parser<'_>) -> bool {
    clause_at(parser, parser.syntax().query_clauses()).is_some()
}

/// What begins at the next tokens: a form whose rule the engine interprets, or a hook.
pub(super) enum Start<'d> {
    Rule { node: &'d NodeRef, rule: &'d Rule },
    Hook(&'d HookSlot),
}

/// Something chosen by its first words, and how many tokens chose it.
pub(super) struct Found<'d> {
    start: Start<'d>,
    pub(super) len: usize,
}

/// The form of `forms`, or the hook of `hooks` (indexes into the syntax's), that begins `offset`
/// tokens ahead.
fn start_at<'d>(
    parser: &Parser<'d>,
    offset: usize,
    forms: &'d [FormSlot],
    hooks: &'d [usize],
    partial: Partial,
) -> Option<Found<'d>> {
    let all = parser.syntax().hooks();
    let next = parser.nth(offset)?.text();
    let candidates = forms
        .iter()
        .map(|form| form.dispatch.as_slice())
        .chain(hooks.iter().map(|&index| all[index].dispatch_at(next)));
    let choice = choose(parser, offset, candidates, partial)?;
    let start = match forms.get(choice.index) {
        Some(form) => Start::Rule {
            node: &form.spec.node,
            rule: &form.spec.rule,
        },
        None => Start::Hook(&all[hooks[choice.index - forms.len()]]),
    };
    Some(Found {
        start,
        len: choice.len,
    })
}

/// Parse what [`start_at`] found.
fn parse_start(parser: &mut Parser<'_>, start: &Start<'_>) -> Result<(), ParseError> {
    match start {
        Start::Rule { node, rule } => parse_construct(parser, parser.syntax(), node, rule),
        Start::Hook(slot) => hooks::run_operand_hook(parser, slot),
    }
}

/// Parse `rule` in its node.
fn parse_construct(
    parser: &mut Parser<'_>,
    syntax: &Syntax,
    node: &NodeRef,
    rule: &Rule,
) -> Result<(), ParseError> {
    parser.start(node_kind(syntax, node));
    parse_rule(parser, syntax, rule)?;
    parser.finish();
    Ok(())
}

fn join_at<'d>(parser: &Parser<'d>, partial: Partial) -> Option<Found<'d>> {
    let syntax = parser.syntax();
    start_at(
        parser,
        0,
        syntax.join_forms(),
        &syntax.places().joins,
        partial,
    )
}

/// Whether the next tokens begin a join, which tells a bare alias apart from the join after it.
pub(super) fn at_join(parser: &Parser<'_>) -> bool {
    join_at(parser, Partial::Reject).is_some()
}

/// Whether the next tokens begin a join, even only by its first word (`LEFT u`), so that parsing it
/// says what the join needed.
pub(super) fn at_partial_join(parser: &Parser<'_>) -> bool {
    join_at(parser, Partial::Choose).is_some()
}

/// Parse the join that begins at the next tokens, if there is one.
pub(super) fn parse_join(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    match join_at(parser, Partial::Choose) {
        Some(found) => parse_start(parser, &found.start),
        None => Ok(()),
    }
}

/// The statement form or hook that begins at the next tokens, if any. A statement word on its own
/// (`CREATE x`) is still chosen, so the error says what the statement needed next.
fn statement_at<'d>(parser: &Parser<'d>) -> Option<Found<'d>> {
    let syntax = parser.syntax();
    let hooks = &syntax.places().statements;
    start_at(parser, 0, syntax.statement_forms(), hooks, Partial::Choose)
}

/// Parse the statement form or hook that begins at the next tokens, if there is one.
pub(super) fn parse_statement_form(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    let Some(found) = statement_at(parser) else {
        return Ok(false);
    };
    parse_start(parser, &found.start)?;
    Ok(true)
}

/// Whether one of the dialect's statement forms or hooks begins at the next tokens.
pub(super) fn at_statement_form(parser: &Parser<'_>) -> bool {
    statement_at(parser).is_some()
}

/// Consume the next token if it is one of the dialect's statement terminators (`;`), and say
/// whether it was.
pub(super) fn eat_terminator(parser: &mut Parser<'_>) -> bool {
    at_terminator(parser) && parser.eat_fixed()
}

/// Whether the next token is one of the dialect's statement terminators (`;`).
pub(super) fn at_terminator(parser: &Parser<'_>) -> bool {
    parser
        .syntax()
        .separators()
        .iter()
        .any(|separator| match separator {
            Separator::Terminator(symbol) => at_symbol(parser, 0, symbol.text()),
            // The parser ends a batch itself (`Parser::bump_batch_line`).
            Separator::BatchLine(_) => false,
        })
}

fn query_term_at<'d>(parser: &Parser<'d>, partial: Partial) -> Option<Found<'d>> {
    let hooks = &parser.syntax().places().query_terms;
    start_at(parser, 0, &[], hooks, partial)
}

/// Whether one of the dialect's query terms begins at the next tokens.
pub(super) fn at_query_term(parser: &Parser<'_>) -> bool {
    query_term_at(parser, Partial::Reject).is_some()
}

/// Whether a query term or the query hook begins `offset` tokens ahead with a word.
pub(super) fn at_query_word(parser: &Parser<'_>, offset: usize) -> bool {
    let syntax = parser.syntax();
    let places = syntax.places();
    let mut hooks = places.query_terms.iter().chain(&places.query);
    hooks.any(|&index| {
        syntax.hooks()[index].dispatch().iter().any(|way| {
            matches!(way.first(), Some(Terminal::Word(_)))
                && way.iter().enumerate().all(|(place, terminal)| {
                    matches_terminal(parser, syntax, offset + place, terminal)
                })
        })
    })
}

/// The dialect's query hook, which parses every query, if it has one.
pub(super) fn query_hook(syntax: &Syntax) -> Option<&HookSlot> {
    syntax.places().query.map(|index| &syntax.hooks()[index])
}

/// Whether the dialect's query hook begins with the next tokens.
pub(super) fn at_query_hook(parser: &Parser<'_>) -> bool {
    query_hook(parser.syntax())
        .is_some_and(|slot| choose_full(parser, std::iter::once(slot.dispatch())).is_some())
}

/// Parse the dialect's query term that begins at the next tokens. Returns whether there was one.
pub(super) fn parse_query_term(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    let Some(found) = query_term_at(parser, Partial::Choose) else {
        return Ok(false);
    };
    parse_start(parser, &found.start)?;
    Ok(true)
}

/// Whether the next token is `terminal`, for [`ParserApi::at`](crate::hook::ParserApi::at).
pub(crate) fn hook_at(parser: &Parser<'_>, terminal: &Terminal) -> bool {
    hook_at_nth(parser, 0, terminal)
}

/// Whether the token `offset` places after the next one is `terminal`, for
/// [`ParserApi::at_nth`](crate::hook::ParserApi::at_nth).
pub(crate) fn hook_at_nth(parser: &Parser<'_>, offset: usize, terminal: &Terminal) -> bool {
    matches_terminal(parser, parser.syntax(), offset, terminal)
}

/// Whether the next token is an unquoted word that is a name somewhere in the dialect, for
/// [`ParserApi::at_bare_word`](crate::hook::ParserApi::at_bare_word).
pub(crate) fn hook_at_bare_word(parser: &Parser<'_>) -> bool {
    clean_token(parser, 0).is_some_and(|token| {
        token.kind() == TokenKind::Word
            && !parser.syntax().words().is_reserved_as_name(token.text())
    })
}

/// Whether the next token is a clean number literal, for
/// [`ParserApi::expect_number`](crate::hook::ParserApi::expect_number).
pub(crate) fn hook_at_number(parser: &Parser<'_>) -> bool {
    clean_token(parser, 0).is_some_and(is_number)
}

/// Whether the next token is a clean literal of `form`, for
/// [`ParserApi::at_literal`](crate::hook::ParserApi::at_literal).
pub(crate) fn hook_at_literal(parser: &Parser<'_>, form: LiteralForm) -> bool {
    clean_token(parser, 0).is_some_and(|token| match form {
        LiteralForm::Integer => {
            is_number(token) && token.text().bytes().all(|byte| byte.is_ascii_digit())
        }
        LiteralForm::PlainNumber => is_number(token) && !token.text().contains('_'),
        LiteralForm::PlainString => {
            matches!(token.shape(), Shape::String(shape) if shape.prefix(token.text()).is_none())
        }
        LiteralForm::Parameter => matches!(token.shape(), Shape::Parameter(_)),
    })
}

/// Consume a literal with the `UESCAPE` clause that may follow a `U&` string, for
/// [`ParserApi::eat`](crate::hook::ParserApi::eat).
pub(crate) fn hook_bump_literal(parser: &mut Parser<'_>) {
    name::bump_literal(parser);
}

/// The expression form, or the expression or prefix hook, that begins at the next tokens, if any.
/// Only one that matches in full is chosen, so `cast` on its own is still a column name.
pub(super) fn expression_form_at<'d>(parser: &Parser<'d>) -> Option<Found<'d>> {
    let syntax = parser.syntax();
    let hooks = &syntax.places().operands;
    start_at(parser, 0, syntax.expression_forms(), hooks, Partial::Reject)
}

impl Found<'_> {
    pub(super) fn is_hook(&self) -> bool {
        matches!(self.start, Start::Hook(_))
    }

    /// Parse what was found at the next tokens.
    pub(super) fn parse(&self, parser: &mut Parser<'_>) -> Result<(), ParseError> {
        parse_start(parser, &self.start)
    }
}

/// The source or the table factor hook that begins at the next tokens.
fn table_source_at(parser: &Parser<'_>) -> Option<Choice> {
    let syntax = parser.syntax();
    let hooks = syntax.places().table_factors.iter();
    let sources = syntax.table_sources().iter();
    choose_full(
        parser,
        sources
            .map(|source| source.dispatch.as_slice())
            .chain(hooks.map(|&index| syntax.hooks()[index].dispatch())),
    )
}

/// Whether a form or a hook the dialect declares for a table begins at the next tokens.
pub(super) fn at_table_source(parser: &Parser<'_>) -> bool {
    table_source_at(parser).is_some()
}

/// A table in `FROM` that a dialect declares a form or a hook for, if the next tokens begin one.
/// Returns whether one was parsed. Only one that matches in full is chosen, so a table that merely
/// shares a first word with a form (a table named `unnest`) is still an ordinary name.
pub(super) fn parse_table_source(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    let Some(choice) = table_source_at(parser) else {
        return Ok(false);
    };
    let syntax = parser.syntax();
    let sources = syntax.table_sources();
    match sources.get(choice.index) {
        Some(source) => parse_construct(parser, syntax, &source.spec.node, &source.spec.rule)?,
        None => {
            let index = syntax.places().table_factors[choice.index - sources.len()];
            hooks::run_hook(parser, &syntax.hooks()[index], Entry::Start)?;
        }
    }
    Ok(true)
}

/// The kind of node a construct produces.
pub(crate) fn node_kind(syntax: &Syntax, node: &NodeRef) -> SyntaxKind {
    match node {
        NodeRef::Role(Role::WindowFilter) => SyntaxKind::WindowFilterClause,
        NodeRef::Role(Role::TableSource) => SyntaxKind::TableSource,
        NodeRef::Role(Role::Where) => SyntaxKind::WhereClause,
        NodeRef::Role(Role::GroupBy) => SyntaxKind::GroupByClause,
        NodeRef::Role(Role::Having) => SyntaxKind::HavingClause,
        NodeRef::Role(Role::OrderBy) => SyntaxKind::OrderByClause,
        NodeRef::Role(Role::Limit) => SyntaxKind::LimitClause,
        NodeRef::Role(Role::SortItem) => SyntaxKind::SortItem,
        NodeRef::Role(Role::Cast) => SyntaxKind::CastExpr,
        NodeRef::Role(Role::Case) => SyntaxKind::CaseExpr,
        NodeRef::Role(Role::Extract) => SyntaxKind::ExtractExpr,
        NodeRef::Role(Role::WhenBranch) => SyntaxKind::WhenBranch,
        NodeRef::Role(Role::Join) => SyntaxKind::JoinClause,
        NodeRef::Role(Role::JoinOn) => SyntaxKind::JoinOn,
        NodeRef::Role(Role::JoinUsing) => SyntaxKind::JoinUsing,
        NodeRef::Role(Role::Create) => SyntaxKind::CreateStatement,
        NodeRef::Role(Role::SpecialCall) => SyntaxKind::SpecialCallExpr,
        NodeRef::Role(Role::Quantified) => SyntaxKind::QuantifiedExpr,
        NodeRef::Role(Role::Interval) => SyntaxKind::IntervalExpr,
        NodeRef::Role(Role::TypedLiteral) => SyntaxKind::TypedLiteralExpr,
        NodeRef::Role(Role::ArrayLiteral) => SyntaxKind::ArrayExpr,
        NodeRef::Role(Role::StructLiteral) => SyntaxKind::StructExpr,
        NodeRef::Role(Role::Wildcard) => SyntaxKind::Wildcard,
        NodeRef::Role(Role::WildcardExcept) => SyntaxKind::WildcardExcept,
        NodeRef::Role(Role::WildcardReplace) => SyntaxKind::WildcardReplace,
        NodeRef::Role(Role::WindowCall) => SyntaxKind::WindowCallExpr,
        NodeRef::Role(Role::WindowSpec) => SyntaxKind::WindowSpec,
        NodeRef::Role(Role::WindowFrame) => SyntaxKind::WindowFrame,
        NodeRef::Role(Role::Window) => SyntaxKind::WindowClause,
        NodeRef::Role(Role::NamedWindow) => SyntaxKind::NamedWindow,
        NodeRef::Role(Role::Insert) => SyntaxKind::InsertStatement,
        NodeRef::Role(Role::Update) => SyntaxKind::UpdateStatement,
        NodeRef::Role(Role::Delete) => SyntaxKind::DeleteStatement,
        NodeRef::Role(Role::Merge) => SyntaxKind::MergeStatement,
        NodeRef::Role(Role::Values) => SyntaxKind::ValuesClause,
        NodeRef::Role(Role::ValuesRow) => SyntaxKind::ValuesRow,
        NodeRef::Role(Role::SetClause) => SyntaxKind::SetClause,
        NodeRef::Role(Role::Assignment) => SyntaxKind::Assignment,
        NodeRef::Role(Role::Returning) => SyntaxKind::ReturningClause,
        NodeRef::Role(Role::MergeWhen) => SyntaxKind::MergeWhen,
        NodeRef::Role(Role::ColumnDef) => SyntaxKind::ColumnDef,
        NodeRef::Role(Role::Constraint) => SyntaxKind::Constraint,
        NodeRef::Role(Role::Alter) => SyntaxKind::AlterStatement,
        NodeRef::Role(Role::AlterAction) => SyntaxKind::AlterAction,
        NodeRef::Role(Role::Drop) => SyntaxKind::DropStatement,
        NodeRef::Private(name) => syntax
            .private_kind(name.as_str())
            .map_or(SyntaxKind::Error, SyntaxKind::from_raw),
    }
}

/// Whether a form whose first terminal matches, but not the rest, is still chosen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Partial {
    /// Yes: the error then says what that form wanted next (`expected BY`) instead of a generic
    /// "end of input".
    Choose,
    /// No: the tokens are something else, such as an ordinary name.
    Reject,
}

/// The candidate chosen by the next tokens, which of its keys they matched, and how many of them
/// that key took.
pub(super) struct Choice {
    pub(super) index: usize,
    way: usize,
    pub(super) len: usize,
}

/// The candidate whose whole form begins at the next tokens; the longest wins.
pub(super) fn choose_full<'k>(
    parser: &Parser<'_>,
    candidates: impl Iterator<Item = &'k [Vec<Terminal>]>,
) -> Option<Choice> {
    choose(parser, 0, candidates, Partial::Reject)
}

/// The candidate whose form begins `offset` tokens ahead. The longest form that matches in full
/// wins; failing that, with [`Partial::Choose`], the first whose first terminal matches.
fn choose<'k>(
    parser: &Parser<'_>,
    offset: usize,
    candidates: impl Iterator<Item = &'k [Vec<Terminal>]>,
    partial_rule: Partial,
) -> Option<Choice> {
    let syntax = parser.syntax();
    let mut full: Option<Choice> = None;
    let mut partial: Option<(usize, usize)> = None;
    for (index, keys) in candidates.enumerate() {
        for (way, key) in keys.iter().enumerate() {
            let Some((first, rest)) = key.split_first() else {
                continue;
            };
            if !matches_terminal(parser, syntax, offset, first) {
                continue;
            }
            partial.get_or_insert((index, way));
            let matches = rest.iter().enumerate().all(|(place, terminal)| {
                matches_terminal(parser, syntax, offset + place + 1, terminal)
            });
            if matches && full.as_ref().is_none_or(|best| key.len() > best.len) {
                full = Some(Choice {
                    index,
                    way,
                    len: key.len(),
                });
            }
        }
    }
    full.or(match partial_rule {
        Partial::Choose => partial.map(|(index, way)| Choice { index, way, len: 1 }),
        Partial::Reject => None,
    })
}

fn matches_terminal(
    parser: &Parser<'_>,
    syntax: &Syntax,
    offset: usize,
    terminal: &Terminal,
) -> bool {
    match terminal {
        Terminal::Word(word) => at_word(parser, offset, word.text()),
        Terminal::Symbol(symbol) => at_symbol(parser, offset, symbol.text()),
        Terminal::Token(name) => at_token_form(parser, syntax, offset, name.as_str()),
        Terminal::Literal => clean_token(parser, offset).is_some_and(is_literal),
    }
}

/// A clean token at `offset`: one without a lexical error.
fn clean_token<'a>(parser: &Parser<'a>, offset: usize) -> Option<Token<'a>> {
    parser.nth(offset).filter(|token| token.error().is_none())
}

fn at_word(parser: &Parser<'_>, offset: usize, word: &str) -> bool {
    clean_token(parser, offset).is_some_and(|token| {
        token.kind() == TokenKind::Word && token.text().eq_ignore_ascii_case(word)
    })
}

fn at_symbol(parser: &Parser<'_>, offset: usize, symbol: &str) -> bool {
    clean_token(parser, offset).is_some_and(|token| is_symbol_token(token, symbol))
}

/// Consume the punctuation or operator `symbol` if it is next, and say whether it was.
pub(super) fn eat_symbol(parser: &mut Parser<'_>, symbol: &str) -> bool {
    at_symbol(parser, 0, symbol) && parser.eat_fixed()
}

/// Consume a token of the form `name` in the node named after it (`StageName` around `@stage`).
pub(crate) fn hook_bump_token_form(parser: &mut Parser<'_>, name: &Name) {
    match parser.syntax().token_form_kind(name) {
        Some(kind) => {
            parser.start(kind);
            parser.eat_fixed();
            parser.finish();
        }
        // The caller saw a token of the form, so it exists; a bare token keeps the input lossless.
        None => {
            parser.eat_fixed();
        }
    }
}

fn token_form<'d>(syntax: &'d Syntax, name: &str) -> Option<&'d TokenForm> {
    syntax
        .token_forms()
        .iter()
        .find(|form| form.name.as_str() == name)
}

fn at_token_form(parser: &Parser<'_>, syntax: &Syntax, offset: usize, name: &str) -> bool {
    let Some(token) = clean_token(parser, offset) else {
        return false;
    };
    token_form(syntax, name).is_some_and(|form| is_token_form(token, &form.prefix))
}

/// Whether `token` is the punctuation or operator `symbol`.
fn is_symbol_token(token: Token<'_>, symbol: &str) -> bool {
    token.kind() != TokenKind::Word && !is_quoted_or_literal(token) && token.text() == symbol
}

/// Whether `token` is a prefixed word with `prefix`: the lexer's kind and prefix, not its text.
fn is_token_form(token: Token<'_>, prefix: &Symbol) -> bool {
    token.kind() == TokenKind::PrefixedWord && token.word_prefix() == Some(prefix.text())
}

/// Whether the next token could begin `rule`, with one token of lookahead.
fn starts(parser: &Parser<'_>, syntax: &Syntax, rule: &Rule) -> bool {
    match rule {
        Rule::Word(word) => at_word(parser, 0, word.text()),
        Rule::Symbol(symbol) => at_symbol(parser, 0, symbol.text()),
        Rule::Token(name) => at_token_form(parser, syntax, 0, name.as_str()),
        Rule::Name(spec) => parser.at_name(0, spec.position),
        Rule::Core(primitive) => parser.peek().is_some_and(|token| match primitive {
            Primitive::Expr => expr::at_expr_start(parser),
            Primitive::DataType => name::at_data_type(parser),
            Primitive::Literal => is_literal(token),
            Primitive::Query => query::at_query_start(parser),
            Primitive::TableReference => from::at_table_reference(parser),
        }),
        Rule::Extension(_) => false,
        Rule::Seq(rules) => {
            for (index, rule) in rules.iter().enumerate() {
                if starts(parser, syntax, rule) {
                    // `( name` is a column list but `( SELECT` is a query: when a punctuation
                    // symbol is followed by a required name, the token after it must be one too.
                    if matches!(rule, Rule::Symbol(_))
                        && let Some(Rule::List { item, .. }) = rules.get(index + 1)
                        && let Rule::Name(spec) = &**item
                    {
                        return parser.at_name(1, spec.position);
                    }
                    return true;
                }
                if !matches!(rule, Rule::Opt(_) | Rule::Many(_)) {
                    return false;
                }
            }
            false
        }
        Rule::Opt(inner) | Rule::Many(inner) | Rule::Node(_, inner) => {
            starts(parser, syntax, inner)
        }
        Rule::OneOf(rules) => rules.iter().any(|rule| starts(parser, syntax, rule)),
        Rule::List { item, .. } => starts(parser, syntax, item),
    }
}

/// Interpret `rule` at the next token. An error is the usual typed one: what was expected, found
/// at the token's own span.
pub(super) fn parse_rule(
    parser: &mut Parser<'_>,
    syntax: &Syntax,
    rule: &Rule,
) -> Result<(), ParseError> {
    match rule {
        Rule::Word(word) => {
            if at_word(parser, 0, word.text()) {
                // A word in a rule is a keyword of the construct, whether or not the dialect
                // reserves it.
                parser.bump_as(SyntaxKind::Keyword);
                Ok(())
            } else {
                Err(parser.error(Expectation::Word(word.clone())))
            }
        }
        Rule::Symbol(symbol) => {
            if eat_symbol(parser, symbol.text()) {
                Ok(())
            } else {
                Err(parser.error(Expectation::Symbol(symbol.clone())))
            }
        }
        Rule::Token(name) => {
            let form = token_form(syntax, name.as_str());
            if at_token_form(parser, syntax, 0, name.as_str()) {
                // The form gives the token its tree kind: a node named after it (`StageName`)
                // around the lexer's `PrefixedWord` token (D91).
                hook_bump_token_form(parser, name);
                Ok(())
            } else {
                let prefix = form
                    .map(|form| form.prefix.text().to_owned())
                    .unwrap_or_default();
                Err(parser.error(Expectation::Named(format!("a `{prefix}` name").into())))
            }
        }
        Rule::Core(primitive) => parse_primitive(parser, *primitive),
        Rule::Name(spec) => name::parse_spec(parser, *spec),
        Rule::Extension(name) => parse_extension(parser, syntax, name),
        Rule::Seq(rules) => rules
            .iter()
            .try_for_each(|rule| parse_rule(parser, syntax, rule)),
        Rule::Node(node, inner) => {
            parser.start(node_kind(syntax, node));
            parse_rule(parser, syntax, inner)?;
            parser.finish();
            Ok(())
        }
        Rule::Many(inner) => {
            // The rule begins with a terminal (checked when the dialect is built), so each
            // repetition consumes input and the loop ends.
            while starts(parser, syntax, inner) {
                parse_rule(parser, syntax, inner)?;
            }
            Ok(())
        }
        Rule::Opt(inner) => {
            if starts(parser, syntax, inner) {
                parse_rule(parser, syntax, inner)?;
            }
            Ok(())
        }
        Rule::OneOf(rules) => match rules.iter().find(|rule| starts(parser, syntax, rule)) {
            Some(rule) => parse_rule(parser, syntax, rule),
            None => Err(parser.error(Expectation::OneOf(alternatives(rules)))),
        },
        Rule::List { item, sep } => {
            parse_rule(parser, syntax, item)?;
            while parser
                .peek()
                .is_some_and(|token| token.error().is_none() && is_symbol_token(token, sep.text()))
                && parser.eat_fixed()
            {
                parse_rule(parser, syntax, item)?;
            }
            Ok(())
        }
    }
}

pub(super) fn parse_primitive(
    parser: &mut Parser<'_>,
    primitive: Primitive,
) -> Result<(), ParseError> {
    match primitive {
        Primitive::Expr => expr::parse_expr(parser),
        Primitive::Literal => match parser.peek() {
            Some(token) if is_literal(token) => {
                name::bump_literal(parser);
                Ok(())
            }
            _ => Err(parser.error(Expectation::Literal)),
        },
        Primitive::Query => query::parse_query(parser),
        Primitive::TableReference => from::parse_table_reference(parser),
        Primitive::DataType => name::parse_data_type(parser),
    }
}

/// The window onto the parser that an extension gets. It records the first error so the parser
/// can report it as a normal [`ParseError`].
struct ExtensionCx<'p, 'a> {
    parser: &'p mut Parser<'a>,
    syntax: &'p Syntax,
    /// The extension's registered name, for an error about how it used the parser.
    name: &'p Name,
    error: Option<ParseError>,
}

impl ExtensionCx<'_, '_> {
    /// Record `error` as the extension's failure and return the marker to fail with.
    fn fail(&mut self, error: ParseError) -> ExtensionFailed {
        self.error = Some(error);
        ExtensionFailed
    }
}

impl ExtensionContext for ExtensionCx<'_, '_> {
    fn at_end(&self) -> bool {
        self.parser.peek().is_none()
    }

    fn peek_text(&self, offset: usize) -> Option<&str> {
        self.parser.nth(offset).map(|token| token.text())
    }

    fn at_word(&self, offset: usize, word: &str) -> bool {
        at_word(self.parser, offset, word)
    }

    fn at_symbol(&self, offset: usize, symbol: &Symbol) -> bool {
        at_symbol(self.parser, offset, symbol.text())
    }

    fn bump(&mut self) -> Result<(), ExtensionFailed> {
        match self.parser.peek() {
            None => {
                let error = self.parser.error(Expectation::AnyToken);
                Err(self.fail(error))
            }
            Some(token) if token.error().is_none() && token.kind() == TokenKind::Word => {
                let error = ParseError::word_without_kind(self.name.as_str(), token.span());
                Err(self.fail(error))
            }
            Some(_) => {
                self.parser.eat_fixed();
                Ok(())
            }
        }
    }

    fn bump_keyword(&mut self) -> Result<(), ExtensionFailed> {
        match self.parser.peek() {
            Some(token) if token.error().is_none() && token.kind() == TokenKind::Word => {
                self.parser.bump_keyword();
                Ok(())
            }
            _ => {
                let error = self.parser.error(Expectation::AnyWord);
                Err(self.fail(error))
            }
        }
    }

    fn start_node(&mut self, node: &NodeName) {
        let kind = node_kind(self.syntax, &NodeRef::Private(node.clone()));
        self.parser.start(kind);
    }

    fn finish_node(&mut self) {
        self.parser.finish();
    }

    fn parse(&mut self, primitive: Primitive) -> Result<(), ExtensionFailed> {
        parse_primitive(self.parser, primitive).map_err(|error| {
            self.error.get_or_insert(error);
            ExtensionFailed
        })
    }

    fn expected(&mut self, what: &str) -> ExtensionFailed {
        let error = self.parser.error(Expectation::Named(what.into()));
        // An explicit expectation replaces what a nested parse recorded: the extension chose it.
        self.error = Some(error);
        ExtensionFailed
    }
}

/// Run the extension registered as `name`.
fn parse_extension(
    parser: &mut Parser<'_>,
    syntax: &Syntax,
    name: &Name,
) -> Result<(), ParseError> {
    let Some(extension) = syntax.extension(name) else {
        // The dialect builder rejects a rule naming an unregistered extension.
        return Err(parser.error(Expectation::Named(
            format!("the `{name}` extension, which is not registered").into(),
        )));
    };
    let mut cx = ExtensionCx {
        parser,
        syntax,
        name,
        error: None,
    };
    match extension.parse(&mut cx) {
        Ok(()) => Ok(()),
        Err(ExtensionFailed) => Err(cx.error.take().unwrap_or_else(|| {
            cx.parser
                .error(Expectation::Named("valid syntax for this construct".into()))
        })),
    }
}

/// The first terminal of each alternative, once each and in order, for "one of `A`, `B`".
fn alternatives(rules: &[Rule]) -> Box<[Terminal]> {
    let mut terminals: Vec<Terminal> = Vec::new();
    let keys = rules.iter().flat_map(|rule| rule.dispatch_keys());
    for first in keys.filter_map(|key| key.into_iter().next()) {
        if !terminals.contains(&first) {
            terminals.push(first);
        }
    }
    terminals.into_boxed_slice()
}
