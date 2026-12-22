//! The `chronicle` binary. All behaviour lives in [`chronicle_cli`]; this only starts it, with
//! the built-in dialects.

fn main() -> std::process::ExitCode {
    chronicle_cli::run(chronicle_dialects::Registry::builtin())
}
