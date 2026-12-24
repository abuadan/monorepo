//! Statements: queries, what changes rows, the schema or the session, and their constraints.
//!
//! What `ansi`'s grammar parses is lowered here. The other nodes are the shapes a dialect's hooks
//! lower to; nothing builds them yet (M20-07, M20-21).

use crate::{
    ConstructName, Expr, FromItem, Ident, Literal, Loc, Located, NotChecked, ObjectName, Query,
    SelectItem, SortItem, TableRef, TypeName, WriteKind,
};

/// One statement of a file. [`Statement::effect`] says what it does to the database.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Statement {
    /// A query.
    Query(Box<Query>),
    /// `INSERT`.
    Insert(Box<Insert>),
    /// `UPDATE`.
    Update(Box<Update>),
    /// `DELETE`.
    Delete(Box<Delete>),
    /// `MERGE`.
    Merge(Box<Merge>),
    /// `TRUNCATE`.
    Truncate(Truncate),
    /// `CREATE TABLE`, in any of its forms.
    CreateTable(CreateTable),
    /// `CREATE VIEW` and `CREATE MATERIALIZED VIEW`.
    CreateView(Box<CreateView>),
    /// `CREATE SCHEMA`.
    CreateSchema(CreateSchema),
    /// `CREATE INDEX`.
    CreateIndex(Box<CreateIndex>),
    /// `CREATE SEQUENCE`.
    CreateSequence(CreateSequence),
    /// `CREATE FUNCTION`.
    CreateFunction(Box<CreateFunction>),
    /// `ALTER TABLE`.
    AlterTable(AlterTable),
    /// `DROP`, of any kind of object.
    Drop(Drop),
    /// `SET`, of a session setting.
    Set(Box<Set>),
    /// `USE`.
    Use(Use),
    /// Transaction control.
    Transaction(Transaction),
    /// `GRANT`.
    Grant(Box<Grant>),
    /// `REVOKE`.
    Revoke(Box<Revoke>),
    /// `CREATE POLICY`.
    CreatePolicy(Box<CreatePolicy>),
    /// `COMMENT ON`.
    Comment(Box<Comment>),
    /// A statement only the dialect has, with the effect it declares.
    Extension(Box<ExtensionStatement>),
    /// A statement of a shape not lowered yet; the whole statement is kept here.
    NotChecked(NotChecked),
    /// A statement with a syntax error.
    Error(Loc),
}

/// The table `INSERT`, `UPDATE`, `DELETE` or `MERGE` changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WriteTarget {
    /// The table.
    pub table: ObjectName,
    /// Its alias; the location includes `AS`.
    pub alias: Option<Located<Ident>>,
}

/// An `INSERT` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Insert {
    /// The table written to.
    pub target: WriteTarget,
    /// The columns written; empty when none are named.
    pub columns: Vec<Ident>,
    /// Where the rows come from.
    pub source: InsertSource,
    /// The values `RETURNING` gives back.
    pub returning: Option<Located<Vec<SelectItem>>>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// Where the rows of an [`Insert`] come from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum InsertSource {
    /// A query. `VALUES (1), (2)` is one too, whose body is [`QueryBody::Values`], so rows have one
    /// shape wherever they come from.
    ///
    /// [`QueryBody::Values`]: crate::QueryBody::Values
    Query(Box<Query>),
    /// `DEFAULT VALUES`.
    DefaultValues,
}

/// The rows of `VALUES (1, 2), (3, 4)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Values {
    /// The rows, in order.
    pub rows: Vec<Vec<ValueOrDefault>>,
    /// From `VALUES` to the last row.
    pub loc: Loc,
}

/// A value written to a column.
///
/// `DEFAULT` means something only where a column is written. A query's `VALUES (DEFAULT)` can be
/// written too, and is for binding to reject.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ValueOrDefault {
    /// An expression.
    Expr(Expr),
    /// `DEFAULT`, at this location.
    Default(Loc),
}

