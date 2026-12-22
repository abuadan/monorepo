//! `chronicle` with the `acme` dialect added: all a user writes to run their own dialect.

fn main() -> std::process::ExitCode {
    chronicle_cli::run(chronicle::dialects::Registry::builtin().with(acme_dialect::dialect()))
}
