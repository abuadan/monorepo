use chronicle_language::{NameRules, QuotedName};
use chronicle_lexer::{
    IdentifierContent, IdentifierQuote, Shape, TextRange, TextSize, unquote_identifier,
};
use chronicle_parser::unicode::{DEFAULT_ESCAPE, UnicodeLiteral, unicode_escape_character};
use chronicle_parser::{AddedConstruct, Parse};
use chronicle_source::{FileId, Span};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use chronicle_views::{self as views, AstNode};

use crate::{
    ColumnDef, CreateTable, Ident, Loc, NotChecked, NotCheckedReason, ObjectName, Quote, Statement,
    StatementKind, TableBody, TableConstraint,
};

mod cursor;
mod expr;
mod query;
#[cfg(test)]
mod query_tests;

/// What lowering queries and expressions needs: how to read the dialect's nodes and names, and the
/// file locations point into.
struct Lowerer<'a> {
    dialect: &'a DialectNodes<'a>,
    file: FileId,
}

impl Lowerer<'_> {
    fn loc(&self, node: &SyntaxNode) -> Loc {
        loc_of(node, self.file)
    }

    fn loc_at(&self, range: TextRange) -> Loc {
        Loc(Span {
            file: self.file,
            range,
        })
    }

    fn not_checked(&self, reason: NotCheckedReason, node: &SyntaxNode) -> NotChecked {
        not_checked(reason, node, self.file)
    }
}

/// Lower every statement of `parse`, reading quoted names with the dialect's `name_rules`. Never
/// fails: a broken statement becomes
/// [`Statement::Error`] and the statements around it still lower.
///
/// A statement is broken when a parse error is attributed to it, when its subtree holds an error
/// node, or when a part it needs is missing. A parse error belongs to a statement when it starts
/// inside it, or after it with only whitespace and comments in between; an error with anything
/// else in between (a `;`, say) belongs to no statement and marks none as broken.
pub fn lower(parse: &Parse, name_rules: &NameRules, file: FileId) -> Vec<Statement> {
    let dialect = DialectNodes::of(parse, name_rules);
    let root = parse.syntax();
    let Some(root) = views::Root::cast(root) else {
        return Vec::new();
    };
    let nodes: Vec<views::Statement> = root.statements().collect();
    let mut broken = vec![false; nodes.len()];
    for error in parse.errors() {
        if let Some(owner) = error_owner(&root, &nodes, error.span().start())
            && let Some(slot) = broken.get_mut(owner)
        {
            *slot = true;
        }
    }
    let mut lowered = nodes.iter().zip(broken).map(|(statement, broken)| {
        let loc = loc_of(statement.syntax(), file);
        if broken || has_error_node(statement.syntax()) {
            return Statement::Error(loc);
        }
        lower_statement(statement, &dialect, file)
            .unwrap_or(Statement::Error(loc_of(statement.syntax(), file)))
    });
    let mut out = Vec::with_capacity(nodes.len());
    let mut stray: Option<TextRange> = None;
    let flush = |stray: &mut Option<TextRange>, out: &mut Vec<Statement>| {
        if let Some(range) = stray.take() {
            out.push(Statement::Error(Loc(Span { file, range })));
        }
    };
    for element in root.syntax().children_with_tokens() {
        match element {
            SyntaxElement::Node(node) if views::Statement::cast(node.clone()).is_some() => {
                flush(&mut stray, &mut out);
                out.extend(lowered.next());
            }
            SyntaxElement::Token(token)
                if matches!(
                    token.kind(),
                    SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
                ) => {}
            SyntaxElement::Token(token) if parse.is_separator(&token) => {
                flush(&mut stray, &mut out);
            }
            other => {
                let range = other.text_range();
                stray = Some(stray.map_or(range, |so_far| so_far.cover(range)));
            }
        }
    }
    flush(&mut stray, &mut out);
    out
}

/// The statement a parse error at `at` belongs to: the last one that starts at or before `at`,
/// provided `at` is inside it or only whitespace and comments lie between its end and `at`.
/// Anything else (a `;` or another token in between) means the error belongs to no statement.
fn error_owner(root: &views::Root, nodes: &[views::Statement], at: TextSize) -> Option<usize> {
    let index = nodes
        .iter()
        .rposition(|statement| statement.syntax().text_range().start() <= at)?;
    let end = nodes.get(index)?.syntax().text_range().end();
    if at < end {
        return Some(index);
    }
    let gap = TextRange::new(end, at);
    let only_trivia = root
        .syntax()
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|token| {
            token
                .text_range()
                .intersect(gap)
                .is_some_and(|r| !r.is_empty())
        })
        .all(|token| {
            matches!(
                token.kind(),
                SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
            )
        });
    only_trivia.then_some(index)
}

/// The node kinds a dialect adds to the grammar, with the names it declared for them (see
/// `chronicle_parser::added_constructs`).
struct DialectNodes<'p> {
    dialect: String,
    /// For reading the shape of a quoted name's token, with the dialect it was parsed with.
    parse: &'p Parse,
    /// For reading the text of a quoted name.
    names: NameRules,
    constructs: Vec<AddedConstruct>,
}

impl<'p> DialectNodes<'p> {
    fn of(parse: &'p Parse, name_rules: &NameRules) -> Self {
        Self {
            dialect: parse.dialect().to_string(),
            parse,
            names: name_rules.clone(),
            constructs: parse.added_constructs(),
        }
    }

    /// Why a node of `kind` is not checked, if the dialect added that kind.
    fn reason(&self, kind: SyntaxKind) -> Option<NotCheckedReason> {
        let added = self.constructs.iter().find(|added| added.kind == kind)?;
        Some(NotCheckedReason::DialectSyntax {
            dialect: self.dialect.clone(),
            construct: added.name.clone(),
            form: added.form,
        })
    }

    /// Why the outermost dialect-added node at or under `node` is not checked, if there is one.
    fn outermost_reason(&self, node: &SyntaxNode) -> Option<NotCheckedReason> {
        node.descendants().find_map(|n| self.reason(n.kind()))
    }
}

