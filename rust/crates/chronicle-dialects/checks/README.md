# Checking a dialect against its database

These commands find SQL that a dialect accepts and its database rejects, and operators that the two group differently (D74, D86). They are run by hand while a dialect is developed. No test and no build runs the comparison, and nothing it needs is in this repository or downloaded by them.

| Command | Compares | With |
|---|---|---|
| `postgres` | the `postgres` dialect | PostgreSQL's published grammar: `gram.y` as tables made by `bison`, and `kwlist.h`. No PostgreSQL code runs |
| `sqlite` | the `sqlite` dialect | the SQLite that Bazel's Python has, which compiles each statement and does not run it |

Snowflake publishes neither, so nothing checks that dialect.

## Run them

Bazel supplies Python, the packages and `verdicts`, the program that prints what a dialect makes of many statements. For Postgres `bison` must be installed (`--bison` names another one): it is the program PostgreSQL itself makes its parser with, and here it makes the tables that say what `gram.y` accepts. `-c opt` builds Chronicle optimised, without which a command takes four times as long. Give the commands the database's files, from its source release:

```sh
bazel run -c opt //rust/crates/chronicle-dialects/checks -- postgres path/to/gram.y path/to/kwlist.h
bazel run -c opt //rust/crates/chronicle-dialects/checks -- sqlite [path/to/parse.y]
```

These files are the database's own source, read as text: `gram.y` and `parse.y` are its grammar, `kwlist.h` its keywords. In PostgreSQL's source they are `src/backend/parser/gram.y` and `src/include/parser/kwlist.h`; the reference is release 19. SQLite's `src/parse.y` is optional: with it, statements are made from the grammar too. Each command takes under a minute, with several processes. `--seed` makes other statements, `--examples` shows more of each cause, and `--help` lists the rest.

## Work on them

This is a Python package, `dialect_checks`, with its code in `src/` and its tests in `tests/`:

```sh
bazel run //python:venv                                                        # .venv in the repository's root, for your editor
bazel test //rust/crates/chronicle-dialects/checks/...                         # the tests, and the types (ty)
bazel run //bazel/tools/lint:ruff -- check "$PWD/rust/crates/chronicle-dialects/checks"
bazel run //python:requirements.all                                            # after a change of the dependencies
```

Its dependencies are in `pyproject.toml`, and uv locks them with the rest of the monorepo's in `python/requirements.lock`. Its tests run no database. Some are properties, tried by Hypothesis on the same inputs in every build; `--test_env=EXAMPLES=20000` tries that many new ones.

## What is tried

- the statements of the corpora, of the dialect's fixture and of its two lists
- those that the dialect accepts, each with one token removed, repeated, swapped, replaced or added
- Postgres: every keyword in every place where a name can stand
- SQLite: random statements of its grammar, and the same with a mistake
- random expressions, whose grouping is compared with the reductions of the grammar (Postgres) or by evaluating the expression with and without the brackets (SQLite)

## What to do with a finding

Each is printed under its cause, shortest first. Put it right, and add an example to `tests/lists/<dialect>_rejected.sql`. If that belongs to another ticket, add an example to `tests/lists/<dialect>_accepted_wrongly.sql`, with the ticket and the cause above it. `tests/lists.rs` reads both, without a database, and fails when an entry of the second is put right, so that it moves to the first.

`postgres` also counts valid statements that the dialect does not read. Those are gaps, not mistakes of the check: the tickets for new syntax list them.

## Limits

- Postgres's grammar accepts some statements that the server rejects later (`VALUES (DEFAULT)`), so a statement it accepts is not always valid.
- When SQLite reports another error before a syntax error, `sqlite` makes the missing table or adds a bracket to see how far the parser got. What still cannot be told is not reported.
