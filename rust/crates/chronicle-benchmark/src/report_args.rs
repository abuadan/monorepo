//! What `corpus_report` was asked to print.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// A dialect whose own corpus `corpus_report` can print by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportDialect {
    Ansi,
    Postgres,
    Snowflake,
}

impl ReportDialect {
    pub const ALL: [Self; 3] = [Self::Ansi, Self::Postgres, Self::Snowflake];

    /// The name `--dialect` takes, which is also the name of the dialect's upstream file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ansi => "ansi",
            Self::Postgres => "postgres",
            Self::Snowflake => "snowflake",
        }
    }
}

impl FromStr for ReportDialect {
    type Err = ReportArgsError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|dialect| dialect.name() == name)
            .ok_or_else(|| ReportArgsError::UnknownDialect(name.to_owned()))
    }
}

/// The part of the report to print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportScope {
    Everything,
    Only(ReportDialect),
}

impl ReportScope {
    /// Reads the arguments after the program name: none, or `--dialect <name>`.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self, ReportArgsError> {
        let mut args = args.into_iter();
        let scope = match args.next() {
            None => return Ok(Self::Everything),
            Some(flag) if flag == "--dialect" => {
                let name = args.next().ok_or(ReportArgsError::MissingDialect)?;
                Self::Only(name.parse()?)
            }
            Some(other) => return Err(ReportArgsError::UnexpectedArgument(other)),
        };
        match args.next() {
            None => Ok(scope),
            Some(extra) => Err(ReportArgsError::UnexpectedArgument(extra)),
        }
    }
}

/// Why `corpus_report`'s arguments cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportArgsError {
    /// `--dialect` has no name after it.
    MissingDialect,
    /// The name after `--dialect` is not one of [`ReportDialect::ALL`].
    UnknownDialect(String),
    /// An argument other than one `--dialect <name>`.
    UnexpectedArgument(String),
}

impl fmt::Display for ReportArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingDialect => f.write_str("missing dialect name after --dialect")?,
            Self::UnknownDialect(name) => write!(f, "unknown dialect `{name}`")?,
            Self::UnexpectedArgument(argument) => write!(f, "unexpected argument `{argument}`")?,
        }
        f.write_str("; expected nothing or --dialect with one of ")?;
        for (index, dialect) in ReportDialect::ALL.into_iter().enumerate() {
            let separator = if index == 0 { "" } else { ", " };
            write!(f, "{separator}{}", dialect.name())?;
        }
        Ok(())
    }
}

impl Error for ReportArgsError {}

#[cfg(test)]
mod tests {
    use super::{ReportArgsError, ReportDialect, ReportScope};

    fn read(args: &[&str]) -> Result<ReportScope, ReportArgsError> {
        ReportScope::from_args(args.iter().map(|&arg| arg.to_owned()))
    }

    #[test]
    fn report_args_default_to_everything() {
        assert_eq!(read(&[]), Ok(ReportScope::Everything));
    }

    #[test]
    fn report_args_select_each_dialect_by_name() {
        for (name, dialect) in [
            ("ansi", ReportDialect::Ansi),
            ("postgres", ReportDialect::Postgres),
            ("snowflake", ReportDialect::Snowflake),
        ] {
            assert_eq!(read(&["--dialect", name]), Ok(ReportScope::Only(dialect)));
        }
    }

    #[test]
    fn report_args_say_what_is_wrong() {
        assert_eq!(read(&["--dialect"]), Err(ReportArgsError::MissingDialect));
        assert_eq!(
            read(&["--dialect", "oracle"]),
            Err(ReportArgsError::UnknownDialect("oracle".to_owned()))
        );
        assert_eq!(
            read(&["postgres"]),
            Err(ReportArgsError::UnexpectedArgument("postgres".to_owned()))
        );
        assert_eq!(
            read(&["--dialect", "postgres", "extra"]),
            Err(ReportArgsError::UnexpectedArgument("extra".to_owned()))
        );
    }

    /// The whole message of each error. A new variant does not compile until it has one here (R11).
    fn message(error: &ReportArgsError) -> &'static str {
        match error {
            ReportArgsError::MissingDialect => {
                "missing dialect name after --dialect; \
                 expected nothing or --dialect with one of ansi, postgres, snowflake"
            }
            ReportArgsError::UnknownDialect(_) => {
                "unknown dialect `x`; \
                 expected nothing or --dialect with one of ansi, postgres, snowflake"
            }
            ReportArgsError::UnexpectedArgument(_) => {
                "unexpected argument `x`; \
                 expected nothing or --dialect with one of ansi, postgres, snowflake"
            }
        }
    }

    #[test]
    fn report_args_errors_say_what_to_type() {
        for error in [
            ReportArgsError::MissingDialect,
            ReportArgsError::UnknownDialect("x".to_owned()),
            ReportArgsError::UnexpectedArgument("x".to_owned()),
        ] {
            assert_eq!(error.to_string(), message(&error));
        }
    }
}