/// An `UPDATE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Update {
    /// The table changed.
    pub target: WriteTarget,
    /// The assignments of `SET`, in order.
    pub assignments: Vec<Assignment>,
    /// The tables of `FROM`.
    pub from: Vec<FromItem>,
    /// The condition of `WHERE`.
    pub where_clause: Option<Located<Expr>>,
    /// The values `RETURNING` gives back.
    pub returning: Option<Located<Vec<SelectItem>>>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// `column = value`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Assignment {
    /// The column assigned to.
    pub column: ObjectName,
    /// What it is given.
    pub value: ValueOrDefault,
    /// The whole assignment.
    pub loc: Loc,
}

/// A `DELETE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Delete {
    /// The table rows are deleted from.
    pub target: WriteTarget,
    /// The tables of `USING`.
    pub using: Vec<FromItem>,
    /// The condition of `WHERE`.
    pub where_clause: Option<Located<Expr>>,
    /// The values `RETURNING` gives back.
    pub returning: Option<Located<Vec<SelectItem>>>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// A `MERGE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Merge {
    /// The table changed.
    pub target: WriteTarget,
    /// The table after `USING`.
    pub source: TableRef,
    /// The condition of `ON`.
    pub on: Expr,
    /// The `WHEN` branches, in order.
    pub whens: Vec<MergeWhen>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// `WHEN [NOT] MATCHED [BY side] [AND condition] THEN action`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MergeWhen {
    /// Whether `NOT` is written.
    pub negated: bool,
    /// The side after `BY`.
    pub by: Option<MergeSide>,
    /// The condition after `AND`.
    pub condition: Option<Expr>,
    /// What is done with the row.
    pub action: MergeAction,
    /// The whole branch.
    pub loc: Loc,
}

/// The side a [`MergeWhen`] looks for a match on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MergeSide {
    /// `BY SOURCE`.
    Source,
    /// `BY TARGET`.
    Target,
}

/// What a [`MergeWhen`] does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MergeAction {
    /// `UPDATE SET ...`.
    Update(Vec<Assignment>),
    /// `DELETE`.
    Delete,
    /// `INSERT ...`.
    Insert {
        /// The columns written; empty when none are named.
        columns: Vec<Ident>,
        /// What they are given.
        source: MergeInsertSource,
    },
}

/// Where the row of a `MERGE`'s `INSERT` comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MergeInsertSource {
    /// `VALUES (...)`.
    Values(Values),
    /// `ROW`: the source's row as it is.
    Row,
    /// `DEFAULT VALUES`.
    DefaultValues,
}

/// A `TRUNCATE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Truncate {
    /// The tables emptied.
    pub tables: Vec<ObjectName>,
    /// `CASCADE` or `RESTRICT`, when written.
    pub behavior: Option<DropBehavior>,
    /// Options not analysed yet, such as `RESTART IDENTITY`.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// A `CREATE TABLE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreateTable {
    /// Whether `OR REPLACE` is written.
    pub or_replace: bool,
    /// Whether `TEMPORARY`, or `TEMP`, is written.
    pub temporary: bool,
    /// Whether `IF NOT EXISTS` is written.
    pub if_not_exists: bool,
    /// The table being created.
    pub name: ObjectName,
    /// What defines the table's contents.
    pub body: TableBody,
    /// The columns of a column list, in source order; empty when there is none.
    pub columns: Vec<ColumnDef>,
    /// The table-level constraints of a column list, in source order.
    pub constraints: Vec<TableConstraint>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// What a `CREATE TABLE` defines its table from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TableBody {
    /// A column list, as in `CREATE TABLE t (id int)`.
    Columns,
    /// `AS <query>`, lowered exactly like a top-level query.
    Query(Box<Query>),
}

/// One column of a column list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnDef {
    /// The column's name.
    pub name: Ident,
    /// The data type, when written (types are analysed in M23).
    pub data_type: Option<TypeName>,
    /// The constraints written on the column, in source order.
    pub constraints: Vec<ColumnConstraint>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole column definition.
    pub loc: Loc,
}

/// A constraint written on a column.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnConstraint {
    /// The name after `CONSTRAINT`.
    pub name: Option<Ident>,
    /// Which constraint it is.
    pub kind: ColumnConstraintKind,
    /// What is written after it and is not analysed yet, such as `ON DELETE CASCADE`.
    pub not_checked: Vec<NotChecked>,
    /// The whole constraint.
    pub loc: Loc,
}

