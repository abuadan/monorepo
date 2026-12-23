//! What the binder reports.

use std::fmt;

use chronicle_diagnostics::{Applicability, Code, Diagnostic, Edit, Label, Suggestion};
use chronicle_language::DialectLabel;
use chronicle_source::Span;

const UNKNOWN_TABLE: Code = Code::new("chronicle::bind::unknown_table");
const TOO_MANY_NAME_PARTS: Code = Code::new("chronicle::bind::too_many_name_parts");
const EMPTY_NAME_PART: Code = Code::new("chronicle::bind::empty_name_part");

/// The kind of a [`BindError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindErrorKind {
    /// The catalog is complete and has no table with that name.
    UnknownTable,
    /// The name has more parts than the dialect allows.
    TooManyNameParts,
    /// A quoted path has nothing before, after or between its dots: `` `a..b` ``.
    EmptyNamePart,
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

/// Other tables with the written table's name, for an unknown table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SameName {
    /// The catalog lists its tables; these have the same name (may be empty), each written as a
    /// suggestion would be, in key order, one per key.
    Listed(Vec<String>),
    /// The catalog does not list its tables, so none were looked for.
    NotListed,
}

/// What the binder found to say about an unknown table besides the name itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Alternatives {
    /// The stored table close to the one written, as it would be written.
    pub(crate) suggestion: Option<String>,
    /// Similar or same-named tables that no spelling in the dialect can name, as stored.
    pub(crate) cannot_be_written: Vec<String>,
    pub(crate) same_name: SameName,
    /// The reference's last name part as written, for the same-name notes.
    pub(crate) last_part: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Detail {
    UnknownTable {
        alternatives: Alternatives,
        /// Set when the name had no schema and the dialect's default schema was used.
        default_schema: Option<DefaultSchema>,
    },
    TooManyNameParts {
        parts: usize,
        allowed: u8,
        dialect: String,
    },
    EmptyNamePart,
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
        alternatives: Alternatives,
        default_schema: Option<DefaultSchema>,
    ) -> Self {
        BindError {
            span,
            name,
            detail: Detail::UnknownTable {
                alternatives,
                default_schema,
            },
        }
    }

    pub(crate) fn too_many_name_parts(
        span: Span,
        name: String,
        parts: usize,
        allowed: u8,
        dialect: &DialectLabel,
    ) -> Self {
        BindError {
            span,
            name,
            detail: Detail::TooManyNameParts {
                parts,
                allowed,
                dialect: dialect.to_string(),
            },
        }
    }

    pub(crate) fn empty_name_part(span: Span, name: String) -> Self {
        BindError {
            span,
            name,
            detail: Detail::EmptyNamePart,
        }
    }

    /// Which problem this is.
    pub fn kind(&self) -> BindErrorKind {
        match self.detail {
            Detail::UnknownTable { .. } => BindErrorKind::UnknownTable,
            Detail::TooManyNameParts { .. } => BindErrorKind::TooManyNameParts,
            Detail::EmptyNamePart => BindErrorKind::EmptyNamePart,
        }
    }

    /// The name, exactly (no surrounding whitespace or comments).
    pub fn span(&self) -> Span {
        self.span
    }

    /// The name as written in the source: its tokens without whitespace or comments, quotes
    /// included (`[my tabl]`, `"a""b"`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The stored table that is close to the one written, for an unknown table, as it would be
    /// written: as many levels as the name had, plus more until it reads back as that table, each
    /// part as the definition spelled it, quoted only where it must be.
    pub fn suggestion(&self) -> Option<&str> {
        match &self.detail {
            Detail::UnknownTable { alternatives, .. } => alternatives.suggestion.as_deref(),
            Detail::TooManyNameParts { .. } | Detail::EmptyNamePart => None,
        }
    }

    /// Other tables with the written table's name, for an unknown table; `None` for any other
    /// error. Tables that no spelling in the dialect can name are not here; they are reported in
    /// the diagnostic's notes.
    pub fn same_name(&self) -> Option<&SameName> {
        match &self.detail {
            Detail::UnknownTable { alternatives, .. } => Some(&alternatives.same_name),
            Detail::TooManyNameParts { .. } | Detail::EmptyNamePart => None,
        }
    }

    /// The notes about other tables: those with the same name, then similar ones that cannot be
    /// written in this dialect.
    fn alternative_notes(&self) -> Vec<String> {
        let Detail::UnknownTable { alternatives, .. } = &self.detail else {
            return Vec::new();
        };
        let last = &alternatives.last_part;
        let mut notes = Vec::new();
        match &alternatives.same_name {
            SameName::Listed(tables) => match tables.as_slice() {
                [] => {}
                [only] => notes.push(format!("a table named `{last}` exists as `{only}`.")),
                several => notes.push(format!(
                    "a table named `{last}` is defined in {} places: {}. Tables that share a \
                     name across schemas are easy to confuse; give them distinct names or \
                     always write them fully qualified.",
                    several.len(),
                    several
                        .iter()
                        .map(|table| format!("`{table}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            },
            SameName::NotListed => notes.push(format!(
                "the catalog does not list its tables, so other tables named `{last}` were not \
                 looked for."
            )),
        }
        notes.extend(alternatives.cannot_be_written.iter().map(|table| {
            format!(
                "a similar table `{table}` exists, but its name cannot be written in this dialect."
            )
        }));
        notes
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
            | Detail::TooManyNameParts { .. }
            | Detail::EmptyNamePart => None,
        }
    }

    /// This error as a diagnostic for rendering.
    pub fn to_diagnostic(&self) -> Diagnostic {
        match &self.detail {
            Detail::UnknownTable { alternatives, .. } => {
                let mut diagnostic = Diagnostic::error(UNKNOWN_TABLE, self.to_string())
                    .with_label(Label::primary(self.span.range, "not in the catalog"));
                if let Some(note) = self.default_schema_note() {
                    diagnostic = diagnostic.with_note(note);
                }
                for note in self.alternative_notes() {
                    diagnostic = diagnostic.with_note(note);
                }
                match &alternatives.suggestion {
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
            Detail::EmptyNamePart => Diagnostic::error(EMPTY_NAME_PART, self.to_string())
                .with_label(Label::primary(
                    self.span.range,
                    "a dot with no name beside it",
                )),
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
            Detail::EmptyNamePart => write!(f, "`{}` has an empty part", self.name),
        }
    }
}

impl std::error::Error for BindError {}
