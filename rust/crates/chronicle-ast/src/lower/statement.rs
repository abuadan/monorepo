//! Lowering statements, and the constraints of a column list.
//!
//! An [`UnexpectedShape`](crate::UnexpectedShape) means a part is missing or has a shape this does not
//! expect; the statement, the action or the constraint is then kept whole as not checked, with that
//! reason. Words and nodes left over after the parts it
//! knows go into its `not_checked` ([`Lowerer::leftover`]), so an option a dialect adds at the end
//! hides nothing else.

use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use chronicle_views::{self as views, AstNode};

use super::cursor::Cursor;
use super::{Lowered, Lowerer, lower_path, written};
use crate::{
    AlterAction, AlterTable, Assignment, ColumnConstraint, ColumnConstraintKind, ColumnDef,
    CreateTable, CreateView, Delete, Drop, DropBehavior, ExpectedPart, Expr, FromItem, Ident,
    Insert, InsertSource, Located, Merge, MergeAction, MergeInsertSource, MergeSide, MergeWhen,
    NotChecked, NotCheckedReason, ObjectKind, ObjectName, ObjectRef, Query, QueryBody, References,
    SelectItem, Statement, StatementKind, TableBody, TableConstraint, TableConstraintKind,
    TableSource, UnexpectedShape, Update, ValueOrDefault, Values, WriteTarget,
};

/// The words between `CREATE` and the name of what it makes.
struct CreateWords {
    makes: Makes,
    materialized: bool,
    or_replace: bool,
    temporary: bool,
    if_not_exists: bool,
    not_checked: Vec<NotChecked>,
}

/// What a `CREATE` statement makes.
#[derive(Clone, Copy)]
enum Makes {
    Table,
    View,
}

/// The entries of a column list.
#[derive(Default)]
struct Elements {
    columns: Vec<ColumnDef>,
    constraints: Vec<TableConstraint>,
    not_checked: Vec<NotChecked>,
}