/// The kinds of [`ColumnConstraint`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ColumnConstraintKind {
    /// `NOT NULL`.
    NotNull,
    /// `NULL`.
    Null,
    /// `PRIMARY KEY`.
    PrimaryKey,
    /// `UNIQUE`.
    Unique,
    /// `DEFAULT value`; the location is the value's as written, its brackets included.
    Default(Located<Expr>),
    /// `CHECK (condition)`; the location is the condition's as written, without `CHECK`'s own
    /// brackets.
    Check(Located<Expr>),
    /// `REFERENCES table (columns)`.
    References(References),
    /// A constraint of a shape not lowered yet.
    NotChecked(NotChecked),
}

/// A constraint in a column list that stands beside the columns, or one `ALTER TABLE` adds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableConstraint {
    /// The name after `CONSTRAINT`.
    pub name: Option<Ident>,
    /// Which constraint it is.
    pub kind: TableConstraintKind,
    /// What is written after it and is not analysed yet, such as `NOT ENFORCED`.
    pub not_checked: Vec<NotChecked>,
    /// The whole constraint.
    pub loc: Loc,
}

/// The kinds of [`TableConstraint`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TableConstraintKind {
    /// `PRIMARY KEY (columns)`.
    PrimaryKey(Vec<Ident>),
    /// `UNIQUE (columns)`.
    Unique(Vec<Ident>),
    /// `FOREIGN KEY (columns) REFERENCES ...`.
    ForeignKey {
        /// The columns that refer.
        columns: Vec<Ident>,
        /// What they refer to.
        references: References,
    },
    /// `CHECK (condition)`; the location is the condition's as written.
    Check(Located<Expr>),
    /// A constraint of a shape not lowered yet.
    NotChecked(NotChecked),
}

/// `REFERENCES table [(columns)]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct References {
    /// The table referred to.
    pub table: ObjectName,
    /// Its columns; empty when none are named.
    pub columns: Vec<Ident>,
}

/// `CREATE VIEW` or `CREATE MATERIALIZED VIEW`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreateView {
    /// Whether the view stores its rows.
    pub materialized: bool,
    /// Whether `OR REPLACE` is written.
    pub or_replace: bool,
    /// Whether `TEMPORARY`, or `TEMP`, is written.
    pub temporary: bool,
    /// Whether `IF NOT EXISTS` is written.
    pub if_not_exists: bool,
    /// The view being created.
    pub name: ObjectName,
    /// The columns named after it; empty when none are.
    pub columns: Vec<ColumnDef>,
    /// Its query, lowered exactly like a top-level one.
    pub query: Box<Query>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// A `CREATE SCHEMA` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreateSchema {
    /// Whether `IF NOT EXISTS` is written.
    pub if_not_exists: bool,
    /// The schema being created.
    pub name: ObjectName,
    /// Options not analysed yet, such as `AUTHORIZATION`.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// A `CREATE INDEX` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreateIndex {
    /// Whether `UNIQUE` is written.
    pub unique: bool,
    /// Whether `IF NOT EXISTS` is written.
    pub if_not_exists: bool,
    /// The index being created; `None` when the engine names it.
    pub name: Option<ObjectName>,
    /// The table indexed.
    pub table: ObjectName,
    /// The index method after `USING`.
    pub method: Option<Ident>,
    /// The keys, in order.
    pub keys: Vec<SortItem>,
    /// The condition of a partial index.
    pub where_clause: Option<Located<Expr>>,
    /// Options not analysed yet, such as `INCLUDE`.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// A `CREATE SEQUENCE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreateSequence {
    /// Whether `TEMPORARY`, or `TEMP`, is written.
    pub temporary: bool,
    /// Whether `IF NOT EXISTS` is written.
    pub if_not_exists: bool,
    /// The sequence being created.
    pub name: ObjectName,
    /// Options not analysed yet, such as `START WITH 1`.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// A `CREATE FUNCTION` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreateFunction {
    /// Whether `OR REPLACE` is written.
    pub or_replace: bool,
    /// The function being created.
    pub name: ObjectName,
    /// Its parameters, in order.
    pub parameters: Vec<FunctionParameter>,
    /// What it returns, when written.
    pub returns: Option<FunctionReturns>,
    /// The language its body is written in.
    pub language: Option<Ident>,
    /// Its body, kept as one part that is not checked
    /// ([`NotCheckedReason::FunctionBody`](crate::NotCheckedReason::FunctionBody)).
    pub body: Option<NotChecked>,
    /// Options not analysed yet, such as `STABLE`.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// One parameter of a [`CreateFunction`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionParameter {
    /// `IN`, `OUT`, `INOUT` or `VARIADIC`, when written.
    pub mode: Option<ParameterMode>,
    /// Its name; a parameter can be a type alone.
    pub name: Option<Ident>,
    /// Its type.
    pub data_type: TypeName,
    /// The value it takes when none is given.
    pub default: Option<Expr>,
}

