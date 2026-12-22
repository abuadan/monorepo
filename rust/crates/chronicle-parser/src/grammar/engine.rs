//! The engine: parses the constructs a dialect declares, by interpreting its rules.
//!
//! ```text
//! dialect_clauses = { clause_from_the_dialect }      each at most once, in the dialect's slot order
//! table_source    = a form the dialect declares for a table in FROM
//! ```
//!
//! Nothing here knows a dialect's words. The dialect's ordered clause slots (`Syntax::select_clauses`)
//! say what can follow the core SELECT, and its table sources (`Syntax::table_sources`) say what
//! else a table can be. This module chooses a construct by up to two tokens of lookahead (the
//! longest matching form wins), checks order and repetition for clauses, and interprets the
//! construct's [`Rule`]. It always consumes at least one token for an accepted clause, because every
//! rule begins with a terminal (checked when the dialect is built).
//!
//! `Extension` rules run the Rust code the dialect registered under that name.

use super::{expr, from, name, query, select};
use crate::Syntax;
use crate::extension::{ExtensionContext, ExtensionFailed};
use crate::hook::{HookSlot, ParserApi};
use crate::keywords::Keyword;
use crate::names::{Name, NodeName};
use crate::operator_form::Symbol;
use crate::parser::{Parser, Recover, is_literal, is_number, is_quoted_or_literal};
use crate::spec::{
    CoreClause, FormSpec, NamePosition, NameRole, NameShape, NameSpec, NodeRef, Primitive, Role,
    Rule, Terminal, TokenForm,
};
use crate::{Expectation, NoProgress, ParseError};
use chronicle_lexer::{TextRange, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

/// Parse the dialect's clauses that follow the core SELECT. `from` is where a `FROM` clause began,
/// if the core parsed one, so a dialect clause declared before it is reported as out of order.
///
/// Each clause is parsed under a recovery guard: a clause that is repeated, out of order or
/// malformed is reported and skipped up to the next clause, and the rest still parses.
pub(super) fn parse_select_clauses(parser: &mut Parser<'_>, from: Option<TextRange>) {
    let syntax = parser.syntax();
    let slots = syntax.select_clauses();
    // Slots seen so far in this SELECT, with where each began.
    let mut seen: Vec<(usize, TextRange)> = Vec::new();
    if let Some(span) = from
        && let Some(index) = slots
            .iter()
            .position(|slot| slot.core() == Some(CoreClause::From))
    {
        seen.push((index, span));
    }
    while parser.peek().is_some() {
        let Some(index) = choose(
            parser,
            syntax,
            slots.iter().map(|slot| slot.dispatch.as_slice()),
            Partial::Choose,
        ) else {
            break;
        };
        let slot = &slots[index];
        // A clause nothing parses yet (`WINDOW`) still has its order and repetition checked, then
        // ends the SELECT; the statement reports what is left.
        let mut unparsed = false;
        parser.guard(Recover::Clause, select::at_clause_boundary, |parser| {
            let Some(token) = parser.peek() else {
                return Ok(());
            };
            if let Some(&(_, first)) = seen.iter().find(|(seen_index, _)| *seen_index == index) {
                return Err(ParseError::duplicate_clause(token, &slot.key, first));
            }
            if let Some(&(later, span)) = seen.iter().find(|(seen_index, _)| *seen_index > index) {
                return Err(ParseError::clause_out_of_order(
                    token,
                    &slot.key,
                    &slots[later].key,
                    span,
                ));
            }
            seen.push((index, token.span));
            let Some(spec) = &slot.spec else {
                unparsed = true;
                return Ok(());
            };
            parser.start(node_kind(syntax, &spec.node));
            parse_rule(parser, syntax, &spec.rule)?;
            parser.finish();
            Ok(())
        });
        if unparsed {
            break;
        }
    }
}

/// Whether the next tokens begin a clause of a SELECT (a core one or a dialect's), which tells a
/// bare alias apart from the clause that follows.
pub(super) fn at_select_clause(parser: &Parser<'_>) -> bool {
    let syntax = parser.syntax();
    choose(
        parser,
        syntax,
        syntax
            .select_clauses()
            .iter()
            .map(|slot| slot.dispatch.as_slice()),
        Partial::Choose,
    )
    .is_some()
}

fn join_at(parser: &Parser<'_>, partial: Partial) -> Option<usize> {
    let syntax = parser.syntax();
    choose(
        parser,
        syntax,
        syntax
            .join_forms()
            .iter()
            .map(|join| join.dispatch.as_slice()),
        partial,
    )
}

/// Whether the next tokens begin a join, which tells a bare alias apart from the join after it.
pub(super) fn at_join(parser: &Parser<'_>) -> bool {
    join_at(parser, Partial::Reject).is_some()
}

/// Parse the join that begins at the next tokens. Returns whether there was one.
pub(super) fn parse_join(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    // A join word on its own (`LEFT u`) is still chosen, so the error says what the join needed.
    let Some(index) = join_at(parser, Partial::Choose) else {
        return Ok(false);
    };
    let syntax = parser.syntax();
    let join = &syntax.join_forms()[index].spec;
    parser.start(node_kind(syntax, &join.node));
    parse_rule(parser, syntax, &join.rule)?;
    parser.finish();
    Ok(true)
}

/// What begins a statement other than a query: a form the engine interprets, or a hook.
enum StatementStart<'d> {
    Form(&'d FormSpec),
    Hook(&'d HookSlot),
}

/// The statement form or hook that begins at the next tokens, if any. A statement word on its own
/// (`CREATE x`) is still chosen, so the error says what the statement needed next.
fn statement_at<'d>(parser: &Parser<'d>) -> Option<StatementStart<'d>> {
    let syntax = parser.syntax();
    let forms = syntax.statement_forms();
    let hooks = syntax.statement_hooks();
    let index = choose(
        parser,
        syntax,
        forms
            .iter()
            .map(|form| form.dispatch.as_slice())
            .chain(hooks.iter().map(HookSlot::dispatch)),
        Partial::Choose,
    )?;
    match index.checked_sub(forms.len()) {
        None => forms
            .get(index)
            .map(|slot| StatementStart::Form(&slot.spec)),
        Some(hook) => hooks.get(hook).map(StatementStart::Hook),
    }
}