fn loc_of(node: &SyntaxNode, file: FileId) -> Loc {
    Loc(Span {
        file,
        range: node.text_range(),
    })
}

fn has_error_node(node: &SyntaxNode) -> bool {
    node.descendants().any(|n| n.kind() == SyntaxKind::Error)
}

/// `None` when the statement lacks a part it needs.
fn lower_statement(
    statement: &views::Statement,
    dialect: &DialectNodes<'_>,
    file: FileId,
) -> Option<Statement> {
    let not_checked = |reason: NotCheckedReason| {
        Some(Statement::NotChecked(not_checked(
            reason,
            statement.syntax(),
            file,
        )))
    };
    match statement {
        views::Statement::Create(create) => match create.kind()? {
            views::CreateKind::View => not_checked(NotCheckedReason::View),
            views::CreateKind::Table => {
                let name = lower_path(&create.path()?, dialect, file)?;
                let body = match create.query() {
                    None => TableBody::Columns,
                    Some(query) => TableBody::Query(Box::new(lower_query(&query, dialect, file))),
                };
                let columns = create
                    .columns()
                    .map(|column| lower_column(&column, dialect, file))
                    .collect::<Option<Vec<_>>>()?;
                let constraints = create
                    .constraints()
                    .map(|constraint| lower_table_constraint(&constraint, dialect, file))
                    .collect();
                Some(Statement::CreateTable(CreateTable {
                    name,
                    body,
                    columns,
                    constraints,
                    loc: loc_of(create.syntax(), file),
                }))
            }
        },
        views::Statement::Query(query) => Some(Statement::Query(Box::new(lower_query(
            query, dialect, file,
        )))),
        views::Statement::Insert(_) => not_checked(kind(StatementKind::Insert)),
        views::Statement::Update(_) => not_checked(kind(StatementKind::Update)),
        views::Statement::Delete(_) => not_checked(kind(StatementKind::Delete)),
        views::Statement::Merge(_) => not_checked(kind(StatementKind::Merge)),
        views::Statement::Alter(_) => not_checked(kind(StatementKind::Alter)),
        views::Statement::Drop(_) => not_checked(kind(StatementKind::Drop)),
        views::Statement::Other(_) => not_checked(
            dialect
                .reason(statement.syntax().kind())
                .unwrap_or(kind(StatementKind::Other)),
        ),
    }
}

fn lower_column(
    column: &views::ColumnDef,
    dialect: &DialectNodes<'_>,
    file: FileId,
) -> Option<ColumnDef> {
    let name = column.name()?;
    let name = lower_ident(name.text()?, name.syntax(), dialect, file);
    let data_type = column
        .data_type()
        .map(|data_type| data_type.syntax().text().to_string().trim().to_owned())
        .unwrap_or_default();
    let mut references = Vec::new();
    let mut not_checked = Vec::new();
    for constraint in column.constraints() {
        let parts = lower_constraint(&constraint, dialect, file)?;
        references.extend(parts.references);
        not_checked.extend(parts.not_checked);
    }
    // Anything in the definition that is not its name, type or a constraint is kept, not skipped.
    for node in column.syntax().children() {
        if !matches!(
            node.kind(),
            SyntaxKind::Name | SyntaxKind::DataType | SyntaxKind::Constraint
        ) {
            not_checked.push(other_part(&node, file));
        }
    }
    not_checked.sort_by_key(|part| part.loc.0.range.start());
    Some(ColumnDef {
        name,
        data_type,
        references,
        not_checked,
        loc: loc_of(column.syntax(), file),
    })
}

fn lower_table_constraint(
    constraint: &views::Constraint,
    dialect: &DialectNodes<'_>,
    file: FileId,
) -> TableConstraint {
    let loc = loc_of(constraint.syntax(), file);
    match lower_constraint(constraint, dialect, file) {
        Some(parts) => TableConstraint {
            references: parts.references,
            not_checked: parts.not_checked,
            loc,
        },
        // A reference target that cannot be read is kept as a part not checked.
        None => TableConstraint {
            references: Vec::new(),
            not_checked: vec![other_part(constraint.syntax(), file)],
            loc,
        },
    }
}

fn not_checked(reason: NotCheckedReason, node: &SyntaxNode, file: FileId) -> NotChecked {
    NotChecked {
        reason,
        tokens: significant_tokens(node).map(|t| written(&t)).collect(),
        loc: loc_of(node, file),
    }
}

fn other_part(node: &SyntaxNode, file: FileId) -> NotChecked {
    not_checked(NotCheckedReason::Other, node, file)
}

/// The tokens of `node` in source order, whitespace and comments left out.
fn significant_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|token| !cursor::is_trivia(token.kind()))
}

/// The text of `token`, with a keyword in upper case: its case says nothing.
fn written(token: &SyntaxToken) -> String {
    match token.kind() {
        SyntaxKind::Keyword => token.text().to_ascii_uppercase(),
        _ => token.text().to_owned(),
    }
}

/// What a constraint refers to and what is not analysed in it.
struct ConstraintParts {
    references: Vec<ObjectName>,
    not_checked: Vec<NotChecked>,
}

