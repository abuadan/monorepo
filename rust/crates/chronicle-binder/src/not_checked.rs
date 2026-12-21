//! Turning parts that are not analysed yet into note-level diagnostics.

use chronicle_ast::{DialectForm, NotChecked, NotCheckedReason, StatementKind};
use chronicle_diagnostics::{Code, Diagnostic, Label, Severity};

const NOT_CHECKED: Code = Code::new("chronicle::bind::not_checked");

/// A note about `part`: what is not checked and when it is planned. Never an error.
pub fn not_checked_diagnostic(part: &NotChecked) -> Diagnostic {
    Diagnostic::new(NOT_CHECKED, Severity::Note, message(&part.reason))
        .with_label(Label::primary(part.loc.0.range, "not checked"))
}

fn message(reason: &NotCheckedReason) -> String {
    match reason {
        NotCheckedReason::WithClause => {
            "`WITH` queries are not checked yet (planned in M7-04)".to_owned()
        }
        NotCheckedReason::SetOperation => {
            "set operations (`UNION`, `INTERSECT`, `EXCEPT`) are not checked yet (planned in M7-04)"
                .to_owned()
        }
        NotCheckedReason::SubqueryInFrom => {
            "subqueries in `FROM` are not checked yet (planned in M7-04)".to_owned()
        }
        NotCheckedReason::SubqueryInExpression => {
            "subqueries outside `FROM` are not checked yet (planned in M7-04)".to_owned()
        }
        NotCheckedReason::StatementKind(kind) => {
            format!(
                "{} statements are not checked yet (planned in M7-08)",
                statement_word(*kind)
            )
        }
        NotCheckedReason::View => "views are not checked yet (planned in M7-05)".to_owned(),
        NotCheckedReason::ColumnExpression => {
            "expressions in a column list are not checked yet (planned in M8)".to_owned()
        }
        NotCheckedReason::DialectSyntax {
            dialect,
            construct,
            form,
        } => dialect_message(dialect, construct, *form),
        NotCheckedReason::Other => {
            "this part of the SQL is not checked yet (planned in M7-08)".to_owned()
        }
    }
}

/// "snowflake `QUALIFY` clause is not checked: the dialect declares no lowering for it". A clause
/// is named as written in SQL (`GROUP BY`); other constructs by the name the dialect declared.
fn dialect_message(dialect: &str, construct: &str, form: DialectForm) -> String {
    let (name, noun) = match form {
        DialectForm::Clause => (construct.replace('_', " ").to_uppercase(), "clause"),
        DialectForm::TableSource => (construct.to_owned(), "table source"),
        DialectForm::Statement => (construct.to_owned(), "statement"),
        DialectForm::Join => (construct.to_owned(), "join"),
        DialectForm::Expression => (construct.to_owned(), "expression"),
    };
    format!("{dialect} `{name}` {noun} is not checked: the dialect declares no lowering for it")
}

fn statement_word(kind: StatementKind) -> &'static str {
    match kind {
        StatementKind::Insert => "`INSERT`",
        StatementKind::Update => "`UPDATE`",
        StatementKind::Delete => "`DELETE`",
        StatementKind::Merge => "`MERGE`",
        StatementKind::Alter => "`ALTER`",
        StatementKind::Drop => "`DROP`",
        StatementKind::Other => "this kind of",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bind;
    use chronicle_catalog::{Completeness, InMemoryCatalog};
    use chronicle_source::FileId;

    #[test]
    fn a_not_checked_part_is_a_note_that_names_when_it_is_planned() {
        let dialect = chronicle_dialects::postgres::dialect();
        let sql = "WITH c AS (SELECT 1) SELECT * FROM c";
        let statements = chronicle_ast::lower(
            &chronicle_authoring::parse(sql, &dialect),
            dialect.name_rules(),
            FileId(0),
        );
        let catalog = InMemoryCatalog::new(Completeness::Complete);
        let model = bind(
            &statements,
            &catalog,
            dialect.name_rules(),
            dialect.words(),
            dialect.label(),
        );
        let diagnostic = not_checked_diagnostic(&model.not_checked()[0]);
        assert_eq!(diagnostic.severity, Severity::Note);
        assert_eq!(diagnostic.code.as_str(), "chronicle::bind::not_checked");
        assert!(
            diagnostic.message.contains("M7-04"),
            "{}",
            diagnostic.message
        );
    }
}
