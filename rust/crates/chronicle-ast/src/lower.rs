use chronicle_lexer::{TextRange, TextSize, unquote_identifier};
use chronicle_parser::{Dialect, Parse, node_kind as dialect_node_kind};
use chronicle_source::{FileId, Span};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use chronicle_views::{self as views, AstNode};

use crate::{
    ColumnDef, CreateTable, DialectForm, FromItem, Ident, Loc, NotChecked, NotCheckedReason,
    ObjectName, Query, Select, Statement, StatementKind, TableBody, TableConstraint,
};

/// Lower every statement of `parse`. Never fails: a broken statement becomes
/// [`Statement::Error`] and the statements around it still lower.
///
/// A statement is broken when a parse error is attributed to it, when its subtree holds an error
/// node, or when a part it needs is missing. A parse error belongs to a statement when it starts
/// inside it, or after it with only whitespace and comments in between; an error with anything
/// else in between (a `;`, say) belongs to no statement and marks none as broken.
pub fn lower(parse: &Parse, file: FileId) -> Vec<Statement> {
    let dialect = DialectNodes::of(parse.dialect());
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
    nodes
        .iter()
        .zip(broken)
        .map(|(statement, broken)| {
            let loc = loc_of(statement.syntax(), file);
            if broken || has_error_node(statement.syntax()) {
                return Statement::Error(loc);
            }
            lower_statement(statement, &dialect, file)
                .unwrap_or(Statement::Error(loc_of(statement.syntax(), file)))
        })
        .collect()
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

/// The node kinds a dialect adds to the grammar, with the names it declared for them. A kind the
/// standard dialect also produces is left out, so a core node is never reported as dialect syntax.
struct DialectNodes {
    dialect: String,
    constructs: Vec<(SyntaxKind, String, DialectForm)>,
}

impl DialectNodes {
    fn of(dialect: &Dialect) -> Self {
        let standard = Dialect::standard();
        let all = |dialect: &Dialect| {
            let mut found: Vec<(SyntaxKind, String, DialectForm)> = Vec::new();
            let mut add = |node, name: &str, form| {
                found.push((dialect_node_kind(dialect, node), name.to_owned(), form));
            };
            for slot in dialect.select_clauses() {
                if let Some(spec) = &slot.spec {
                    add(&spec.node, spec.name.as_str(), DialectForm::Clause);
                }
            }
            for slot in dialect.table_sources() {
                add(
                    &slot.spec.node,
                    slot.spec.name.as_str(),
                    DialectForm::TableSource,
                );
            }
            let forms = [
                (dialect.statement_forms(), DialectForm::Statement),
                (dialect.join_forms(), DialectForm::Join),
                (dialect.expression_forms(), DialectForm::Expression),
            ];
            for (slots, form) in forms {
                for slot in slots {
                    add(&slot.spec.node, slot.spec.name.as_str(), form);
                }
            }
            found
        };
        let core: Vec<SyntaxKind> = all(&standard).into_iter().map(|(kind, ..)| kind).collect();
        let constructs = all(dialect)
            .into_iter()
            .filter(|(kind, name, _)| {
                !core.contains(kind) && *kind != SyntaxKind::Error && !name.is_empty()
            })
            .collect();
        Self {
            dialect: dialect.name().to_owned(),
            constructs,
        }
    }

    /// Why a node of `kind` is not checked, if the dialect added that kind.
    fn reason(&self, kind: SyntaxKind) -> Option<NotCheckedReason> {
        let (_, construct, form) = self.constructs.iter().find(|(k, ..)| *k == kind)?;
        Some(NotCheckedReason::DialectSyntax {
            dialect: self.dialect.clone(),
            construct: construct.clone(),
            form: *form,
        })
    }

    /// The outermost dialect-added node at or under `node`, with the reason.
    fn outermost(&self, node: &SyntaxNode) -> Option<(SyntaxNode, NotCheckedReason)> {
        node.descendants()
            .find_map(|n| self.reason(n.kind()).map(|reason| (n, reason)))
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
    dialect: &DialectNodes,
    file: FileId,
) -> Option<Statement> {
    let not_checked = |reason: NotCheckedReason| {
        Some(Statement::NotChecked(NotChecked {
            reason,
            loc: loc_of(statement.syntax(), file),
        }))
    };
    match statement {
        views::Statement::Create(create) => match create.kind()? {
            views::CreateKind::View => not_checked(NotCheckedReason::View),
            views::CreateKind::Table => {
                let name = lower_path(&create.path()?, file)?;
                let body = match create.query() {
                    None => TableBody::Columns,
                    Some(query) => match lower_query(&query, dialect, file)? {
                        Lowered::Query(query) => TableBody::Query(query),
                        Lowered::NotChecked(part) => TableBody::NotChecked(part),
                    },
                };
                let columns = create
                    .columns()
                    .map(|column| lower_column(&column, file))
                    .collect::<Option<Vec<_>>>()?;
                let constraints = create
                    .constraints()
                    .map(|constraint| lower_table_constraint(&constraint, file))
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
        views::Statement::Query(query) => Some(match lower_query(query, dialect, file)? {
            Lowered::Query(lowered) => Statement::Query(lowered),
            Lowered::NotChecked(part) => Statement::NotChecked(part),
        }),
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

fn lower_column(column: &views::ColumnDef, file: FileId) -> Option<ColumnDef> {
    let name = column.name()?;
    let name = lower_ident(name.text()?, name.syntax(), file);
    let data_type = column
        .data_type()
        .map(|data_type| data_type.syntax().text().to_string().trim().to_owned())
        .unwrap_or_default();
    let mut references = Vec::new();
    let mut not_checked = Vec::new();
    for constraint in column.constraints() {
        let parts = lower_constraint(&constraint, file)?;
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

fn lower_table_constraint(constraint: &views::Constraint, file: FileId) -> TableConstraint {
    let loc = loc_of(constraint.syntax(), file);
    match lower_constraint(constraint, file) {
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

fn other_part(node: &SyntaxNode, file: FileId) -> NotChecked {
    NotChecked {
        reason: NotCheckedReason::Other,
        loc: loc_of(node, file),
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
/// plain constraints (`PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `NULL`) have nothing to check until M8.
/// A constraint of any other shape is kept whole as [`NotCheckedReason::Other`]. `None` when a
/// reference target cannot be read.
fn lower_constraint(constraint: &views::Constraint, file: FileId) -> Option<ConstraintParts> {
    let node = constraint.syntax();
    let references = node
        .children()
        .filter_map(views::Path::cast)
        .map(|path| lower_path(&path, file))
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
    let range_of = |elements: &[SyntaxElement]| -> Option<TextRange> {
        let start = elements.first()?.text_range().start();
        let end = elements.last()?.text_range().end();
        Some(TextRange::new(start, end))
    };
    let expression = |range: Option<TextRange>| match range {
        Some(range) => NotChecked {
            reason: NotCheckedReason::ColumnExpression,
            loc: Loc(Span { file, range }),
        },
        None => other_part(node, file),
    };
    let rest = significant.get(body_at + 1..).unwrap_or_default();
    let not_checked = match word(first).as_deref() {
        Some("DEFAULT") => vec![expression(range_of(rest))],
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
            vec![expression(inner.and_then(range_of))]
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

/// What a query lowers to.
enum Lowered {
    Query(Query),
    /// A kind of query not lowered yet: a set operation, or one with CTEs.
    NotChecked(NotChecked),
}

/// `None` when a part the query needs is missing. A bracketed select lowers like the bare one.
fn lower_query(query: &views::Query, dialect: &DialectNodes, file: FileId) -> Option<Lowered> {
    let body = query.body()?;
    let loc = loc_of(query.syntax(), file);
    // CTE names would read as unknown tables; until M7-04 a query with a WITH is not checked.
    if query.with_clause().is_some() {
        return Some(Lowered::NotChecked(NotChecked {
            reason: NotCheckedReason::WithClause,
            loc,
        }));
    }
    let not_checked = |reason| {
        Some(Lowered::NotChecked(NotChecked {
            reason,
            loc: loc.clone(),
        }))
    };
    match body {
        views::QueryBody::Select(select) => Some(Lowered::Query(Query {
            select: lower_select(&select, dialect, file)?,
            loc,
        })),
        views::QueryBody::Parenthesized(inner) => {
            match lower_query(&inner.query()?, dialect, file)? {
                Lowered::Query(inner) => Some(Lowered::Query(Query {
                    select: inner.select,
                    loc,
                })),
                part @ Lowered::NotChecked(_) => Some(part),
            }
        }
        views::QueryBody::Set(_) => not_checked(NotCheckedReason::SetOperation),
        views::QueryBody::Other(_) => not_checked(NotCheckedReason::Other),
    }
}

fn lower_select(select: &views::Select, dialect: &DialectNodes, file: FileId) -> Option<Select> {
    let mut items: Vec<(TextSize, FromItem)> = Vec::new();
    if let Some(from) = select.from_clause() {
        for reference in from.tables() {
            let at = reference.syntax().text_range().start();
            items.push((at, lower_from_item(&reference, dialect, file)?));
        }
        for join in from.joins() {
            let at = join.syntax().text_range().start();
            let item = match join.table() {
                Some(reference) => lower_from_item(&reference, dialect, file)?,
                None => from_not_checked(NotCheckedReason::Other, join.syntax(), dialect, file),
            };
            items.push((at, item));
        }
    }
    // Tables and joins come from separate accessors; restore source order.
    items.sort_by_key(|(at, _)| *at);
    let from: Vec<FromItem> = items.into_iter().map(|(_, item)| item).collect();
    let not_checked = unconsumed_subqueries(select.syntax(), &from, dialect, file);
    Some(Select {
        from,
        not_checked,
        loc: loc_of(select.syntax(), file),
    })
}

/// The outermost nodes under `select` that lowering did not consume: a subquery or dialect-added
/// node (such as `QUALIFY`) outside the `FROM` items already recorded as [`FromItem::NotChecked`]. The walk is over the
/// syntax tree rather than clause by clause, so no clause can be forgotten.
fn unconsumed_subqueries(
    select: &SyntaxNode,
    from: &[FromItem],
    dialect: &DialectNodes,
    file: FileId,
) -> Vec<NotChecked> {
    let recorded: Vec<TextRange> = from
        .iter()
        .filter_map(|item| match item {
            FromItem::NotChecked(part) => Some(part.loc.0.range),
            FromItem::Table(_) => None,
        })
        .collect();
    let mut found = Vec::new();
    let mut pending: Vec<SyntaxNode> = select.children().collect();
    pending.reverse();
    while let Some(node) = pending.pop() {
        if recorded
            .iter()
            .any(|range| range.contains_range(node.text_range()))
        {
            continue;
        }
        if let Some(reason) = dialect.reason(node.kind()) {
            found.push(NotChecked {
                reason,
                loc: loc_of(&node, file),
            });
            continue;
        }
        if matches!(
            node.kind(),
            SyntaxKind::ParenthesizedQuery | SyntaxKind::Query
        ) {
            found.push(NotChecked {
                reason: NotCheckedReason::SubqueryInExpression,
                loc: Loc(Span {
                    file,
                    range: with_parentheses(&node),
                }),
            });
            continue;
        }
        let mut children: Vec<SyntaxNode> = node.children().collect();
        children.reverse();
        pending.extend(children);
    }
    found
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

/// A table with a path is a table; anything else is kept as not checked, at its own location.
fn lower_from_item(
    reference: &views::TableReference,
    dialect: &DialectNodes,
    file: FileId,
) -> Option<FromItem> {
    if let Some(path) = reference.path() {
        return Some(FromItem::Table(lower_path(&path, file)?));
    }
    Some(match reference.subquery() {
        Some(subquery) => from_not_checked(
            NotCheckedReason::SubqueryInFrom,
            subquery.syntax(),
            dialect,
            file,
        ),
        None => from_not_checked(NotCheckedReason::Other, reference.syntax(), dialect, file),
    })
}

/// A `FROM` item kept as not checked. An item of no known shape (`Other`) that holds
/// dialect-added syntax is reported as that, at the dialect node's own location; otherwise
/// `reason` at `node`.
fn from_not_checked(
    reason: NotCheckedReason,
    node: &SyntaxNode,
    dialect: &DialectNodes,
    file: FileId,
) -> FromItem {
    let found = match reason {
        NotCheckedReason::Other => dialect.outermost(node),
        _ => None,
    };
    let (reason, node) = match found {
        Some((inner, dialect_reason)) => (dialect_reason, inner),
        None => (reason, node.clone()),
    };
    FromItem::NotChecked(NotChecked {
        reason,
        loc: loc_of(&node, file),
    })
}

fn lower_path(path: &views::Path, file: FileId) -> Option<ObjectName> {
    let segments: Vec<views::NameRef> = path.segments().collect();
    let parts = if segments.is_empty() {
        path.defined_segments()
            .map(|name| Some(lower_ident(name.text()?, name.syntax(), file)))
            .collect::<Option<Vec<_>>>()?
    } else {
        segments
            .iter()
            .map(|name| Some(lower_ident(name.text()?, name.syntax(), file)))
            .collect::<Option<Vec<_>>>()?
    };
    if parts.is_empty() {
        return None;
    }
    Some(ObjectName {
        parts,
        loc: loc_of(path.syntax(), file),
    })
}

fn lower_ident(text: String, node: &SyntaxNode, file: FileId) -> Ident {
    let loc = loc_of(node, file);
    match unquote_identifier(&text) {
        Some(value) => Ident {
            value: value.into_owned(),
            quoted: true,
            loc,
        },
        None => Ident {
            value: text,
            quoted: false,
            loc,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_parser::{Dialect, parse};

    fn lowered(sql: &str) -> Vec<Statement> {
        lower(&parse(sql, &Dialect::standard()), FileId(0))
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
            [Statement::Query(q)] => q.clone(),
            other => panic!("expected one query, got {other:?}"),
        }
    }

    fn first_table(query: &Query) -> &ObjectName {
        match &query.select.from[0] {
            FromItem::Table(name) => name,
            other @ FromItem::NotChecked(_) => panic!("not a table: {other:?}"),
        }
    }

    fn from_values(sql: &str) -> Vec<String> {
        only_query(sql)
            .select
            .from
            .iter()
            .map(|item| {
                let FromItem::Table(n) = item else {
                    panic!("not a table: {item:?}");
                };
                n.parts
                    .iter()
                    .map(|p| p.value.clone())
                    .collect::<Vec<_>>()
                    .join(".")
            })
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
        assert!(name.parts[0].quoted);
    }

    #[test]
    fn unquoted_names_keep_their_spelling() {
        let q = only_query("SELECT * FROM ORDERS");
        let part = &first_table(&q).parts[0];
        assert_eq!(part.value, "ORDERS");
        assert!(!part.quoted);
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
        let from: Vec<&str> = query
            .select
            .from
            .iter()
            .map(|item| match item {
                FromItem::Table(n) => n.parts[0].value.as_str(),
                FromItem::NotChecked(_) => "?",
            })
            .collect();
        assert_eq!(from, ["a", "b"]);
    }

    #[test]
    fn plain_create_table_has_columns_body() {
        let create = only_create("CREATE TABLE t (id int)");
        assert_eq!(create.body, TableBody::Columns);
    }

    #[test]
    fn ctas_with_a_set_operation_is_not_checked() {
        let create = only_create("CREATE TABLE t AS SELECT * FROM a UNION SELECT * FROM b");
        assert!(
            matches!(
                &create.body,
                TableBody::NotChecked(NotChecked {
                    reason: NotCheckedReason::SetOperation,
                    ..
                })
            ),
            "{:?}",
            create.body
        );
    }

    #[test]
    fn a_query_with_ctes_is_not_checked_until_m7_04() {
        assert_eq!(
            not_checked_reasons("WITH c AS (SELECT 1) SELECT * FROM c"),
            [NotCheckedReason::WithClause]
        );
        let create = only_create("CREATE TABLE t AS WITH c AS (SELECT 1) SELECT * FROM c");
        assert!(
            matches!(
                &create.body,
                TableBody::NotChecked(NotChecked {
                    reason: NotCheckedReason::WithClause,
                    ..
                })
            ),
            "{:?}",
            create.body
        );
    }

    #[test]
    fn an_error_after_whitespace_belongs_to_the_statement_before_it() {
        for sql in [
            "SELECT * FROM nope, LATERAL (SELECT 1) x",
            "SELECT * FROM t1 x y z",
        ] {
            let out = lowered(sql);
            assert!(
                matches!(out.as_slice(), [Statement::Error(_)]),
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
        assert_eq!(create.body, TableBody::Query(bare.clone()));
        let create = only_create("CREATE TABLE r AS ((SELECT * FROM t))");
        assert_eq!(create.body, TableBody::Query(bare));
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
    fn nothing_in_a_statement_is_dropped() {
        let sql = "SELECT * FROM a, (SELECT 1) s, b JOIN (SELECT 2) j ON true";
        let query = only_query(sql);
        let kinds: Vec<String> = query
            .select
            .from
            .iter()
            .map(|item| match item {
                FromItem::Table(name) => name.parts[0].value.clone(),
                FromItem::NotChecked(n) => {
                    assert_eq!(n.reason, NotCheckedReason::SubqueryInFrom);
                    format!("?{}", text(sql, &n.loc))
                }
            })
            .collect();
        assert_eq!(kinds, ["a", "?(SELECT 1)", "b", "?(SELECT 2)"]);
    }

    #[test]
    fn a_bracketed_set_operation_keeps_the_inner_location() {
        let sql = "((SELECT 1 UNION SELECT 2))";
        let out = lowered(sql);
        let [Statement::NotChecked(n)] = out.as_slice() else {
            panic!("{out:?}");
        };
        assert_eq!(n.reason, NotCheckedReason::SetOperation);
        assert_eq!(text(sql, &n.loc), "SELECT 1 UNION SELECT 2");
    }

    fn select_not_checked(sql: &str) -> Vec<(NotCheckedReason, String)> {
        only_query(sql)
            .select
            .not_checked
            .iter()
            .map(|n| (n.reason.clone(), text(sql, &n.loc).to_owned()))
            .collect()
    }

    #[test]
    fn a_subquery_in_where_is_kept_as_not_checked() {
        let sql = "SELECT * FROM t WHERE x IN (SELECT y FROM nope)";
        assert_eq!(
            select_not_checked(sql),
            [(
                NotCheckedReason::SubqueryInExpression,
                "(SELECT y FROM nope)".to_owned()
            )]
        );
    }

    #[test]
    fn subqueries_in_the_select_list_and_on_are_kept() {
        let sql = "SELECT (SELECT 1), a FROM t JOIN u ON u.x IN (SELECT 2) \
                   WHERE EXISTS (SELECT 3 WHERE x IN (SELECT 4)) HAVING a > (SELECT 5)";
        let found: Vec<String> = select_not_checked(sql)
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        assert_eq!(
            found,
            [
                "(SELECT 1)",
                "(SELECT 2)",
                "(SELECT 3 WHERE x IN (SELECT 4))",
                "(SELECT 5)"
            ]
        );
    }

    #[test]
    fn a_statement_without_subqueries_has_nothing_not_checked() {
        let query = only_query("SELECT a, b + 1 FROM t JOIN u ON t.x = u.x WHERE a > 1");
        assert!(query.select.not_checked.is_empty());
        let query = only_query("SELECT * FROM a, (SELECT 1) s");
        assert!(
            query.select.not_checked.is_empty(),
            "FROM subqueries are not double-reported"
        );
    }

    /// A snowflake-shaped dialect: `QUALIFY` after `HAVING` and `@stage` as a table source.
    /// (Snowflake itself lives in `chronicle-dialects`, which this crate cannot depend on.)
    fn snowflake_like() -> Dialect {
        use chronicle_parser::operator_form::Word;
        use chronicle_parser::spec::{
            self, Anchor, ClauseSpec, CoreClause, NodeRef, Role, SourceSpec,
        };
        use chronicle_parser::{name, node_name};
        Dialect::builder("snowflake")
            .extends(Dialect::standard())
            .reserve([Word::other("QUALIFY")])
            .token_form(name!("stage"), '@')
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

    fn lowered_in(sql: &str, dialect: &Dialect) -> Vec<Statement> {
        lower(&parse(sql, dialect), FileId(0))
    }

    fn dialect_syntax(sql: &str, dialect: &Dialect) -> Vec<(String, String, String)> {
        let mut found = Vec::new();
        for statement in lowered_in(sql, dialect) {
            let Statement::Query(query) = statement else {
                continue;
            };
            let parts = query.select.from.iter().filter_map(|item| match item {
                FromItem::NotChecked(n) => Some(n),
                FromItem::Table(_) => None,
            });
            for n in parts.chain(query.select.not_checked.iter()) {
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
    fn standard_sql_reports_no_dialect_syntax() {
        let sql = "SELECT a FROM t JOIN u ON t.x = u.x WHERE a > 1 GROUP BY a HAVING a > 0 \
                   ORDER BY a LIMIT 1";
        assert!(dialect_syntax(sql, &Dialect::standard()).is_empty());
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
