//! The command line's failures (conventions.md R1, R2, R12).

use chronicle_source::SourceSetError;
use std::{fmt, io, path::PathBuf};

/// Why a command could not do its job.
///
/// These are problems with the paths and options the user gave, not diagnostics about the SQL
/// (those are printed as they are found, and make the exit code non-zero).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// Neither `--compile` nor `--query` (nor `--check`) was given.
    NoInput,
    /// The path is neither a file nor a directory.
    PathNotFound { path: PathBuf },
    /// `--project` was given a directory; projects span files only from M21-01.
    // SCAFFOLD(M21-01): remove when M21-01 makes a project span files
    ProjectDirectory { path: PathBuf },
    /// The path holds no `.sql` file.
    NoSqlFiles { path: PathBuf },
    /// A directory could not be listed.
    ReadDirectory {
        path: PathBuf,
        kind: io::ErrorKind,
        reason: String,
    },
    /// A SQL file could not be read.
    ReadFile {
        path: PathBuf,
        kind: io::ErrorKind,
        reason: String,
    },
    /// Standard output or standard error could not be written, for a reason other than its reader
    /// having closed it (a full disk).
    WriteOutput { kind: io::ErrorKind, reason: String },
    /// `--dialect` names no registered dialect. `known` lists the registered names, in order.
    UnknownDialect { name: String, known: Vec<String> },
    /// The binary registered a dialect under a name its registry already held.
    DuplicateDialect { name: String },
}

/// Where to start when the dialect you need is not built in.
const EXAMPLE_DIALECT: &str = "rust/crates/chronicle-dialects/src/sqlite.rs";

impl From<chronicle_dialects::UnknownDialect> for CliError {
    fn from(error: chronicle_dialects::UnknownDialect) -> Self {
        Self::UnknownDialect {
            name: error.name().to_owned(),
            known: error.known().to_vec(),
        }
    }
}

impl From<chronicle_dialects::DuplicateDialect> for CliError {
    fn from(error: chronicle_dialects::DuplicateDialect) -> Self {
        Self::DuplicateDialect {
            name: error.name().to_owned(),
        }
    }
}

impl From<SourceSetError> for CliError {
    fn from(error: SourceSetError) -> Self {
        match error {
            SourceSetError::NotFound { path } => Self::PathNotFound { path },
            SourceSetError::List { path, kind, reason } => {
                Self::ReadDirectory { path, kind, reason }
            }
            SourceSetError::Read { path, kind, reason } => Self::ReadFile { path, kind, reason },
        }
    }
}

impl CliError {
    /// The operating system's explanation, when there is one. `Display` does not include it
    /// (conventions.md R7); the binary appends it when printing.
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::ReadDirectory { reason, .. }
            | Self::ReadFile { reason, .. }
            | Self::WriteOutput { reason, .. } => Some(reason),
            Self::NoInput
            | Self::PathNotFound { .. }
            | Self::NoSqlFiles { .. }
            | Self::ProjectDirectory { .. }
            | Self::UnknownDialect { .. }
            | Self::DuplicateDialect { .. } => None,
        }
    }

    /// What to do next, when there is something to suggest. The binary prints it on its own
    /// `help:` line.
    #[must_use]
    pub fn help(&self) -> Option<String> {
        match self {
            Self::UnknownDialect { .. } => Some(format!(
                "to define your own dialect, start from the example in {EXAMPLE_DIALECT}"
            )),
            Self::NoInput
            | Self::PathNotFound { .. }
            | Self::NoSqlFiles { .. }
            | Self::ProjectDirectory { .. }
            | Self::ReadDirectory { .. }
            | Self::ReadFile { .. }
            | Self::WriteOutput { .. }
            | Self::DuplicateDialect { .. } => None,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoInput => {
                f.write_str("choose either --compile <PATH> or --query <SQL>; see --help")
            }
            Self::PathNotFound { path } => {
                write!(f, "{}: path is not a file or directory", path.display())
            }
            Self::ProjectDirectory { path } => write!(
                f,
                "{}: --project takes one file or SQL text, not a directory yet",
                path.display()
            ),
            Self::NoSqlFiles { path } => write!(f, "no .sql files found under {}", path.display()),
            Self::ReadDirectory { path, .. } => {
                write!(f, "{}: could not read directory", path.display())
            }
            Self::ReadFile { path, .. } => {
                write!(f, "{}: could not read SQL file", path.display())
            }
            Self::WriteOutput { .. } => f.write_str("could not write the output"),
            Self::UnknownDialect { name, known } => write!(
                f,
                "unknown dialect `{name}`; expected one of: {}",
                known.join(", ")
            ),
            Self::DuplicateDialect { name } => {
                write!(f, "a dialect named `{name}` is already registered")
            }
        }
    }
}

impl std::error::Error for CliError {}

#[cfg(test)]
mod tests {
    use super::{CliError, SourceSetError};
    use std::{io, path::PathBuf};

    #[test]
    fn display_names_the_path_and_leaves_the_cause_to_the_caller() {
        let error = CliError::from(SourceSetError::Read {
            path: PathBuf::from("q.sql"),
            kind: io::ErrorKind::PermissionDenied,
            reason: "permission denied".to_owned(),
        });
        assert_eq!(error.to_string(), "q.sql: could not read SQL file");
        assert!(error.reason().is_some());
        assert!(matches!(
            error,
            CliError::ReadFile {
                kind: io::ErrorKind::PermissionDenied,
                ..
            }
        ));
    }
}