/// Parse the statement form or hook that begins at the next tokens, if there is one.
pub(super) fn parse_statement_form(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    let syntax = parser.syntax();
    match statement_at(parser) {
        None => Ok(false),
        Some(StatementStart::Form(form)) => {
            parser.start(node_kind(syntax, &form.node));
            parse_rule(parser, syntax, &form.rule)?;
            parser.finish();
            Ok(true)
        }
        Some(StatementStart::Hook(slot)) => {
            run_hook(parser, slot)?;
            Ok(true)
        }
    }
}

/// Whether one of the dialect's statement forms or hooks begins at the next tokens.
pub(super) fn at_statement_form(parser: &Parser<'_>) -> bool {
    statement_at(parser).is_some()
}

/// Run a hook chosen by its first words, lending it the parser. A hook that consumed nothing is
/// reported at the token it was chosen by, so the caller's recovery skips it.
fn run_hook(parser: &mut Parser<'_>, slot: &HookSlot) -> Result<(), ParseError> {
    let start = parser.next_span();
    let before = parser.position();
    let mut api = ParserApi::new(parser.lend(), slot);
    let outcome = slot.hook().parse(&mut api);
    *parser = api.into_parser();
    match outcome {
        Err(reported) => Err(reported.into_error()),
        Ok(()) if parser.position() == before => Err(ParseError::hook_made_no_progress(
            slot.name(),
            NoProgress::ConsumedNothing,
            start,
        )),
        Ok(()) => Ok(()),
    }
}

/// Whether the next token is `terminal`, for [`ParserApi::at`].
pub(crate) fn hook_at(parser: &Parser<'_>, terminal: &Terminal) -> bool {
    matches_terminal(parser, parser.syntax(), 0, terminal)
}

