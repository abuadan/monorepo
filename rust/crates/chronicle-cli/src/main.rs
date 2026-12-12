//! The `chronicle` binary. All behaviour lives in [`chronicle_cli`]; this only starts it.

fn main() -> std::process::ExitCode {
    chronicle_cli::run()
}