/// Which way a [`FunctionParameter`] passes its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParameterMode {
    /// `IN`.
    In,
    /// `OUT`.
    Out,
    /// `INOUT`.
    InOut,
    /// `VARIADIC`.
    Variadic,
}

/// What a [`CreateFunction`] returns.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FunctionReturns {
    /// One value of a type.
    Type(TypeName),
    /// `SETOF type`: rows of it.
    SetOf(TypeName),
    /// `TABLE (columns)`: rows of these columns.
    Table(Vec<ColumnDef>),
}

/// An `ALTER TABLE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AlterTable {
    /// Whether `IF EXISTS` is written.
    pub if_exists: bool,
    /// The table altered.
    pub name: ObjectName,
    /// What is done to it, in order.
    pub actions: Vec<AlterAction>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// One action of an [`AlterTable`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AlterAction {
    /// `ADD [COLUMN] column`.
    AddColumn(Box<ColumnDef>),
    /// `ADD constraint`.
    AddConstraint(Box<TableConstraint>),
    /// `DROP [COLUMN] [IF EXISTS] column [CASCADE | RESTRICT]`.
    DropColumn {
        /// Whether `IF EXISTS` is written.
        if_exists: bool,
        /// The column dropped.
        column: Ident,
        /// `CASCADE` or `RESTRICT`, when written.
        behavior: Option<DropBehavior>,
    },
    /// `RENAME TO name`.
    RenameTable(Ident),
    /// `RENAME [COLUMN] from TO to`.
    RenameColumn {
        /// The column renamed.
        from: Ident,
        /// Its new name.
        to: Ident,
    },
    /// `ALTER [COLUMN] column [SET DATA] TYPE type`.
    SetColumnType {
        /// The column changed.
        column: Ident,
        /// Its new type.
        data_type: TypeName,
    },
    /// An action of a shape not lowered yet.
    NotChecked(NotChecked),
}

/// A `DROP` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Drop {
    /// Whether `IF EXISTS` is written.
    pub if_exists: bool,
    /// What is dropped, in order. The grammar writes one kind for all of them.
    pub objects: Vec<ObjectRef>,
    /// `CASCADE` or `RESTRICT`, when written.
    pub behavior: Option<DropBehavior>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// What happens to the objects that depend on a dropped one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropBehavior {
    /// `CASCADE`: they are dropped too.
    Cascade,
    /// `RESTRICT`: the drop is refused.
    Restrict,
}

/// An object a statement names together with its kind: what `DROP`, `GRANT` and `COMMENT` are about.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ObjectRef {
    /// An object its kind and name identify.
    Named {
        /// Its kind.
        kind: ObjectKind,
        /// Its name.
        name: ObjectName,
    },
    /// `COLUMN t.a`.
    Column(ObjectName),
    /// `FUNCTION f(int)`.
    Function {
        /// Its name.
        name: ObjectName,
        /// The types of its parameters; `None` when no brackets are written.
        arguments: Option<Vec<TypeName>>,
    },
    /// An object whose name is its table's own: `CONSTRAINT c ON t`.
    OnTable {
        /// Its kind.
        kind: TableObjectKind,
        /// Its name.
        name: Ident,
        /// The table it belongs to.
        table: ObjectName,
    },
}

