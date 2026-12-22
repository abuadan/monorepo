//! The dialects a command line can select by name.

use chronicle_authoring::Dialect;
use std::{error::Error, fmt};

/// Dialects by name, in the order they were registered. The command line's `--dialect NAME` looks
/// names up here.
#[derive(Debug, Clone)]
pub struct Registry {
    dialects: Vec<Dialect>,
}

impl Registry {
    /// Chronicle's built-in dialects.
    pub fn builtin() -> Self {
        Self {
            dialects: vec![
                crate::ansi::dialect(),
                crate::postgres::dialect(),
                crate::snowflake::dialect(),
                crate::sqlite::dialect(),
            ],
        }
    }

    /// The registry with `dialect` added after those already in it, for a binary that offers
    /// dialects of its own. A name that is already registered, ignoring ASCII case, is refused.
    /// Add a second with `and_then`: `.with(a).and_then(|registry| registry.with(b))`.
    pub fn with(mut self, dialect: Dialect) -> Result<Self, DuplicateDialect> {
        if self.get(dialect.name()).is_ok() {
            return Err(DuplicateDialect {
                name: dialect.name().to_owned(),
            });
        }
        self.dialects.push(dialect);
        Ok(self)
    }

    /// The dialect called `name`, ignoring ASCII case.
    pub fn get(&self, name: &str) -> Result<Dialect, UnknownDialect> {
        self.dialects
            .iter()
            .find(|dialect| dialect.name().eq_ignore_ascii_case(name))
            .cloned()
            .ok_or_else(|| UnknownDialect {
                name: name.to_owned(),
                known: self.names().map(str::to_owned).collect(),
            })
    }

    /// The registered names, in registration order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.dialects.iter().map(Dialect::name)
    }
}

/// No registered dialect has the name asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct UnknownDialect {
    name: String,
    known: Vec<String>,
}

impl UnknownDialect {
    /// The name that was asked for.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The names the registry does know, in registration order.
    pub fn known(&self) -> &[String] {
        &self.known
    }
}

impl fmt::Display for UnknownDialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown dialect `{}`; expected one of: {}",
            self.name,
            self.known.join(", ")
        )
    }
}

impl Error for UnknownDialect {}

/// So that `chronicle_cli::run` takes `Registry::builtin()` and the outcome of [`Registry::with`]
/// alike, and a binary with its own dialect needs no error handling of its own.
impl From<Registry> for Result<Registry, DuplicateDialect> {
    fn from(registry: Registry) -> Self {
        Ok(registry)
    }
}

/// A dialect was registered under a name the registry already holds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct DuplicateDialect {
    name: String,
}

impl DuplicateDialect {
    /// The name of the dialect that was refused.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for DuplicateDialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a dialect named `{}` is already registered", self.name)
    }
}

impl Error for DuplicateDialect {}