/// Lower one constraint of a column list. The tables it names go to `references` (a `REFERENCES`
/// target is the constraint's own path); a `DEFAULT` or `CHECK` expression is kept as
/// [`NotCheckedReason::ColumnExpression`] at the expression's exact span; names, types and the
/// plain constraints (`PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `NULL`) have nothing to check until M23.
/// A constraint of any other shape is kept whole as [`NotCheckedReason::Other`]. `None` when a
/// reference target cannot be read.
fn lower_constraint(
    constraint: &views::Constraint,
    dialect: &DialectNodes<'_>,
    file: FileId,
) -> Option<ConstraintParts> {
    let node = constraint.syntax();
    let references = node
        .children()
        .filter_map(views::Path::cast)
        .map(|path| lower_path(&path, dialect, file))
        .collect::<Option<Vec<_>>>()?;
    let significant: Vec<SyntaxElement> = node
        .children_with_tokens()
        .filter(|element| {
            !matches!(
                element.kind(),
                SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
            )
        })
        .collect();
    let word = |element: &SyntaxElement| match element {
        SyntaxElement::Token(token) if token.kind() == SyntaxKind::Keyword => {
            Some(token.text().to_ascii_uppercase())
        }
        _ => None,
    };
    // `CONSTRAINT name` may come first; what follows says which constraint it is.
    let body_at = match significant.first().and_then(word).as_deref() {
        Some("CONSTRAINT") => 2,
        _ => 0,
    };
    let Some(first) = significant.get(body_at) else {
        return Some(ConstraintParts {
            references,
            not_checked: vec![other_part(node, file)],
        });
    };
    // The expression that `elements` make up; none is a shape this does not expect.
    let expression = |elements: &[SyntaxElement]| match (elements.first(), elements.last()) {
        (Some(first), Some(last)) => NotChecked {
            reason: NotCheckedReason::ColumnExpression,
            tokens: elements
                .iter()
                .flat_map(|element| match element {
                    SyntaxElement::Node(node) => {
                        significant_tokens(node).map(|t| written(&t)).collect()
                    }
                    SyntaxElement::Token(token) => vec![written(token)],
                })
                .collect(),
            loc: Loc(Span {
                file,
                range: first.text_range().cover(last.text_range()),
            }),
        },
        _ => other_part(node, file),
    };
    let rest = significant.get(body_at + 1..).unwrap_or_default();
    let not_checked = match word(first).as_deref() {
        Some("DEFAULT") => vec![expression(rest)],
        Some("CHECK") => {
            let inner = match (rest.first(), rest.last()) {
                (Some(open), Some(close))
                    if rest.len() >= 3
                        && open.kind() == SyntaxKind::LParen
                        && close.kind() == SyntaxKind::RParen =>
                {
                    rest.get(1..rest.len() - 1)
                }
                _ => None,
            };
            vec![expression(inner.unwrap_or_default())]
        }
        Some("PRIMARY" | "UNIQUE" | "NOT" | "NULL" | "REFERENCES" | "FOREIGN") => Vec::new(),
        _ => vec![other_part(node, file)],
    };
    Some(ConstraintParts {
        references,
        not_checked,
    })
}

fn kind(kind: StatementKind) -> NotCheckedReason {
    NotCheckedReason::StatementKind(kind)
}

fn lower_query(query: &views::Query, dialect: &DialectNodes<'_>, file: FileId) -> crate::Query {
    let node = query.syntax();
    Lowerer { dialect, file }.query(node, loc_of(node, file))
}

/// The range of a subquery including its parentheses. A bare query node sits between `(` and `)`
/// siblings (as in `EXISTS (SELECT ...)`); a parenthesised one already contains them.
fn with_parentheses(node: &SyntaxNode) -> TextRange {
    let range = node.text_range();
    if node.kind() != SyntaxKind::Query {
        return range;
    }
    let is_trivia = |element: &SyntaxElement| {
        matches!(
            element.kind(),
            SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
        )
    };
    let mut before = node.prev_sibling_or_token();
    while before.as_ref().is_some_and(is_trivia) {
        before = before.and_then(|e| e.prev_sibling_or_token());
    }
    let mut after = node.next_sibling_or_token();
    while after.as_ref().is_some_and(is_trivia) {
        after = after.and_then(|e| e.next_sibling_or_token());
    }
    match (before, after) {
        (Some(open), Some(close))
            if open.kind() == SyntaxKind::LParen && close.kind() == SyntaxKind::RParen =>
        {
            TextRange::new(open.text_range().start(), close.text_range().end())
        }
        _ => range,
    }
}

fn lower_path(path: &views::Path, dialect: &DialectNodes<'_>, file: FileId) -> Option<ObjectName> {
    let segments: Vec<views::NameRef> = path.segments().collect();
    let names: Vec<(String, SyntaxNode)> = if segments.is_empty() {
        path.defined_segments()
            .map(|name| Some((name.text()?, name.syntax().clone())))
            .collect::<Option<Vec<_>>>()?
    } else {
        segments
            .iter()
            .map(|name| Some((name.text()?, name.syntax().clone())))
            .collect::<Option<Vec<_>>>()?
    };
    let parts: Vec<Ident> = names
        .into_iter()
        .flat_map(|(text, node)| lower_name_part(text, &node, dialect, file))
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(ObjectName {
        parts,
        written: written_text(path.syntax()),
        loc: loc_of(path.syntax(), file),
    })
}

/// The tokens of `node` in source order, whitespace and comments left out.
fn written_text(node: &SyntaxNode) -> String {
    significant_tokens(node)
        .map(|token| token.text().to_owned())
        .collect()
}

/// One written name part: a single [`Ident`], or several when the dialect reads the text inside
/// its quote as a dotted path (every part has the whole token's location).
fn lower_name_part(
    text: String,
    node: &SyntaxNode,
    dialect: &DialectNodes<'_>,
    file: FileId,
) -> Vec<Ident> {
    let loc = loc_of(node, file);
    match unquoted(&text, node, dialect) {
        Some((quote, value)) => match dialect.names.quoted_name(quote) {
            QuotedName::OnePart => vec![Ident {
                value,
                quote: Quote::Delimited(quote),
                loc,
            }],
            QuotedName::Path => value
                .split('.')
                .map(|segment| Ident {
                    value: segment.to_owned(),
                    quote: Quote::Delimited(quote),
                    loc: loc.clone(),
                })
                .collect(),
        },
        None => vec![Ident {
            value: text,
            quote: Quote::Unquoted,
            loc,
        }],
    }
}

/// A name that is always one part (a column's): a quoted name keeps its quote, anything else is
/// unquoted.
fn lower_ident(text: String, node: &SyntaxNode, dialect: &DialectNodes<'_>, file: FileId) -> Ident {
    let loc = loc_of(node, file);
    match unquoted(&text, node, dialect) {
        Some((quote, value)) => Ident {
            value,
            quote: Quote::Delimited(quote),
            loc,
        },
        None => Ident {
            value: text,
            quote: Quote::Unquoted,
            loc,
        },
    }
}

