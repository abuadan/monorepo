use chronicle::{Dialect, SyntaxElement, SyntaxNode, parse, render_parse_errors, render_short};
use clap::Parser;
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Debug, Parser)]
#[command(
    name = "chronicle",
    about = "Parse SQL and print its concrete syntax tree"
)]
struct Args {
    /// Parse a SQL file or recursively scan a directory for .sql files.
    #[arg(long, value_name = "PATH", conflicts_with = "query")]
    compile: Option<PathBuf>,

    /// Check a SQL file, or every .sql file under a directory, and report all diagnostics with
    /// suggested fixes instead of printing the syntax tree. Exits with failure if any is found.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["compile", "query"])]
    check: Option<PathBuf>,

    /// With --check, print one `file:line:column: severity[code]: message` line per diagnostic.
    #[arg(long, requires = "check")]
    short: bool,

    /// Parse this SQL text directly.
    #[arg(long, value_name = "SQL", conflicts_with = "compile")]
    query: Option<String>,

    /// Select the lexical/grammar configuration.
    #[arg(long, default_value_t = Dialect::default())]
    dialect: Dialect,
}

fn main() -> ExitCode {
    let args = Args::parse();
    if let Some(path) = &args.check {
        return check(path, &args.dialect, args.short);
    }
    match (args.compile, args.query) {
        (Some(path), None) => match collect_sql_files(&path) {
            Ok(files) if files.is_empty() => {
                eprintln!("no .sql files found under {}", path.display());
                ExitCode::FAILURE
            }
            Ok(files) => {
                let mut failed = false;
                for file in files {
                    failed |= !process_file(&file, &args.dialect);
                }
                if failed {
                    ExitCode::FAILURE
                } else {
                    ExitCode::SUCCESS
                }
            }
            Err(error) => {
                eprintln!("{}: {error}", path.display());
                ExitCode::FAILURE
            }
        },
        (None, Some(query)) => {
            if compile_source("<query>", &query, &args.dialect) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        _ => {
            eprintln!("choose either --compile <PATH> or --query <SQL>; see --help");
            ExitCode::FAILURE
        }
    }
}

/// `chronicle --check`: every diagnostic in every file, and a one-line summary.
fn check(path: &Path, dialect: &Dialect, short: bool) -> ExitCode {
    let files = match collect_sql_files(path) {
        Ok(files) if files.is_empty() => {
            eprintln!("no .sql files found under {}", path.display());
            return ExitCode::FAILURE;
        }
        Ok(files) => files,
        Err(error) => {
            eprintln!("{}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let (mut errors, mut unreadable) = (0_usize, 0_usize);
    for file in &files {
        let name = file.display().to_string();
        let source = match fs::read_to_string(file) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("{name}: could not read SQL file: {error}");
                unreadable += 1;
                continue;
            }
        };
        if let Err(found) = parse(&source, dialect).into_result() {
            errors += found.iter().count();
            if short {
                eprint!("{}", render_short(&found, &name, &source));
            } else {
                eprint!("{}", render_parse_errors(&found, &name, &source));
            }
        }
    }
    if errors == 0 && unreadable == 0 {
        println!("checked {} file(s): no problems found", files.len());
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "checked {} file(s): {errors} error(s), {unreadable} unreadable",
            files.len()
        );
        ExitCode::FAILURE
    }
}

fn process_file(path: &Path, dialect: &Dialect) -> bool {
    match fs::read_to_string(path) {
        Ok(source) => compile_source(&path.display().to_string(), &source, dialect),
        Err(error) => {
            eprintln!("{}: could not read SQL file: {error}", path.display());
            false
        }
    }
}

fn compile_source(source_name: &str, source: &str, dialect: &Dialect) -> bool {
    println!("==> {source_name}");
    match parse(source, dialect).into_result() {
        Ok(parsed) => {
            print_tree(&parsed.syntax(), 0);
            true
        }
        Err(errors) => {
            eprint!("{}", render_parse_errors(&errors, source_name, source));
            false
        }
    }
}

fn print_tree(node: &SyntaxNode, depth: usize) {
    let indent = "  ".repeat(depth);
    println!("{indent}{:?}", node.kind());
    for child in node.children_with_tokens() {
        match child {
            SyntaxElement::Node(child_node) => print_tree(&child_node, depth + 1),
            SyntaxElement::Token(token) => println!(
                "{}{:?} {:?} {:?}",
                "  ".repeat(depth + 1),
                token.kind(),
                token.text(),
                token.text_range()
            ),
        }
    }
}

fn collect_sql_files(path: &Path) -> std::io::Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_owned()]);
    }
    if !path.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "path is not a file or directory",
        ));
    }

    let mut pending = vec![path.to_owned()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let entry_path = entry.path();
            if entry.file_type()?.is_dir() {
                pending.push(entry_path);
            } else if entry_path.extension().is_some_and(|ext| ext == "sql") {
                files.push(entry_path);
            }
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::{Args, collect_sql_files};
    use chronicle::Dialect;
    use clap::Parser;
    use std::{fs, path::Path};

    #[test]
    fn accepts_query_and_dialect_options() {
        let args = Args::try_parse_from([
            "chronicle",
            "--query",
            "SELECT x",
            "--dialect",
            "snowflake-poc",
        ])
        .unwrap();
        assert_eq!(args.query.as_deref(), Some("SELECT x"));
        assert_eq!(args.dialect, Dialect::snowflake_poc());
    }

    #[test]
    fn finds_sql_files_recursively_and_ignores_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let nested = temp.path().join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(temp.path().join("a.sql"), "SELECT 1").unwrap();
        fs::write(nested.join("b.sql"), "SELECT 2").unwrap();
        fs::write(nested.join("notes.txt"), "not SQL").unwrap();

        let files = collect_sql_files(Path::new(temp.path())).unwrap();
        assert_eq!(files.len(), 2);
        assert!(files[0].ends_with("a.sql"));
        assert!(files[1].ends_with("b.sql"));
    }
}
