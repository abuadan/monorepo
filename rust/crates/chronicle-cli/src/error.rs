//! The command line's failures (conventions.md R1, R2, R12).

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
}

impl CliError {
    pub(crate) fn read_directory(path: PathBuf, error: &io::Error) -> Self {
        Self::ReadDirectory {
            path,
            kind: error.kind(),
            reason: error.to_string(),
        }
    }

    pub(crate) fn read_file(path: PathBuf, error: &io::Error) -> Self {
        Self::ReadFile {
            path,
            kind: error.kind(),
            reason: error.to_string(),
        }
    }

    /// The operating system's explanation, when there is one. `Display` does not include it
    /// (conventions.md R7); the binary appends it when printing.
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::ReadDirectory { reason, .. } | Self::ReadFile { reason, .. } => Some(reason),
            Self::NoInput | Self::PathNotFound { .. } | Self::NoSqlFiles { .. } => None,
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
            Self::NoSqlFiles { path } => write!(f, "no .sql files found under {}", path.display()),
            Self::ReadDirectory { path, .. } => {
                write!(f, "{}: could not read directory", path.display())
            }
            Self::ReadFile { path, .. } => {
                write!(f, "{}: could not read SQL file", path.display())
            }
        }
    }
}

impl std::error::Error for CliError {}

#[cfg(test)]
mod tests {
    use super::CliError;
    use std::{io, path::PathBuf};

    #[test]
    fn display_names_the_path_and_leaves_the_cause_to_the_caller() {
        let error = CliError::read_file(
            PathBuf::from("q.sql"),
            &io::Error::from(io::ErrorKind::PermissionDenied),
        );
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