/// The kinds of object a name alone identifies.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    /// A table.
    Table,
    /// A view.
    View,
    /// A materialised view.
    MaterializedView,
    /// A schema.
    Schema,
    /// An index.
    Index,
    /// A sequence.
    Sequence,
    /// A kind only the dialect has: its words, upper-cased.
    Dialect(String),
}

/// The kinds of object that belong to a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableObjectKind {
    /// A constraint.
    Constraint,
    /// A row policy.
    Policy,
}

/// `SET name = value`: a session setting, such as `search_path`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Set {
    /// `SESSION` or `LOCAL`, when written.
    pub scope: Option<SetScope>,
    /// The setting.
    pub name: ObjectName,
    /// What it is set to.
    pub value: SetValue,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// How long a [`Set`] lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SetScope {
    /// `SESSION`.
    Session,
    /// `LOCAL`: until the transaction ends.
    Local,
}

/// What a [`Set`] gives its setting.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SetValue {
    /// `DEFAULT`.
    Default,
    /// One or more values, in order. A bare word (`analytics`) is a column expression.
    Values(Vec<Expr>),
}

/// `USE name`: where unqualified names are looked up from here on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Use {
    /// Which level the name is of; `None` when the statement does not say.
    pub level: Option<UseLevel>,
    /// The name.
    pub name: ObjectName,
    /// Options not analysed yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// The name level a [`Use`] changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UseLevel {
    /// The catalog, which some dialects call a database.
    Catalog,
    /// The schema.
    Schema,
}

/// A transaction control statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Transaction {
    /// What it does.
    pub action: TransactionAction,
    /// Options not analysed yet, such as `ISOLATION LEVEL SERIALIZABLE`.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// What a [`Transaction`] statement does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TransactionAction {
    /// `BEGIN`.
    Begin,
    /// `COMMIT`.
    Commit,
    /// `ROLLBACK`.
    Rollback {
        /// The savepoint after `TO`.
        to: Option<Ident>,
    },
    /// `SAVEPOINT name`.
    Savepoint(Ident),
}

/// A `GRANT` statement. What it means for access is neither stored nor computed (D15).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Grant {
    /// What is granted.
    pub access: Access,
    /// Who it is granted to.
    pub to: Vec<Grantee>,
    /// Whether `WITH GRANT OPTION`, or `WITH ADMIN OPTION` for a role, is written.
    pub with_option: bool,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// A `REVOKE` statement. What it means for access is neither stored nor computed (D15).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Revoke {
    /// Whether only the option to grant is revoked (`GRANT OPTION FOR`).
    pub option_only: bool,
    /// What is revoked.
    pub access: Access,
    /// Who it is revoked from.
    pub from: Vec<Grantee>,
    /// `CASCADE` or `RESTRICT`, when written.
    pub behavior: Option<DropBehavior>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// What a [`Grant`] gives or a [`Revoke`] takes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Access {
    /// Privileges on objects.
    Privileges {
        /// The privileges.
        privileges: Privileges,
        /// The objects.
        on: PrivilegeTarget,
    },
    /// Membership of roles.
    Roles(Vec<Ident>),
}

/// The privileges of an [`Access`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Privileges {
    /// `ALL [PRIVILEGES]`.
    All,
    /// The privileges named, in order.
    Listed(Vec<Privilege>),
}

/// One privilege, such as `SELECT (a, b)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Privilege {
    /// Which privilege.
    pub kind: PrivilegeKind,
    /// The columns it is limited to; empty when none are named.
    pub columns: Vec<Ident>,
}

/// The kinds of [`Privilege`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PrivilegeKind {
    /// `SELECT`.
    Select,
    /// `INSERT`.
    Insert,
    /// `UPDATE`.
    Update,
    /// `DELETE`.
    Delete,
    /// `REFERENCES`.
    References,
    /// `TRIGGER`.
    Trigger,
    /// `USAGE`.
    Usage,
    /// `EXECUTE`.
    Execute,
    /// A privilege only the dialect has: its words, upper-cased.
    Dialect(String),
}

