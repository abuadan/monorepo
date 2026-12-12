//! What the binder reports.

use std::fmt;

use chronicle_diagnostics::{Applicability, Code, Diagnostic, Edit, Label, Suggestion};
use chronicle_source::Span;

const UNKNOWN_TABLE: Code = Code::new("chronicle::bind::unknown_table");
const TOO_MANY_NAME_PARTS: Code = Code::new("chronicle::bind::too_many_name_parts");

/// The kind of a [`BindError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindErrorKind {
    /// The catalog is complete and has no table with that name.
    UnknownTable,
    /// The name has more parts than the dialect allows.
    TooManyNameParts,
}

/// What a name with no schema was read as, when the dialect's own default schema filled it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DefaultSchema {
    /// The table as keyed, such as `public.orders` or `PUBLIC.ORDERS`.
    pub(crate) read_as: String,
    /// The default schema, folded as in the key.
    pub(crate) schema: String,
    pub(crate) dialect: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Detail {
    UnknownTable {
        /// The stored table that is close to the one written, in the form it would be written;
        /// it replaces the whole name.
        suggestion: Option<String>,
        /// Set when the name had no schema and the dialect's default schema was used.
        default_schema: Option<DefaultSchema>,
    },
    TooManyNameParts {
        parts: usize,
        allowed: u8,
        dialect: String,
    },
}

/// A problem found while binding a table reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindError {
    span: Span,
    name: String,
    detail: Detail,
}

impl BindError {
    pub(crate) fn unknown_table(
        span: Span,
        name: String,
        suggestion: Option<String>,
        default_schema: Option<DefaultSchema>,
    ) -> Self {
        BindError {
            span,
            name,
            detail: Detail::UnknownTable {
                suggestion,
                default_schema,
            },
        }
    }

    pub(crate) fn too_many_name_parts(
        span: Span,
        name: String,
        parts: usize,
        allowed: u8,
        dialect: &str,
    ) -> Self {
        BindError {
            span,
            name,
            detail: Detail::TooManyNameParts {
                parts,
                allowed,
                dialect: dialect.to_owned(),
            },
        }
    }

    /// Which problem this is.
    pub fn kind(&self) -> BindErrorKind {
        match self.detail {
            Detail::UnknownTable { .. } => BindErrorKind::UnknownTable,
            Detail::TooManyNameParts { .. } => BindErrorKind::TooManyNameParts,
        }
    }

    /// The name, exactly (no surrounding whitespace or comments).
    pub fn span(&self) -> Span {
        self.span
    }

    /// The name as written: parts joined with `.`, a quoted part wrapped in `"` with inner `"`
    /// doubled.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The stored table that is close to the one written, for an unknown table, as it would be
    /// written: as many levels as the name had, plus more until it reads back as that table, each
    /// part as the definition spelled it, quoted only where it must be.
    pub fn suggestion(&self) -> Option<&str> {
        match &self.detail {
            Detail::UnknownTable { suggestion, .. } => suggestion.as_deref(),
            Detail::TooManyNameParts { .. } => None,
        }
    }

    /// For an unknown table whose name had no schema, a sentence saying which default schema the
    /// dialect used to read it, such as "`orders` was read as `PUBLIC.ORDERS`; snowflake uses
    /// schema `PUBLIC` when a name has none". The name is read as written, so a reader who
    /// created the table elsewhere can see why it was not found.
    pub fn default_schema_note(&self) -> Option<String> {
        match &self.detail {
            Detail::UnknownTable {
                default_schema: Some(used),
                ..
            } => Some(format!(
                "`{}` was read as `{}`; {} uses schema `{}` when a name has none",
                self.name, used.read_as, used.dialect, used.schema
            )),
            Detail::UnknownTable {
                default_schema: None,
                ..
            }
            | Detail::TooManyNameParts { .. } => None,
        }
    }

    /// This error as a diagnostic for rendering.
    pub fn to_diagnostic(&self) -> Diagnostic {
        match &self.detail {
            Detail::UnknownTable { suggestion, .. } => {
                let mut diagnostic = Diagnostic::error(UNKNOWN_TABLE, self.to_string())
                    .with_label(Label::primary(self.span.range, "not in the catalog"));
                if let Some(note) = self.default_schema_note() {
                    diagnostic = diagnostic.with_note(note);
                }
                match suggestion {
                    Some(best) => diagnostic.with_suggestion(Suggestion::new(
                        format!("did you mean `{best}`?"),
                        Applicability::MaybeIncorrect,
                        [Edit::replace(self.span.range, best.as_str())],
                    )),
                    None => diagnostic,
                }
            }
            Detail::TooManyNameParts { allowed, .. } => {
                Diagnostic::error(TOO_MANY_NAME_PARTS, self.to_string()).with_label(Label::primary(
                    self.span.range,
                    format!("at most {allowed} parts"),
                ))
            }
        }
    }
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.detail {
            Detail::UnknownTable { .. } => write!(f, "no table named `{}`", self.name),
            Detail::TooManyNameParts {
                parts,
                allowed,
                dialect,
            } => write!(
                f,
                "`{}` has {parts} parts; {dialect} allows at most {allowed}",
                self.name
            ),
        }
    }
}

impl std::error::Error for BindError {}
