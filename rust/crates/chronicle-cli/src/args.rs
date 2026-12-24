//! The command line's grammar.
//!
//! Every option belongs to a subcommand. The command with no subcommand is a usage error until
//! M21 gives it a meaning (`chronicle --env dev`).

use clap::{
    ArgMatches, Args, Command as Clap, FromArgMatches, Parser, Subcommand, error::ErrorKind,
};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "chronicle",
    about = "Check SQL before it runs",
    after_help = "Exit codes:
  0  no problems, or only constructs that are not supported yet
  1  problems in the SQL
  2  the command could not do its whole job: a usage error, an unknown dialect,
     or a path that could not be read, whatever else was found"
)]
pub(crate) struct CommandLine {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Report every syntax error, with suggested fixes
    Check(CheckArgs),
    /// Print the concrete syntax tree
    Parse(ParseArgs),
    /// Report syntax errors and unknown tables
    Project(ProjectArgs),
}

impl Command {
    /// The name `--dialect` gave.
    pub(crate) fn dialect(&self) -> &str {
        let (Self::Check(CheckArgs { dialect, .. })
        | Self::Parse(ParseArgs { dialect, .. })
        | Self::Project(ProjectArgs { dialect, .. })) = self;
        &dialect.name
    }
}

#[derive(Debug, Args)]
pub(crate) struct CheckArgs {
    #[command(flatten)]
    pub(crate) input: CheckInput,

    /// Print one `file:line:column: severity[code]: message` line per problem
    #[arg(long)]
    pub(crate) short: bool,

    #[command(flatten)]
    dialect: DialectArg,
}

/// What `check` reads: the text if there is one, else the paths.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub(crate) struct CheckInput {
    /// SQL files, and directories to search for .sql files
    #[arg(value_name = "PATH")]
    pub(crate) paths: Vec<PathBuf>,

    /// Read this SQL instead of a path
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    pub(crate) sql: Option<String>,
}

#[derive(Debug, Args)]
pub(crate) struct ParseArgs {
    #[command(flatten)]
    pub(crate) input: Input,

    #[command(flatten)]
    dialect: DialectArg,
}

#[derive(Debug, Args)]
pub(crate) struct ProjectArgs {
    #[command(flatten)]
    pub(crate) input: Input,

    #[command(flatten)]
    dialect: DialectArg,
}

#[derive(Debug, Args)]
struct DialectArg {
    /// The SQL dialect, such as `postgres`; an unknown name lists the ones there are
    #[arg(long = "dialect", value_name = "NAME", default_value = "ansi")]
    name: String,
}

/// What a command reads: one path, or the text of `--sql`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
    Path(PathBuf),
    Sql(String),
}

/// [`Input`] as clap declares it. The group lets exactly one of the two through.
#[derive(Debug, Args)]
#[group(id = "input", required = true, multiple = false)]
struct InputArgs {
    /// A SQL file; `parse` also searches a directory for .sql files
    #[arg(value_name = "PATH")]
    path: Option<PathBuf>,

    /// Read this SQL instead of a path
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    sql: Option<String>,
}

impl FromArgMatches for Input {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let InputArgs { path, sql } = InputArgs::from_arg_matches(matches)?;
        path.map(Self::Path)
            .or(sql.map(Self::Sql))
            .ok_or_else(|| clap::Error::new(ErrorKind::MissingRequiredArgument))
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl Args for Input {
    fn augment_args(command: Clap) -> Clap {
        InputArgs::augment_args(command)
    }

    fn augment_args_for_update(command: Clap) -> Clap {
        InputArgs::augment_args_for_update(command)
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, CommandLine, Input};
    use clap::{CommandFactory, Parser};
    use std::path::PathBuf;

    #[test]
    fn the_command_line_is_well_formed() {
        CommandLine::command().debug_assert();
    }

    #[test]
    fn an_input_is_a_path_or_text() {
        for (args, expected) in [
            (
                ["parse", "a b.sql"].as_slice(),
                Input::Path(PathBuf::from("a b.sql")),
            ),
            (
                &["parse", "--sql", "SELECT"],
                Input::Sql("SELECT".to_owned()),
            ),
        ] {
            let line = ["chronicle"].iter().chain(args);
            let Command::Parse(parse) = CommandLine::try_parse_from(line).unwrap().command else {
                panic!("{args:?} is not `parse`");
            };
            assert_eq!(parse.input, expected);
        }
    }

    #[test]
    fn the_dialect_is_the_commands_and_defaults_to_ansi() {
        for (args, expected) in [
            (["chronicle", "check", "a.sql"].as_slice(), "ansi"),
            (
                &["chronicle", "project", "a.sql", "--dialect", "sqlite"],
                "sqlite",
            ),
        ] {
            let line = CommandLine::try_parse_from(args).unwrap();
            assert_eq!(line.command.dialect(), expected);
        }
    }
}