/// The objects an [`Access`] is about.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PrivilegeTarget {
    /// The objects named, in order.
    Objects(Vec<ObjectRef>),
    /// `ALL TABLES IN SCHEMA schemas`.
    AllInSchemas {
        /// Which objects of the schemas.
        contents: SchemaContents,
        /// The schemas.
        schemas: Vec<ObjectName>,
    },
}

/// The objects of a schema that a [`PrivilegeTarget::AllInSchemas`] covers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SchemaContents {
    /// `TABLES`.
    Tables,
    /// `SEQUENCES`.
    Sequences,
    /// `FUNCTIONS`.
    Functions,
    /// Objects of a kind only the dialect has: its words, upper-cased.
    Dialect(String),
}

/// Who a [`Grant`], a [`Revoke`] or a [`CreatePolicy`] is about.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Grantee {
    /// `PUBLIC`: everyone.
    Public,
    /// A role, by its plain name (D15).
    Role(Ident),
}

/// A `CREATE POLICY` statement. Its expressions are checked like any other; what it means for
/// access is neither stored nor computed (D15).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreatePolicy {
    /// The policy being created.
    pub name: Ident,
    /// The table it is on.
    pub table: ObjectName,
    /// `PERMISSIVE` or `RESTRICTIVE`, when written.
    pub mode: Option<PolicyMode>,
    /// The command after `FOR`.
    pub command: Option<PolicyCommand>,
    /// The roles after `TO`; empty when none are named.
    pub roles: Vec<Grantee>,
    /// The condition of `USING`.
    pub using: Option<Expr>,
    /// The condition of `WITH CHECK`.
    pub with_check: Option<Expr>,
    /// Any part of a shape not lowered yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// How a [`CreatePolicy`] combines with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicyMode {
    /// `PERMISSIVE`.
    Permissive,
    /// `RESTRICTIVE`.
    Restrictive,
}

/// The commands a [`CreatePolicy`] applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicyCommand {
    /// `ALL`.
    All,
    /// `SELECT`.
    Select,
    /// `INSERT`.
    Insert,
    /// `UPDATE`.
    Update,
    /// `DELETE`.
    Delete,
}

/// A `COMMENT ON` statement: the description of an object (D17).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Comment {
    /// What is described.
    pub object: ObjectRef,
    /// The description, which no message may show (conventions.md R10); `None` for `IS NULL`, which
    /// removes it.
    pub text: Option<Literal>,
    /// Options not analysed yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole statement.
    pub loc: Loc,
}

/// Dialect syntax with no core building block, kept with the parts core analysis can read (D23).
/// What binding needs to know about it is a declaration of the dialect (M20-07).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Extension {
    /// The dialect's name for the construct.
    pub construct: ConstructName,
    /// Its tokens, as in [`NotChecked::tokens`], so that two different ones are never equal. They
    /// can hold literals, so no message shows them (R10).
    pub tokens: Vec<String>,
    /// The parts that are core constructs, in source order.
    pub parts: Vec<ExtensionPart>,
    /// The whole construct.
    pub loc: Loc,
}

/// A core construct inside an [`Extension`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExtensionPart {
    /// An expression.
    Expr(Expr),
    /// A query.
    Query(Box<Query>),
    /// The name of a table.
    Table(ObjectName),
    /// A part that is not analysed.
    NotChecked(NotChecked),
}

/// A statement only the dialect has.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExtensionStatement {
    /// The statement.
    pub extension: Extension,
    /// The effect the dialect declares for it. `None` when it declares none, which makes the effect
    /// unknown, not absent.
    pub effect: Option<DeclaredEffect>,
}

/// What a dialect declares that its [`ExtensionStatement`] does (D23). It is stored because nothing
/// else says it; a core statement's effect is read from the statement
/// ([`Statement::effect`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DeclaredEffect {
    /// It only reads.
    Read,
    /// It changes rows. What feeds them is in the extension's parts.
    Write {
        /// The tables written to. They are not repeated in [`Extension::parts`].
        targets: Vec<ObjectName>,
        /// How it changes them.
        kind: WriteKind,
    },
    /// It changes the schema.
    SchemaChange,
    /// It changes the session.
    SessionChange,
    /// It does none of these.
    None,
}
