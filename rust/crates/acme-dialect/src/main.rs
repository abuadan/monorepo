//! `chronicle` with the `acme` dialect added: all a user writes to run their own dialect.

use chronicle::dialects::{DuplicateDialect, Registry};
use std::process::ExitCode;

fn main() -> Result<ExitCode, DuplicateDialect> {
    let registry = Registry::builtin().with(acme_dialect::dialect())?;
    Ok(chronicle_cli::run(registry))
}