/// Whether the next token is an unquoted word the dialect does not reserve, for
/// [`ParserApi::at_bare_word`].
pub(crate) fn hook_at_bare_word(parser: &Parser<'_>) -> bool {
    clean_token(parser, 0)
        .is_some_and(|token| token.kind() == TokenKind::Word && parser.is_name(token))
}

/// Whether the next token is a clean number literal, for [`ParserApi::expect_number`].
pub(crate) fn hook_at_number(parser: &Parser<'_>) -> bool {
    clean_token(parser, 0).is_some_and(is_number)
}

/// Consume a literal with the `UESCAPE` clause that may follow a `U&` string, for
/// [`ParserApi::eat`].
pub(crate) fn hook_bump_literal(parser: &mut Parser<'_>) {
    name::bump_literal(parser);
}

/// Parse a name, or names joined by dots, for [`ParserApi::name_path`].
pub(crate) fn hook_name_path(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    let spec = NameSpec::new(NameShape::Path, NameRole::Use, position);
    name::parse_spec(parser, spec)
}

/// The index of the expression form that begins at the next tokens, if any. Only a form that
/// matches in full is chosen, so `cast` on its own is still a column name.
fn expression_form_at(parser: &Parser<'_>) -> Option<usize> {
    let syntax = parser.syntax();
    choose(
        parser,
        syntax,
        syntax
            .expression_forms()
            .iter()
            .map(|form| form.dispatch.as_slice()),
        Partial::Reject,
    )
}

/// Whether the next tokens begin one of the dialect's expression forms.
pub(super) fn at_expression_form(parser: &Parser<'_>) -> bool {
    expression_form_at(parser).is_some()
}

/// Parse the expression form that begins at the next tokens. Returns whether there was one.
pub(super) fn parse_expression_form(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    let Some(index) = expression_form_at(parser) else {
        return Ok(false);
    };
    let syntax = parser.syntax();
    let form = &syntax.expression_forms()[index].spec;
    parser.start(node_kind(syntax, &form.node));
    parse_rule(parser, syntax, &form.rule)?;
    parser.finish();
    Ok(true)
}

/// A table in `FROM` that a dialect declares a form for, if the next tokens begin one. Returns
/// whether one was parsed. Only a form that matches in full is chosen, so a table that merely
/// shares a first word with a form (a table named `unnest`) is still an ordinary name.
pub(super) fn parse_table_source(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    let syntax = parser.syntax();
    let sources = syntax.table_sources();
    let Some(index) = choose(
        parser,
        syntax,
        sources.iter().map(|source| source.dispatch.as_slice()),
        Partial::Reject,
    ) else {
        return Ok(false);
    };
    let source = &sources[index].spec;
    parser.start(node_kind(syntax, &source.node));
    parse_rule(parser, syntax, &source.rule)?;
    parser.finish();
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

/// The index of the candidate whose form begins at the next token. The longest form that matches
/// in full wins; failing that, with [`Partial::Choose`], the first whose first terminal matches.
fn choose<'k>(
    parser: &Parser<'_>,
    syntax: &Syntax,
    candidates: impl Iterator<Item = &'k [Vec<Terminal>]>,
    partial_rule: Partial,
) -> Option<usize> {
    let mut full: Option<(usize, usize)> = None;
    let mut partial: Option<usize> = None;
    for (index, keys) in candidates.enumerate() {
        for key in keys {
            let Some((first, rest)) = key.split_first() else {
                continue;
            };
            if !matches_terminal(parser, syntax, 0, first) {
                continue;
            }
            partial.get_or_insert(index);
            let matches = rest
                .iter()
                .enumerate()
                .all(|(offset, terminal)| matches_terminal(parser, syntax, offset + 1, terminal));
            if matches && full.is_none_or(|(_, len)| key.len() > len) {
                full = Some((index, key.len()));
            }
        }
    }
    let partial = if partial_rule == Partial::Choose {
        partial
    } else {
        None
    };
    full.map(|(index, _)| index).or(partial)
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
        token.kind() == TokenKind::Word && token.text.eq_ignore_ascii_case(word)
    })
}

