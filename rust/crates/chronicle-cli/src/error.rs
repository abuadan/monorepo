//! The command line's failures (conventions.md R1, R2, R12).

use chronicle_source::{IoCause, SourceSetError};
use std::{error::Error, fmt, path::PathBuf};

/// Why a command could not do its job.
///
/// These are problems with the paths and options the user gave, not diagnostics about the SQL
/// (those are printed as they are found).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// The path is neither a file nor a directory.
    PathNotFound { path: PathBuf },
    /// `chronicle project` was given a directory; projects span files only from M21-01.
    // SCAFFOLD(M21-01): remove when M21-01 makes a project span files
    ProjectDirectory { path: PathBuf },
    /// The path holds no `.sql` file.
    NoSqlFiles { path: PathBuf },
    /// A directory could not be listed.
    ReadDirectory { path: PathBuf, source: IoCause },
    /// A SQL file could not be read.
    ReadFile { path: PathBuf, source: IoCause },
    /// Standard output or standard error could not be written, for a reason other than its reader
    /// having closed it (a full disk).
    WriteOutput { source: IoCause },
    /// `--dialect` names no registered dialect. `known` lists the registered names, in order.
    UnknownDialect { name: String, known: Vec<String> },
}

impl From<chronicle_dialects::UnknownDialect> for CliError {
    fn from(error: chronicle_dialects::UnknownDialect) -> Self {
        Self::UnknownDialect {
            name: error.name().to_owned(),
            known: error.known().to_vec(),
        }
    }
}

impl From<SourceSetError> for CliError {
    fn from(error: SourceSetError) -> Self {
        match error {
            SourceSetError::NotFound { path } => Self::PathNotFound { path },
            SourceSetError::List { path, source } => Self::ReadDirectory { path, source },
            SourceSetError::Read { path, source } => Self::ReadFile { path, source },
        }
    }
}

impl CliError {
    /// What to do next, when there is something to suggest. The binary prints it on its own
    /// `help:` line.
    #[must_use]
    pub fn help(&self) -> Option<&'static str> {
        match self {
            Self::UnknownDialect { .. } => Some(
                "to use a dialect of your own, build a binary that adds it with `Registry::with` \
                 and passes the registry to `chronicle_cli::run`",
            ),
            Self::PathNotFound { .. }
            | Self::NoSqlFiles { .. }
            | Self::ProjectDirectory { .. }
            | Self::ReadDirectory { .. }
            | Self::ReadFile { .. }
            | Self::WriteOutput { .. } => None,
        }
    }
}

/// Leaves the cause to [`Error::source`] (conventions.md R7); the binary prints both.
impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathNotFound { path } => {
                write!(f, "{}: path is not a file or directory", path.display())
            }
            Self::ProjectDirectory { path } => write!(
                f,
                "{}: `chronicle project` takes one file, not a directory yet",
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
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ReadDirectory { source, .. }
            | Self::ReadFile { source, .. }
            | Self::WriteOutput { source } => Some(&**source),
            Self::PathNotFound { .. }
            | Self::NoSqlFiles { .. }
            | Self::ProjectDirectory { .. }
            | Self::UnknownDialect { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CliError, SourceSetError};
    use std::{error::Error, io, path::PathBuf};

    #[test]
    fn display_names_the_path_and_leaves_the_cause_to_the_caller() {
        let error = CliError::from(SourceSetError::Read {
            path: PathBuf::from("q.sql"),
            source: io::Error::new(io::ErrorKind::PermissionDenied, "denied").into(),
        });
        assert_eq!(error.to_string(), "q.sql: could not read SQL file");
        assert_eq!(error.source().unwrap().to_string(), "denied");
        assert!(matches!(
            error,
            CliError::ReadFile { source, .. } if source.kind() == io::ErrorKind::PermissionDenied
        ));
    }

    #[test]
    fn the_error_is_plain_data_that_crosses_threads() {
        fn assert_plain<T: Clone + Eq + Send + Sync + 'static>() {}
        assert_plain::<CliError>();
    }
}