impl Lowerer<'_> {
    /// The statement `node` stands for; kept whole when it lacks a part it needs, or is no statement.
    pub(super) fn statement(&self, node: &SyntaxNode) -> Statement {
        use views::Statement as S;
        let lowered = match S::cast(node.clone()) {
            Some(S::Query(_)) => Ok(Statement::Query(Box::new(self.query(node, self.loc(node))))),
            Some(S::Create(_)) => self.create(node),
            Some(S::Insert(_)) => self.insert(node),
            Some(S::Update(_)) => self.update(node),
            Some(S::Delete(_)) => self.delete(node),
            Some(S::Merge(_)) => self.merge(node),
            Some(S::Alter(_)) => self.alter_table(node),
            Some(S::Drop(_)) => self.drop_objects(node),
            Some(S::Other(_)) => {
                let other = NotCheckedReason::StatementKind(StatementKind::Other);
                let reason = self.dialect.reason(node.kind()).unwrap_or(other);
                return Statement::NotChecked(self.not_checked(reason, node));
            }
            None => Err(UnexpectedShape {
                node: SyntaxKind::Root,
                expected: ExpectedPart::Statement,
            }),
        };
        lowered.unwrap_or_else(|shape| Statement::NotChecked(self.unknown(shape, node)))
    }

    /// Everything `cursor` still holds, as parts that are not checked: each node on its own, and
    /// each run of words between them.
    fn leftover(&self, mut cursor: Cursor) -> Vec<NotChecked> {
        let shape = cursor.unexpected(ExpectedPart::End);
        let mut parts = Vec::new();
        let mut run: Option<NotChecked> = None;
        while let Some(element) = cursor.any() {
            match element {
                SyntaxElement::Token(token) => match &mut run {
                    Some(run) => {
                        run.tokens.push(written(&token));
                        run.loc = self.loc_at(run.loc.0.range.cover(token.text_range()));
                    }
                    None => run = Some(self.unknown_word(shape, &token)),
                },
                SyntaxElement::Node(node) => {
                    parts.extend(run.take());
                    parts.push(self.unknown(shape, &node));
                }
            }
        }
        parts.extend(run);
        parts
    }

    fn path(&self, cursor: &mut Cursor) -> Lowered<ObjectName> {
        lower_path(
            &cursor.expect_node(SyntaxKind::Path)?,
            self.dialect,
            self.file,
        )
    }

    /// `(a, b)`, when it comes next; empty when it does not.
    fn optional_names(&self, cursor: &mut Cursor) -> Lowered<Vec<Ident>> {
        match cursor.at("(") {
            true => self.bracketed_names(cursor),
            false => Ok(Vec::new()),
        }
    }

    fn drop_behavior(&self, cursor: &mut Cursor) -> Option<DropBehavior> {
        if cursor.eat("CASCADE") {
            Some(DropBehavior::Cascade)
        } else if cursor.eat("RESTRICT") {
            Some(DropBehavior::Restrict)
        } else {
            None
        }
    }

    // What changes rows.

    fn insert(&self, node: &SyntaxNode) -> Lowered<Statement> {
        let mut cursor = Cursor::over(node);
        cursor.expect("INSERT")?;
        cursor.expect("INTO")?;
        let table = self.path(&mut cursor)?;
        let columns = self.optional_names(&mut cursor)?;
        let source = if let Some(values) = cursor.node(SyntaxKind::ValuesClause) {
            let values = self.values(&values)?;
            let loc = values.loc.clone();
            InsertSource::Query(Box::new(Query {
                with: None,
                body: QueryBody::Values(values),
                order_by: None,
                limit: None,
                fetch: None,
                loc,
            }))
        } else if cursor.eat("DEFAULT") {
            cursor.expect("VALUES")?;
            InsertSource::DefaultValues
        } else {
            let query = cursor.expect_node(SyntaxKind::Query)?;
            InsertSource::Query(Box::new(self.query(&query, self.loc(&query))))
        };
        Ok(Statement::Insert(Box::new(Insert {
            target: WriteTarget { table, alias: None },
            columns,
            source,
            returning: self.returning(&mut cursor)?,
            not_checked: self.leftover(cursor),
            loc: self.loc(node),
        })))
    }

    fn update(&self, node: &SyntaxNode) -> Lowered<Statement> {
        let mut cursor = Cursor::over(node);
        cursor.expect("UPDATE")?;
        let target = self.write_target(&mut cursor)?;
        let assignments = self.set_clause(&cursor.expect_node(SyntaxKind::SetClause)?)?;
        let from = self.tables_after("FROM", &mut cursor)?;
        Ok(Statement::Update(Box::new(Update {
            target,
            assignments,
            from,
            where_clause: self.optional_where(&mut cursor)?,
            returning: self.returning(&mut cursor)?,
            not_checked: self.leftover(cursor),
            loc: self.loc(node),
        })))
    }

    fn delete(&self, node: &SyntaxNode) -> Lowered<Statement> {
        let mut cursor = Cursor::over(node);
        cursor.expect("DELETE")?;
        cursor.expect("FROM")?;
        let target = self.write_target(&mut cursor)?;
        let using = self.tables_after("USING", &mut cursor)?;
        Ok(Statement::Delete(Box::new(Delete {
            target,
            using,
            where_clause: self.optional_where(&mut cursor)?,
            returning: self.returning(&mut cursor)?,
            not_checked: self.leftover(cursor),
            loc: self.loc(node),
        })))
    }

    fn merge(&self, node: &SyntaxNode) -> Lowered<Statement> {
        let mut cursor = Cursor::over(node);
        cursor.expect("MERGE")?;
        cursor.eat("INTO");
        let target = self.table_ref(&cursor.expect_node(SyntaxKind::TableReference)?);
        // The grammar lets any table reference stand here, but only a named table can be changed.
        let TableSource::Name(table) = target.source else {
            return Err(cursor.unexpected(ExpectedPart::Node(SyntaxKind::Path)));
        };
        cursor.expect("USING")?;
        let source = self.table_ref(&cursor.expect_node(SyntaxKind::TableReference)?);
        cursor.expect("ON")?;
        let on = self.operand(&mut cursor)?;
        let mut whens = Vec::new();
        while let Some(when) = cursor.node(SyntaxKind::MergeWhen) {
            whens.push(self.merge_when(&when)?);
        }
        Ok(Statement::Merge(Box::new(Merge {
            target: WriteTarget {
                table,
                alias: target.alias,
            },
            source,
            on,
            whens,
            not_checked: self.leftover(cursor),
            loc: self.loc(node),
        })))
    }

    fn merge_when(&self, node: &SyntaxNode) -> Lowered<MergeWhen> {
        let mut cursor = Cursor::over(node);
        cursor.expect("WHEN")?;
        let negated = cursor.eat("NOT");
        cursor.expect("MATCHED")?;
        let by = match cursor.eat("BY") {
            true if cursor.eat("SOURCE") => Some(MergeSide::Source),
            true => {
                cursor.expect("TARGET")?;
                Some(MergeSide::Target)
            }
            false => None,
        };
        let condition = match cursor.eat("AND") {
            true => Some(self.operand(&mut cursor)?),
            false => None,
        };
        cursor.expect("THEN")?;
        let action = self.merge_action(&mut cursor)?;
        cursor.finish()?;
        Ok(MergeWhen {
            negated,
            by,
            condition,
            action,
            loc: self.loc(node),
        })
    }

    fn merge_action(&self, cursor: &mut Cursor) -> Lowered<MergeAction> {
        if cursor.eat("UPDATE") {
            let set = cursor.expect_node(SyntaxKind::SetClause)?;
            return Ok(MergeAction::Update(self.set_clause(&set)?));
        }
        if cursor.eat("DELETE") {
            return Ok(MergeAction::Delete);
        }
        cursor.expect("INSERT")?;
        let columns = self.optional_names(cursor)?;
        let source = if let Some(values) = cursor.node(SyntaxKind::ValuesClause) {
            MergeInsertSource::Values(self.values(&values)?)
        } else if cursor.eat("ROW") {
            MergeInsertSource::Row
        } else {
            cursor.expect("DEFAULT")?;
            cursor.expect("VALUES")?;
            MergeInsertSource::DefaultValues
        };
        Ok(MergeAction::Insert { columns, source })
    }

    /// `t [[AS] alias]`.
    fn write_target(&self, cursor: &mut Cursor) -> Lowered<WriteTarget> {
        let table = self.path(cursor)?;
        let word = cursor.take("AS");
        let name = match word {
            Some(_) => Some(self.name(cursor)?),
            None => self.optional_name(cursor)?,
        };
        let alias = name.map(|name| {
            let own = name.loc.0.range;
            Located {
                loc: self.loc_at(word.map_or(own, |word| word.cover(own))),
                value: name,
            }
        });
        Ok(WriteTarget { table, alias })
    }

    /// The tables after `word`, when it comes next.
    fn tables_after(&self, word: &str, cursor: &mut Cursor) -> Lowered<Vec<FromItem>> {
        let mut tables = Vec::new();
        if !cursor.eat(word) {
            return Ok(tables);
        }
        loop {
            tables.push(FromItem {
                table: self.table_ref(&cursor.expect_node(SyntaxKind::TableReference)?),
                joins: Vec::new(),
            });
            if !cursor.eat(",") {
                return Ok(tables);
            }
        }
    }

    /// The `WHERE` clause, when it comes next.
    fn optional_where(&self, cursor: &mut Cursor) -> Lowered<Option<Located<Expr>>> {
        match cursor.node(SyntaxKind::WhereClause) {
            Some(clause) => self.condition(&clause, "WHERE").map(Some),
            None => Ok(None),
        }
    }

    /// As [`Self::optional_where`], for `RETURNING`.
    fn returning(&self, cursor: &mut Cursor) -> Lowered<Option<Located<Vec<SelectItem>>>> {
        let Some(node) = cursor.node(SyntaxKind::ReturningClause) else {
            return Ok(None);
        };
        let mut clause = Cursor::over(&node);
        clause.expect("RETURNING")?;
        let items = self
            .expr_list(&mut clause)?
            .into_iter()
            .map(|expr| SelectItem::Expr { expr, alias: None })
            .collect();
        clause.finish()?;
        Ok(Some(self.located(&node, items)))
    }

    fn set_clause(&self, node: &SyntaxNode) -> Lowered<Vec<Assignment>> {
        let mut cursor = Cursor::over(node);
        cursor.expect("SET")?;
        let mut assignments = Vec::new();
        loop {
            let assignment = cursor.expect_node(SyntaxKind::Assignment)?;
            let mut parts = Cursor::over(&assignment);
            let column = self.column_path(&parts.expect_node(SyntaxKind::Path)?)?;
            parts.expect("=")?;
            let value = self.value_or_default(&mut parts)?;
            parts.finish()?;
            assignments.push(Assignment {
                column,
                value,
                loc: self.loc(&assignment),
            });
            if !cursor.eat(",") {
                break;
            }
        }
        cursor.finish()?;
        Ok(assignments)
    }

    fn value_or_default(&self, cursor: &mut Cursor) -> Lowered<ValueOrDefault> {
        match cursor.take("DEFAULT") {
            Some(range) => Ok(ValueOrDefault::Default(self.loc_at(range))),
            None => self.operand(cursor).map(ValueOrDefault::Expr),
        }
    }

    fn values(&self, node: &SyntaxNode) -> Lowered<Values> {
        let mut cursor = Cursor::over(node);
        cursor.expect("VALUES")?;
        let mut rows = Vec::new();
        loop {
            let mut row = Cursor::over(&cursor.expect_node(SyntaxKind::ValuesRow)?);
            row.expect("(")?;
            rows.push(self.list_until(&mut row, ")", |row| self.value_or_default(row))?);
            row.finish()?;
            if !cursor.eat(",") {
                break;
            }
        }
        cursor.finish()?;
        Ok(Values {
            rows,
            loc: self.loc(node),
        })
    }

    // What changes the schema.

    fn create(&self, node: &SyntaxNode) -> Lowered<Statement> {
        let mut cursor = Cursor::over(node);
        let words = self.create_words(&mut cursor)?;
        let name = self.path(&mut cursor)?;
        let list = match cursor.eat("(") {
            true => self.column_list(&mut cursor)?,
            false => Elements::default(),
        };
        let query = match cursor.eat("AS") {
            true => Some(cursor.expect_node(SyntaxKind::Query)?),
            false => None,
        };
        let query = query.map(|query| Box::new(self.query(&query, self.loc(&query))));
        let shape = |expected| UnexpectedShape {
            node: node.kind(),
            expected,
        };
        let mut not_checked = words.not_checked;
        not_checked.extend(list.not_checked);
        not_checked.extend(self.leftover(cursor));
        let (or_replace, temporary, if_not_exists) =
            (words.or_replace, words.temporary, words.if_not_exists);
        let loc = self.loc(node);
        Ok(match (words.makes, query) {
            (Makes::Table, query) => Statement::CreateTable(CreateTable {
                or_replace,
                temporary,
                if_not_exists,
                name,
                body: query.map_or(TableBody::Columns, TableBody::Query),
                columns: list.columns,
                constraints: list.constraints,
                not_checked,
                loc,
            }),
            // A view has no constraints of its own.
            (Makes::View, Some(query)) if list.constraints.is_empty() => {
                Statement::CreateView(Box::new(CreateView {
                    materialized: words.materialized,
                    or_replace,
                    temporary,
                    if_not_exists,
                    name,
                    columns: list.columns,
                    query,
                    not_checked,
                    loc,
                }))
            }
            // Without the query, or with a constraint.
            (Makes::View, query) => {
                return Err(shape(match query {
                    None => ExpectedPart::Word("AS"),
                    Some(_) => ExpectedPart::Node(SyntaxKind::ColumnDef),
                }));
            }
        })
    }

    fn create_words(&self, cursor: &mut Cursor) -> Lowered<CreateWords> {
        cursor.expect("CREATE")?;
        let or_replace = cursor.eat("OR");
        if or_replace {
            cursor.expect("REPLACE")?;
        }
        let makes_what =
            |cursor: &Cursor| cursor.unexpected(ExpectedPart::OneOf(&["TABLE", "VIEW"]));
        let mut temporary = false;
        let mut materialized = false;
        let mut not_checked = Vec::new();
        let makes = loop {
            if cursor.eat("TABLE") {
                break Makes::Table;
            }
            if cursor.eat("VIEW") {
                break Makes::View;
            }
            if cursor.eat("TEMPORARY") || cursor.eat("TEMP") {
                temporary = true;
            } else if cursor.at("MATERIALIZED") {
                let word = cursor.token().ok_or_else(|| makes_what(cursor))?;
                // Only a view can be materialized; before anything else the word is kept.
                if cursor.at("VIEW") {
                    materialized = true;
                } else {
                    not_checked.push(self.unknown_word(makes_what(cursor), &word));
                }
            } else {
                let word = cursor.token().ok_or_else(|| makes_what(cursor))?;
                not_checked.push(self.unknown_word(makes_what(cursor), &word));
            }
        };
        let if_not_exists = cursor.eat("IF");
        if if_not_exists {
            cursor.expect("NOT")?;
            cursor.expect("EXISTS")?;
        }
        Ok(CreateWords {
            makes,
            materialized,
            or_replace,
            temporary,
            if_not_exists,
            not_checked,
        })
    }

    /// The entries of a column list, up to and with its closing bracket.
    fn column_list(&self, cursor: &mut Cursor) -> Lowered<Elements> {
        let mut list = Elements::default();
        loop {
            if let Some(column) = cursor.node(SyntaxKind::ColumnDef) {
                list.columns.push(self.column_def(&column)?);
            } else if let Some(constraint) = cursor.node(SyntaxKind::Constraint) {
                list.constraints.push(self.table_constraint(&constraint));
            } else {
                let shape = cursor.unexpected(ExpectedPart::ColumnOrConstraint);
                let entry = cursor.any_node().ok_or(shape)?;
                list.not_checked.push(self.unknown(shape, &entry));
            }
            if !cursor.eat(",") {
                cursor.expect(")")?;
                return Ok(list);
            }
        }
    }

    fn column_def(&self, node: &SyntaxNode) -> Lowered<ColumnDef> {
        let mut cursor = Cursor::over(node);
        let name = self.name(&mut cursor)?;
        let data_type = cursor
            .node(SyntaxKind::DataType)
            .map(|data_type| self.type_name(&data_type));
        let mut constraints = Vec::new();
        while let Some(constraint) = cursor.node(SyntaxKind::Constraint) {
            constraints.push(self.column_constraint(&constraint));
        }
        Ok(ColumnDef {
            name,
            data_type,
            constraints,
            not_checked: self.leftover(cursor),
            loc: self.loc(node),
        })
    }

    fn column_constraint(&self, node: &SyntaxNode) -> ColumnConstraint {
        let mut cursor = Cursor::over(node);
        let lowered = self
            .constraint_name(&mut cursor)
            .and_then(|name| Ok((name, self.column_constraint_kind(&mut cursor)?)));
        let loc = self.loc(node);
        match lowered {
            Ok((name, kind)) => ColumnConstraint {
                name,
                kind,
                not_checked: self.leftover(cursor),
                loc,
            },
            Err(shape) => ColumnConstraint {
                name: None,
                kind: ColumnConstraintKind::NotChecked(self.unknown(shape, node)),
                not_checked: Vec::new(),
                loc,
            },
        }
    }

    fn column_constraint_kind(&self, cursor: &mut Cursor) -> Lowered<ColumnConstraintKind> {
        use ColumnConstraintKind as Kind;
        Ok(match cursor.word().as_deref() {
            Some("NOT") => {
                cursor.expect("NULL")?;
                Kind::NotNull
            }
            Some("NULL") => Kind::Null,
            Some("PRIMARY") => {
                cursor.expect("KEY")?;
                Kind::PrimaryKey
            }
            Some("UNIQUE") => Kind::Unique,
            Some("DEFAULT") => Kind::Default(self.operand_as_written(cursor)?),
            Some("CHECK") => Kind::Check(self.check(cursor)?),
            Some("REFERENCES") => Kind::References(self.references(cursor)?),
            _ => {
                return Err(cursor.unexpected(ExpectedPart::OneOf(&[
                    "NOT",
                    "NULL",
                    "PRIMARY",
                    "UNIQUE",
                    "DEFAULT",
                    "CHECK",
                    "REFERENCES",
                ])));
            }
        })
    }

    fn table_constraint(&self, node: &SyntaxNode) -> TableConstraint {
        let mut cursor = Cursor::over(node);
        let lowered = self
            .constraint_name(&mut cursor)
            .and_then(|name| Ok((name, self.table_constraint_kind(&mut cursor)?)));
        let loc = self.loc(node);
        match lowered {
            Ok((name, kind)) => TableConstraint {
                name,
                kind,
                not_checked: self.leftover(cursor),
                loc,
            },
            Err(shape) => TableConstraint {
                name: None,
                kind: TableConstraintKind::NotChecked(self.unknown(shape, node)),
                not_checked: Vec::new(),
                loc,
            },
        }
    }

    fn table_constraint_kind(&self, cursor: &mut Cursor) -> Lowered<TableConstraintKind> {
        use TableConstraintKind as Kind;
        Ok(match cursor.word().as_deref() {
            Some("PRIMARY") => {
                cursor.expect("KEY")?;
                Kind::PrimaryKey(self.bracketed_names(cursor)?)
            }
            Some("UNIQUE") => Kind::Unique(self.bracketed_names(cursor)?),
            Some("FOREIGN") => {
                cursor.expect("KEY")?;
                let columns = self.bracketed_names(cursor)?;
                cursor.expect("REFERENCES")?;
                Kind::ForeignKey {
                    columns,
                    references: self.references(cursor)?,
                }
            }
            Some("CHECK") => Kind::Check(self.check(cursor)?),
            _ => {
                return Err(cursor.unexpected(ExpectedPart::OneOf(&[
                    "PRIMARY", "UNIQUE", "FOREIGN", "CHECK",
                ])));
            }
        })
    }

    /// `[CONSTRAINT name]`.
    fn constraint_name(&self, cursor: &mut Cursor) -> Lowered<Option<Ident>> {
        match cursor.eat("CONSTRAINT") {
            true => self.name(cursor).map(Some),
            false => Ok(None),
        }
    }

    /// `(condition)`.
    fn check(&self, cursor: &mut Cursor) -> Lowered<Located<Expr>> {
        cursor.expect("(")?;
        let condition = self.operand_as_written(cursor)?;
        cursor.expect(")")?;
        Ok(condition)
    }

    /// What follows `REFERENCES`.
    fn references(&self, cursor: &mut Cursor) -> Lowered<References> {
        Ok(References {
            table: self.path(cursor)?,
            columns: self.optional_names(cursor)?,
        })
    }

    fn alter_table(&self, node: &SyntaxNode) -> Lowered<Statement> {
        let mut cursor = Cursor::over(node);
        cursor.expect("ALTER")?;
        cursor.expect("TABLE")?;
        let if_exists = self.if_exists(&mut cursor)?;
        let name = self.path(&mut cursor)?;
        let mut actions = Vec::new();
        loop {
            let action = cursor.expect_node(SyntaxKind::AlterAction)?;
            actions.push(
                self.alter_action(&action)
                    .unwrap_or_else(|shape| AlterAction::NotChecked(self.unknown(shape, &action))),
            );
            if !cursor.eat(",") {
                break;
            }
        }
        Ok(Statement::AlterTable(AlterTable {
            if_exists,
            name,
            actions,
            not_checked: self.leftover(cursor),
            loc: self.loc(node),
        }))
    }

    fn alter_action(&self, node: &SyntaxNode) -> Lowered<AlterAction> {
        let mut cursor = Cursor::over(node);
        let action = match cursor.word().as_deref() {
            Some("ADD") => {
                cursor.eat("COLUMN");
                match cursor.node(SyntaxKind::ColumnDef) {
                    Some(column) => AlterAction::AddColumn(Box::new(self.column_def(&column)?)),
                    None => {
                        let constraint = cursor.expect_node(SyntaxKind::Constraint)?;
                        AlterAction::AddConstraint(Box::new(self.table_constraint(&constraint)))
                    }
                }
            }
            Some("DROP") => {
                cursor.eat("COLUMN");
                AlterAction::DropColumn {
                    if_exists: self.if_exists(&mut cursor)?,
                    column: self.name(&mut cursor)?,
                    behavior: self.drop_behavior(&mut cursor),
                }
            }
            Some("RENAME") if cursor.eat("TO") => AlterAction::RenameTable(self.name(&mut cursor)?),
            Some("RENAME") => {
                cursor.eat("COLUMN");
                let from = self.name(&mut cursor)?;
                cursor.expect("TO")?;
                let to = self.name(&mut cursor)?;
                AlterAction::RenameColumn { from, to }
            }
            Some("ALTER") => {
                cursor.eat("COLUMN");
                let column = self.name(&mut cursor)?;
                if cursor.eat("SET") {
                    cursor.expect("DATA")?;
                }
                cursor.expect("TYPE")?;
                let data_type = self.type_name(&cursor.expect_node(SyntaxKind::DataType)?);
                AlterAction::SetColumnType { column, data_type }
            }
            _ => {
                return Err(
                    cursor.unexpected(ExpectedPart::OneOf(&["ADD", "DROP", "RENAME", "ALTER"]))
                );
            }
        };
        cursor.finish()?;
        Ok(action)
    }

    fn drop_objects(&self, node: &SyntaxNode) -> Lowered<Statement> {
        let mut cursor = Cursor::over(node);
        cursor.expect("DROP")?;
        let kind = match cursor.word().as_deref() {
            Some("TABLE") => ObjectKind::Table,
            Some("VIEW") => ObjectKind::View,
            Some("SCHEMA") => ObjectKind::Schema,
            Some("INDEX") => ObjectKind::Index,
            _ => {
                return Err(
                    cursor.unexpected(ExpectedPart::OneOf(&["TABLE", "VIEW", "SCHEMA", "INDEX"]))
                );
            }
        };
        let if_exists = self.if_exists(&mut cursor)?;
        let mut objects = Vec::new();
        loop {
            objects.push(ObjectRef::Named {
                kind: kind.clone(),
                name: self.path(&mut cursor)?,
            });
            if !cursor.eat(",") {
                break;
            }
        }
        Ok(Statement::Drop(Drop {
            if_exists,
            objects,
            behavior: self.drop_behavior(&mut cursor),
            not_checked: self.leftover(cursor),
            loc: self.loc(node),
        }))
    }

    /// Whether `IF EXISTS` comes next.
    fn if_exists(&self, cursor: &mut Cursor) -> Lowered<bool> {
        let written = cursor.eat("IF");
        if written {
            cursor.expect("EXISTS")?;
        }
        Ok(written)
    }
}