/// The value of the quoted name `text`, written in the name node `node`, and its quote. A
/// prefixed name (`U&".."` in `ansi`) is read by the content its prefix declared: a name with
/// Unicode escapes is decoded with the escape character its `UESCAPE` clause names, or `\`, and
/// a plain-text one is what is between its quotes. `None` for an unquoted name, and for a name
/// whose escapes the parser reported invalid (not reached today: a statement with a parse error
/// lowers to `Statement::Error`).
fn unquoted(
    text: &str,
    node: &SyntaxNode,
    dialect: &DialectNodes<'_>,
) -> Option<(IdentifierQuote, String)> {
    if let Some(name) = unquote_identifier(text) {
        return Some((name.quote, name.value.into_owned()));
    }
    // The prefix and its content are read from the token's shape, never from its text.
    let token = node
        .children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| token.kind() == SyntaxKind::QuotedIdentifier)?;
    let shape = dialect.parse.shape(&token)?;
    if let Shape::QuotedIdentifier(name) = shape
        && name.content() == IdentifierContent::Text
    {
        let prefix_len = name.prefix(token.text()).map_or(0, str::len);
        let name = unquote_identifier(&token.text()[prefix_len..])?;
        return Some((name.quote, name.value.into_owned()));
    }
    let unicode = UnicodeLiteral::identifier(token.text(), shape)?;
    let escape = match node
        .children()
        .find(|child| child.kind() == SyntaxKind::UescapeClause)
    {
        Some(clause) => {
            let value = clause
                .children_with_tokens()
                .filter_map(SyntaxElement::into_token)
                .find(|token| token.kind() == SyntaxKind::String)?;
            unicode_escape_character(value.text()).ok()?
        }
        None => DEFAULT_ESCAPE,
    };
    let value = unicode.decode(escape).ok()?;
    Some((IdentifierQuote::DoubleQuote, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Query, QueryBody, Select, TableRef, TableSource};
    use chronicle_lexer::IdentifierQuote;
    use chronicle_parser::{Syntax, SyntaxBuilder, ansi};

    /// The parts lowering reads, built from the parser's ANSI parts (`chronicle-ast` sits below
    /// `chronicle-authoring`, which assembles dialects): a syntax and its name rules.
    struct TestDialect {
        syntax: Syntax,
        name_rules: NameRules,
    }

    impl TestDialect {
        fn ansi() -> Self {
            Self {
                syntax: ansi::syntax(),
                name_rules: ansi::name_rules(),
            }
        }

        /// ANSI's words, names and grammar, with `lexical` and the test's differences.
        fn builder(name: &str, lexical: chronicle_lexer::LexicalConfig) -> TestDialectBuilder {
            TestDialectBuilder {
                quotes: lexical.identifier_quotes.clone(),
                name_rules: NameRules::builder().extends(&ansi::name_rules()),
                words: chronicle_language::Words::builder().extends(&ansi::words()),
                syntax: Syntax::builder(chronicle_language::DialectLabel::new(name), lexical)
                    .extends(&ansi::syntax()),
            }
        }

        fn lexical(&self) -> &chronicle_lexer::LexicalConfig {
            self.syntax.lexical()
        }

        fn name_rules(&self) -> &NameRules {
            &self.name_rules
        }
    }

    struct TestDialectBuilder {
        quotes: Vec<IdentifierQuote>,
        name_rules: chronicle_language::NameRulesBuilder,
        words: chronicle_language::WordsBuilder,
        syntax: SyntaxBuilder,
    }

    impl TestDialectBuilder {
        /// ANSI is always the base here.
        fn extends(self, _ansi: TestDialect) -> Self {
            self
        }

        fn quoted_path(mut self, quote: IdentifierQuote) -> Self {
            self.name_rules = self.name_rules.quoted_path(quote);
            self
        }

        fn reserve(mut self, words: impl IntoIterator<Item = chronicle_language::Word>) -> Self {
            self.words = self.words.reserve(words);
            self
        }

        fn token_form(
            mut self,
            name: chronicle_language::Name,
            prefix: chronicle_lexer::Symbol,
        ) -> Self {
            self.syntax = self.syntax.token_form(name, prefix);
            self
        }

        fn table_source(mut self, source: chronicle_parser::spec::SourceSpec) -> Self {
            self.syntax = self.syntax.table_source(source);
            self
        }

        fn select_clause(mut self, clause: chronicle_parser::spec::ClauseSpec) -> Self {
            self.syntax = self.syntax.select_clause(clause);
            self
        }

        fn build(self) -> Result<TestDialect, chronicle_parser::SyntaxError> {
            let words = self.words.build().expect("a test's words are valid");
            Ok(TestDialect {
                syntax: self.syntax.build(words, ansi::type_spellings())?,
                name_rules: self
                    .name_rules
                    .identifier_quotes(self.quotes)
                    .build()
                    .expect("a test's name rules are valid"),
            })
        }
    }

    fn parse(source: &str, dialect: &TestDialect) -> Parse {
        chronicle_parser::parse(source, &dialect.syntax)
    }

    fn lowered(sql: &str) -> Vec<Statement> {
        lower(
            &parse(sql, &TestDialect::ansi()),
            TestDialect::ansi().name_rules(),
            FileId(0),
        )
    }

    fn not_checked_reasons(sql: &str) -> Vec<NotCheckedReason> {
        lowered(sql)
            .into_iter()
            .filter_map(|statement| match statement {
                Statement::NotChecked(n) => Some(n.reason),
                _ => None,
            })
            .collect()
    }

    fn only_query(sql: &str) -> Query {
        match lowered(sql).as_slice() {
            [Statement::Query(q)] => (**q).clone(),
            other => panic!("expected one query, got {other:?}"),
        }
    }

    fn only_select(query: &Query) -> &Select {
        match &query.body {
            QueryBody::Select(select) => select,
            other => panic!("not a select: {other:?}"),
        }
    }

    /// Every table a query's `FROM` reads, joined ones included, in order.
    fn tables(query: &Query) -> Vec<&TableRef> {
        only_select(query)
            .from
            .iter()
            .flat_map(|item| {
                std::iter::once(&item.table).chain(item.joins.iter().map(|join| &join.table))
            })
            .collect()
    }

    fn table_name(table: &TableRef) -> &ObjectName {
        match &table.source {
            TableSource::Name(name) => name,
            other => panic!("not a table: {other:?}"),
        }
    }

    fn first_table(query: &Query) -> &ObjectName {
        table_name(tables(query)[0])
    }

    #[test]
    fn a_unicode_name_lowers_to_its_decoded_value_with_its_quote() {
        // SQL:2023 5.2 SR14–23: `\\` is the escape unless `UESCAPE` names another.
        for sql in [
            r#"SELECT a FROM U&"d\0061t\+000061""#,
            r#"SELECT a FROM u&"d!0061t!+000061" UESCAPE '!'"#,
        ] {
            let query = only_query(sql);
            let name = first_table(&query);
            assert_eq!(name.parts.len(), 1, "{sql}");
            assert_eq!(name.parts[0].value, "data", "{sql}");
            assert_eq!(
                name.parts[0].quote,
                Quote::Delimited(IdentifierQuote::DoubleQuote),
                "{sql}"
            );
        }
        let create = only_create(r#"CREATE TABLE t (U&"c\0031" int)"#);
        assert_eq!(create.columns[0].name.value, "c1");
    }

    /// `ansi`'s lexing with Unicode escapes spelled `UE` and `U&` declared as plain text, for
    /// quoted names.
    fn ansi_with_unicode_spelled_ue() -> TestDialect {
        use chronicle_lexer::{IdentifierContent, IdentifierPrefix, LexicalConfig};
        let lexical = LexicalConfig {
            identifier_prefixes: vec![
                IdentifierPrefix::new("UE", IdentifierContent::UnicodeEscapes).unwrap(),
                IdentifierPrefix::new("U&", IdentifierContent::Text).unwrap(),
            ],
            ..TestDialect::ansi().lexical().clone()
        };
        TestDialect::builder("unicode-ue", lexical)
            .extends(TestDialect::ansi())
            .build()
            .unwrap()
    }

    #[test]
    fn a_prefixed_name_lowers_by_the_content_its_prefix_declares_never_by_its_spelling() {
        let dialect = ansi_with_unicode_spelled_ue();
        for (sql, value) in [
            (r#"SELECT a FROM UE"d\0061t""#, "dat"),
            // `U&` is plain text here: the name is what is between the quotes.
            (r#"SELECT a FROM U&"x""#, "x"),
            (r#"SELECT a FROM U&"d\0061""#, r"d\0061"),
        ] {
            let statements = lower(&parse(sql, &dialect), dialect.name_rules(), FileId(0));
            let [Statement::Query(query)] = statements.as_slice() else {
                panic!("{sql}: {statements:?}");
            };
            let name = first_table(query);
            assert_eq!(name.parts.len(), 1, "{sql}");
            assert_eq!(name.parts[0].value, value, "{sql}");
            assert_eq!(
                name.parts[0].quote,
                Quote::Delimited(IdentifierQuote::DoubleQuote),
                "{sql}"
            );
        }
    }

    #[test]
    fn a_unicode_name_with_a_bad_escape_is_never_decoded() {
        // The parser reports the escape, so the statement lowers to an error, with no name.
        assert!(matches!(
            lowered(r#"SELECT a FROM U&"\00ZZ""#).as_slice(),
            [Statement::Error(_)]
        ));
    }

    fn from_values(sql: &str) -> Vec<String> {
        tables(&only_query(sql))
            .into_iter()
            .map(|table| dotted(table_name(table)))
            .collect()
    }

    #[test]
    fn ident_locs_cover_only_the_name() {
        let sql = "SELECT * FROM  /*c*/ t  /*d*/";
        let query = only_query(sql);
        let part = &first_table(&query).parts[0];
        let range = part.loc.0.range;
        assert_eq!(
            &sql[usize::from(range.start())..usize::from(range.end())],
            "t"
        );
    }

    #[test]
    fn the_same_query_lowered_from_differently_spaced_source_is_equal() {
        assert_eq!(lowered("SELECT * FROM t"), lowered("select  *\n from   t"));
    }

    #[test]
    fn a_statement_with_a_syntax_error_lowers_to_error_and_the_next_still_lowers() {
        let out = lowered("SELECT FROM; SELECT * FROM t");
        assert!(
            matches!(out.as_slice(), [Statement::Error(_), Statement::Query(_)]),
            "{out:?}"
        );
        let Statement::Query(q) = &out[1] else {
            unreachable!()
        };
        assert_eq!(first_table(q).parts[0].value, "t");
    }

    #[test]
    fn create_table_lowers_its_name_with_quotes_removed() {
        let out = lowered(r#"CREATE TABLE "Orders" (id int)"#);
        let [Statement::CreateTable(CreateTable { name, .. })] = out.as_slice() else {
            panic!("{out:?}");
        };
        assert_eq!(name.parts.len(), 1);
        assert_eq!(name.parts[0].value, "Orders");
        assert_eq!(
            name.parts[0].quote,
            Quote::Delimited(IdentifierQuote::DoubleQuote)
        );
    }

    fn bigquery_like() -> TestDialect {
        TestDialect::builder(
            "bq",
            chronicle_lexer::LexicalConfig {
                identifier_quotes: vec![IdentifierQuote::Backtick],
                ..TestDialect::ansi().lexical().clone()
            },
        )
        .quoted_path(IdentifierQuote::Backtick)
        .build()
        .unwrap()
    }

    #[test]
    fn a_dialect_reads_quoted_text_as_a_path_and_each_spelling_has_equal_parts() {
        let dialect = bigquery_like();
        let spellings = [
            "`my-project.analytics.orders`",
            "`my-project`.analytics.orders",
            "`my-project`.`analytics`.orders",
        ];
        for sql in spellings {
            let source = format!("SELECT * FROM {sql}");
            let statements = lower(&parse(&source, &dialect), dialect.name_rules(), FileId(0));
            let [Statement::Query(query)] = statements.as_slice() else {
                panic!("{source}: {statements:?}");
            };
            let name = first_table(query);
            let values: Vec<&str> = name.parts.iter().map(|p| p.value.as_str()).collect();
            assert_eq!(values, ["my-project", "analytics", "orders"], "{sql}");
            assert_eq!(name.written, sql);
        }
    }

    #[test]
    fn a_path_quote_keeps_empty_segments_as_empty_parts() {
        let dialect = bigquery_like();
        let statements = lower(
            &parse("SELECT * FROM `a..b`", &dialect),
            dialect.name_rules(),
            FileId(0),
        );
        let [Statement::Query(query)] = statements.as_slice() else {
            panic!("{statements:?}");
        };
        let values: Vec<&str> = first_table(query)
            .parts
            .iter()
            .map(|p| p.value.as_str())
            .collect();
        assert_eq!(values, ["a", "", "b"]);
    }

    #[test]
    fn ansi_reads_a_quoted_name_with_a_dot_as_one_part() {
        let q = only_query("SELECT * FROM \"a.b\"");
        let name = first_table(&q);
        assert_eq!(name.parts.len(), 1);
        assert_eq!(name.parts[0].value, "a.b");
        assert_eq!(
            name.parts[0].quote,
            Quote::Delimited(IdentifierQuote::DoubleQuote)
        );
        assert_eq!(name.written, "\"a.b\"");
    }

    #[test]
    fn spellings_of_the_same_path_are_equal() {
        let dialect = bigquery_like();
        let name = |sql: &str| {
            let source = format!("SELECT * FROM {sql}");
            let statements = lower(&parse(&source, &dialect), dialect.name_rules(), FileId(0));
            let [Statement::Query(query)] = statements.as_slice() else {
                panic!("{source}: {statements:?}");
            };
            first_table(query).clone()
        };
        assert_eq!(name("`a.b`"), name("`a`.`b`"));
        assert_eq!(hash_of(&name("`a.b`")), hash_of(&name("`a`.`b`")));
    }

    #[test]
    fn a_quoted_dot_is_not_a_path_where_the_dialect_says_so() {
        let one = first_table(&only_query("SELECT * FROM \"a.b\"")).clone();
        let two = first_table(&only_query("SELECT * FROM \"a\".\"b\"")).clone();
        assert_ne!(one, two);
    }

    fn hash_of(name: &ObjectName) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        name.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn written_leaves_out_whitespace_and_comments() {
        let q = only_query("SELECT * FROM s /*c*/ . t");
        assert_eq!(first_table(&q).written, "s.t");
    }

    #[test]
    fn unquoted_names_keep_their_spelling() {
        let q = only_query("SELECT * FROM ORDERS");
        let part = &first_table(&q).parts[0];
        assert_eq!(part.value, "ORDERS");
        assert_eq!(part.quote, Quote::Unquoted);
    }

    #[test]
    fn joined_tables_are_all_in_from() {
        assert_eq!(
            from_values("SELECT * FROM a JOIN b ON a.x = b.x"),
            ["a", "b"]
        );
    }

    #[test]
    fn qualified_names_keep_every_part() {
        assert_eq!(from_values("SELECT * FROM s.t"), ["s.t"]);
    }

    #[test]
    fn insert_lowers_to_not_checked() {
        assert_eq!(
            not_checked_reasons("INSERT INTO t VALUES (1)"),
            [NotCheckedReason::StatementKind(StatementKind::Insert)]
        );
    }

    #[test]
    fn create_view_lowers_to_not_checked() {
        for sql in [
            "CREATE VIEW v AS SELECT 1",
            "CREATE OR REPLACE TEMP VIEW s.v (a) AS SELECT 1",
        ] {
            assert_eq!(not_checked_reasons(sql), [NotCheckedReason::View], "{sql}");
        }
    }

    #[test]
    fn create_table_variants_lower_to_create_table() {
        for sql in [
            "CREATE TEMP TABLE t (id int)",
            "CREATE TABLE IF NOT EXISTS s.t (id int)",
            "CREATE OR REPLACE TABLE t AS SELECT 1",
        ] {
            let out = lowered(sql);
            assert!(
                matches!(out.as_slice(), [Statement::CreateTable(_)]),
                "{sql}: {out:?}"
            );
        }
    }

    fn only_create(sql: &str) -> CreateTable {
        match lowered(sql).as_slice() {
            [Statement::CreateTable(c)] => c.clone(),
            other => panic!("expected one create table, got {other:?}"),
        }
    }

    #[test]
    fn ctas_keeps_its_query() {
        let create = only_create("CREATE TABLE t AS SELECT * FROM a JOIN b ON a.x = b.x");
        let TableBody::Query(query) = create.body else {
            panic!("{:?}", create.body);
        };
        let from: Vec<String> = tables(&query)
            .into_iter()
            .map(|table| dotted(table_name(table)))
            .collect();
        assert_eq!(from, ["a", "b"]);
    }

    #[test]
    fn plain_create_table_has_columns_body() {
        let create = only_create("CREATE TABLE t (id int)");
        assert_eq!(create.body, TableBody::Columns);
    }

    #[test]
    fn ctas_keeps_a_set_operation_and_a_with_clause() {
        for sql in [
            "SELECT * FROM a UNION SELECT * FROM b",
            "WITH c AS (SELECT 1) SELECT * FROM c",
        ] {
            let create = only_create(&format!("CREATE TABLE t AS {sql}"));
            assert_eq!(
                create.body,
                TableBody::Query(Box::new(only_query(sql))),
                "{sql}"
            );
        }
    }

    #[test]
    fn an_error_after_whitespace_belongs_to_the_statement_before_it() {
        for sql in [
            "SELECT * FROM nope, LATERAL (SELECT 1) x",
            "SELECT * FROM t1 x y z",
        ] {
            // The statement is the error; the text the parser could not place is kept after it.
            let out = lowered(sql);
            assert!(
                matches!(out.as_slice(), [Statement::Error(_), Statement::Error(_)]),
                "{sql}: {out:?}"
            );
        }
    }

    #[test]
    fn ctas_with_a_parse_error_is_an_error_statement() {
        let out = lowered("CREATE TABLE t AS SELECT FROM");
        assert!(matches!(out.as_slice(), [Statement::Error(_)]), "{out:?}");
    }

    #[test]
    fn a_bracketed_select_lowers_like_the_bare_one() {
        let bare = only_query("SELECT * FROM t");
        assert_eq!(only_query("(SELECT * FROM t)"), bare);
        assert_eq!(only_query("((SELECT * FROM t))"), bare);
        let create = only_create("CREATE TABLE r AS (SELECT * FROM t)");
        assert_eq!(create.body, TableBody::Query(Box::new(bare.clone())));
        let create = only_create("CREATE TABLE r AS ((SELECT * FROM t))");
        assert_eq!(create.body, TableBody::Query(Box::new(bare)));
    }

    #[test]
    fn an_error_in_a_statement_that_never_began_does_not_hide_the_one_before() {
        let out = lowered("CREATE TABLE a (i int); SELECT * FROM zz; FROM t");
        assert!(
            matches!(
                out.first().zip(out.get(1)),
                Some((Statement::CreateTable(_), Statement::Query(_)))
            ),
            "{out:?}"
        );
    }

    fn text<'a>(sql: &'a str, loc: &Loc) -> &'a str {
        &sql[usize::from(loc.0.range.start())..usize::from(loc.0.range.end())]
    }

    #[test]
    fn every_table_of_from_is_kept_a_subquery_with_its_brackets() {
        let sql = "SELECT * FROM a, (SELECT 1) s, b JOIN (SELECT 2) j ON true";
        let query = only_query(sql);
        let sources: Vec<&str> = tables(&query)
            .into_iter()
            .map(|table| match &table.source {
                TableSource::Name(name) => text(sql, &name.loc),
                TableSource::Subquery(query) => text(sql, &query.loc),
                TableSource::NotChecked(part) => panic!("{part:?}"),
            })
            .collect();
        assert_eq!(sources, ["a", "(SELECT 1)", "b", "(SELECT 2)"]);
    }

    #[test]
    fn stray_text_between_statements_is_an_error_and_the_next_statement_is_checked() {
        let sql = "SELECT 1; ) SELECT 2";
        let out = lowered(sql);
        let [
            Statement::Query(_),
            Statement::Error(stray),
            Statement::Query(_),
        ] = out.as_slice()
        else {
            panic!("{out:?}");
        };
        assert_eq!(text(sql, stray).trim_end(), ")");
    }

    #[test]
    fn stray_text_at_either_end_is_kept() {
        let out = lowered(") SELECT 1");
        assert!(
            matches!(out.as_slice(), [Statement::Error(_), Statement::Query(_)]),
            "{out:?}"
        );
        let sql = "SELECT 1; )";
        let out = lowered(sql);
        let [Statement::Query(_), Statement::Error(stray)] = out.as_slice() else {
            panic!("{out:?}");
        };
        assert_eq!(text(sql, stray), ")");
    }

    #[test]
    fn a_batch_separator_is_no_statement() {
        let mut builder = TestDialect::builder("batches", TestDialect::ansi().lexical().clone());
        builder.syntax = builder
            .syntax
            .separator(chronicle_parser::spec::Separator::BatchLine(
                chronicle_language::Word::other("GO"),
            ));
        let dialect = builder.build().unwrap();
        let parsed = parse("SELECT 1\nGO\nSELECT 2\nGO", &dialect);
        assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
        let out = lower(&parsed, dialect.name_rules(), FileId(0));
        assert!(
            matches!(out.as_slice(), [Statement::Query(_), Statement::Query(_)]),
            "{out:?}"
        );
    }

    #[test]
    fn stray_text_in_a_row_is_one_error_statement() {
        let sql = "SELECT 1; ) ) SELECT 2";
        let out = lowered(sql);
        let [
            Statement::Query(_),
            Statement::Error(stray),
            Statement::Query(_),
        ] = out.as_slice()
        else {
            panic!("{out:?}");
        };
        assert_eq!(text(sql, stray).trim_end(), ") )");
    }

    #[test]
    fn a_bracketed_query_is_reported_with_its_brackets() {
        for sql in [
            "(SELECT a FROM t UNION SELECT a FROM u)",
            "((SELECT 1 UNION SELECT 2))",
            "(WITH c AS (SELECT 1) SELECT * FROM c)",
        ] {
            assert_eq!(text(sql, &only_query(sql).loc), sql);
            let create_sql = format!("CREATE TABLE r AS {sql}");
            let TableBody::Query(query) = only_create(&create_sql).body else {
                panic!("{create_sql}");
            };
            assert_eq!(text(&create_sql, &query.loc), sql);
        }
    }

    /// A snowflake-shaped dialect: `QUALIFY` after `HAVING` and `@stage` as a table source.
    /// (Snowflake itself lives in `chronicle-dialects`, which this crate cannot depend on.)
    fn snowflake_like() -> TestDialect {
        use chronicle_parser::operator_form::{Symbol, Word};
        use chronicle_parser::spec::{
            self, Anchor, ClauseSpec, CoreClause, NodeRef, Role, SourceSpec,
        };
        use chronicle_parser::{name, node_name};
        let lexing = chronicle_lexer::LexicalConfig {
            word_prefixes: vec![Symbol::At],
            ..TestDialect::ansi().lexical().clone()
        };
        TestDialect::builder("snowflake", lexing)
            .extends(TestDialect::ansi())
            .reserve([Word::other("QUALIFY")])
            .token_form(name!("stage"), Symbol::At)
            .table_source(SourceSpec::new(
                name!("stage_reference"),
                NodeRef::Private(node_name!("StageReference")),
                spec::token(name!("stage")),
            ))
            .select_clause(ClauseSpec::new(
                name!("qualify"),
                Anchor::After(CoreClause::Having.into()),
                NodeRef::Role(Role::WindowFilter),
                spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
            ))
            .build()
            .expect("the test dialect is valid")
    }

    fn lowered_in(sql: &str, dialect: &TestDialect) -> Vec<Statement> {
        lower(&parse(sql, dialect), dialect.name_rules(), FileId(0))
    }

    fn dialect_syntax(sql: &str, dialect: &TestDialect) -> Vec<(String, String, String)> {
        let mut found = Vec::new();
        for statement in lowered_in(sql, dialect) {
            let Statement::Query(query) = statement else {
                continue;
            };
            let parts = tables(&query)
                .into_iter()
                .filter_map(|table| match &table.source {
                    TableSource::NotChecked(part) => Some(part),
                    TableSource::Name(_) | TableSource::Subquery(_) => None,
                });
            for n in parts.chain(&only_select(&query).not_checked) {
                if let NotCheckedReason::DialectSyntax {
                    dialect, construct, ..
                } = &n.reason
                {
                    found.push((
                        dialect.clone(),
                        construct.clone(),
                        text(sql, &n.loc).to_owned(),
                    ));
                }
            }
        }
        found
    }

    #[test]
    fn a_dialect_clause_is_kept_as_not_checked() {
        let sql = "SELECT * FROM t QUALIFY row_number() OVER (ORDER BY x) = 1";
        assert_eq!(
            dialect_syntax(sql, &snowflake_like()),
            [(
                "snowflake".to_owned(),
                "qualify".to_owned(),
                "QUALIFY row_number() OVER (ORDER BY x) = 1".to_owned()
            )]
        );
    }

    /// A part that is not analysed is still written one way (D24): what it says counts, its layout
    /// and the case of its keywords do not.
    #[test]
    fn parts_not_checked_are_equal_only_when_they_are_written_the_same_way() {
        let dialect = snowflake_like();
        for (one, other) in [
            ("SELECT * FROM @alpha", "SELECT * FROM @beta"),
            (
                "SELECT * FROM t QUALIFY x = 1",
                "SELECT * FROM t QUALIFY y = 2",
            ),
            ("DELETE FROM a", "DELETE FROM b"),
            ("DELETE FROM a b", "DELETE FROM ab"),
            ("CREATE VIEW v AS SELECT 1", "CREATE VIEW w AS SELECT 1"),
            (
                "CREATE TABLE t (a int DEFAULT 1)",
                "CREATE TABLE t (a int DEFAULT 2)",
            ),
            (
                "CREATE TABLE t (a int, CHECK (a > 1))",
                "CREATE TABLE t (a int, CHECK (a > 2))",
            ),
        ] {
            assert_ne!(
                lowered_in(one, &dialect),
                lowered_in(other, &dialect),
                "{one} / {other}"
            );
        }
        for (one, other) in [
            (
                "SELECT * FROM t QUALIFY x = 1",
                "SELECT * FROM t  qualify /* c */ x=1",
            ),
            ("DELETE FROM a", "delete\nfrom a"),
        ] {
            assert_eq!(
                lowered_in(one, &dialect),
                lowered_in(other, &dialect),
                "{one} / {other}"
            );
        }
        let both: std::collections::HashSet<Vec<Statement>> = [
            "SELECT * FROM @alpha",
            "SELECT * FROM @beta",
            "SELECT *  FROM @alpha",
        ]
        .into_iter()
        .map(|sql| lowered_in(sql, &dialect))
        .collect();
        assert_eq!(both.len(), 2);
    }

    #[test]
    fn a_dialect_table_source_is_named() {
        let sql = "SELECT * FROM @mystage";
        assert_eq!(
            dialect_syntax(sql, &snowflake_like()),
            [(
                "snowflake".to_owned(),
                "stage_reference".to_owned(),
                "@mystage".to_owned()
            )]
        );
    }

    #[test]
    fn ansi_sql_reports_no_dialect_syntax() {
        let sql = "SELECT a FROM t JOIN u ON t.x = u.x WHERE a > 1 GROUP BY a HAVING a > 0 \
                   ORDER BY a LIMIT 1";
        assert!(dialect_syntax(sql, &TestDialect::ansi()).is_empty());
        assert!(dialect_syntax(sql, &snowflake_like()).is_empty());
    }

    fn dotted(name: &ObjectName) -> String {
        name.parts
            .iter()
            .map(|p| p.value.as_str())
            .collect::<Vec<_>>()
            .join(".")
    }

    #[test]
    fn references_in_a_column_list_are_kept() {
        let create = only_create(
            "CREATE TABLE o (id int, c int REFERENCES cu(id) NOT NULL, d int, \
             PRIMARY KEY (id), FOREIGN KEY (d) REFERENCES s.cu2 (id), UNIQUE (d))",
        );
        let names: Vec<&str> = create
            .columns
            .iter()
            .map(|c| c.name.value.as_str())
            .collect();
        assert_eq!(names, ["id", "c", "d"]);
        let types: Vec<&str> = create
            .columns
            .iter()
            .map(|c| c.data_type.as_str())
            .collect();
        assert_eq!(types, ["int", "int", "int"]);
        let column_refs: Vec<Vec<String>> = create
            .columns
            .iter()
            .map(|c| c.references.iter().map(dotted).collect())
            .collect();
        assert_eq!(column_refs, [vec![], vec!["cu".to_owned()], vec![]]);
        let table_refs: Vec<Vec<String>> = create
            .constraints
            .iter()
            .map(|c| c.references.iter().map(dotted).collect())
            .collect();
        assert_eq!(table_refs, [vec![], vec!["s.cu2".to_owned()], vec![]]);
        assert!(create.columns.iter().all(|c| c.not_checked.is_empty()));
        assert!(create.constraints.iter().all(|c| c.not_checked.is_empty()));
    }

    #[test]
    fn column_expressions_are_kept_as_not_checked() {
        let sql = "CREATE TABLE t (a timestamp DEFAULT now(), b int CHECK (b > 0), CHECK (a > b))";
        let create = only_create(sql);
        let spans = |parts: &[NotChecked]| -> Vec<(NotCheckedReason, String)> {
            parts
                .iter()
                .map(|n| (n.reason.clone(), text(sql, &n.loc).to_owned()))
                .collect()
        };
        assert_eq!(
            spans(&create.columns[0].not_checked),
            [(NotCheckedReason::ColumnExpression, "now()".to_owned())]
        );
        assert_eq!(
            spans(&create.columns[1].not_checked),
            [(NotCheckedReason::ColumnExpression, "b > 0".to_owned())]
        );
        assert_eq!(
            spans(&create.constraints[0].not_checked),
            [(NotCheckedReason::ColumnExpression, "a > b".to_owned())]
        );
    }
}