fn at_symbol(parser: &Parser<'_>, offset: usize, symbol: &str) -> bool {
    clean_token(parser, offset).is_some_and(|token| is_symbol_token(token, symbol))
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
    token.kind() != TokenKind::Word && !is_quoted_or_literal(token) && token.text == symbol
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
        Rule::Name(_) => parser.peek().is_some_and(|token| parser.is_name(token)),
        Rule::Core(primitive) => parser.peek().is_some_and(|token| match primitive {
            Primitive::Expr => expr::at_expr_start(parser),
            // A type is a catalog spelling or a name a clause would not claim: `a PRIMARY KEY`
            // has no type, because `PRIMARY` is reserved.
            Primitive::DataType => name::at_catalog_type(parser) || parser.is_bare_alias(token),
            Primitive::Literal => is_literal(token),
            Primitive::Query => {
                token.kind() == TokenKind::LParen
                    || parser.at_keyword(Keyword::Select)
                    || parser.at_keyword(Keyword::With)
            }
            Primitive::TableReference => parser.is_name(token) || token.kind() == TokenKind::LParen,
        }),
        Rule::Extension(_) => false,
        Rule::Seq(rules) => {
            for (index, rule) in rules.iter().enumerate() {
                if starts(parser, syntax, rule) {
                    // `( name` is a column list but `( SELECT` is a query: when a punctuation
                    // symbol is followed by a required name, the token after it must be one too.
                    if matches!(rule, Rule::Symbol(_))
                        && let Some(Rule::List { item, .. }) = rules.get(index + 1)
                        && matches!(**item, Rule::Name(_))
                    {
                        return parser.nth(1).is_some_and(|token| parser.is_name(token));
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
            if at_symbol(parser, 0, symbol.text()) {
                parser.bump();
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
                match syntax.token_form_kind(name) {
                    Some(kind) => {
                        parser.start(kind);
                        parser.bump();
                        parser.finish();
                    }
                    // `at_token_form` matched, so the form exists; a bare token keeps the
                    // input lossless.
                    None => parser.bump(),
                }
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
            {
                parser.bump();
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
        self.parser.nth(offset).map(|token| token.text)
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
                let error = ParseError::word_without_kind(self.name.as_str(), token.span);
                Err(self.fail(error))
            }
            Some(_) => {
                self.parser.bump();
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

/// The first terminal of each alternative, for "one of `A`, `B`".
fn alternatives(rules: &[Rule]) -> Box<[Terminal]> {
    let mut terminals: Vec<Terminal> = rules
        .iter()
        .flat_map(|rule| rule.dispatch_keys())
        .filter_map(|key| key.into_iter().next())
        .collect();
    terminals.dedup();
    terminals.into_boxed_slice()
}

/// `ORDER BY` and `LIMIT` after a parenthesised query or a set operation that ends in one, such as
/// `(SELECT 1 UNION SELECT 2) ORDER BY 1`. They belong to the query, not to a `SELECT`. After a bare
/// `SELECT` the select has already taken them, so nothing is left here.
pub(super) fn parse_query_tail(parser: &mut Parser<'_>) {
    let syntax = parser.syntax();
    let slots = syntax.select_clauses();
    let mut last: Option<usize> = None;
    while let Some(index) = choose(
        parser,
        syntax,
        slots.iter().map(|slot| slot.dispatch.as_slice()),
        Partial::Reject,
    ) {
        let slot = &slots[index];
        let is_tail = matches!(slot.core(), Some(CoreClause::OrderBy | CoreClause::Limit));
        // A repeated or reordered clause is left for the statement to report.
        if !is_tail || last.is_some_and(|previous| previous >= index) {
            break;
        }
        last = Some(index);
        parser.guard(Recover::Clause, select::at_clause_boundary, |parser| {
            let Some(spec) = &slot.spec else {
                return Ok(());
            };
            parser.start(node_kind(syntax, &spec.node));
            parse_rule(parser, syntax, &spec.rule)?;
            parser.finish();
            Ok(())
        });
    }
}
