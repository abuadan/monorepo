# Checking a dialect against its database

These scripts find SQL that a dialect accepts and its database rejects, and operators that the two group differently (D74, D86). They are run by hand while a dialect is developed. No test and no build runs them, and nothing they need is in this repository or downloaded by them.

| Script | Compares | With |
|---|---|---|
| `postgres.py` | the `postgres` dialect | PostgreSQL's published grammar: `gram.y` as tables made by `bison`, and `kwlist.h`. No PostgreSQL code runs |
| `sqlite.py` | the `sqlite` dialect | the SQLite that Python has, which compiles each statement and does not run it |

Snowflake publishes neither, so nothing checks that dialect.

## Run them

They need Python 3.9 or later and, for Postgres, `bison`. Build the program that prints what a dialect makes of many statements, then give the scripts the database's files, from its source release:

```sh
cd rust
cargo build --release --locked -p chronicle-benchmark --bin verdicts
python3 crates/chronicle-dialects/checks/postgres.py path/to/gram.y path/to/kwlist.h
python3 crates/chronicle-dialects/checks/sqlite.py [path/to/parse.y]
```

In PostgreSQL's source the two files are `src/backend/parser/gram.y` and `src/include/parser/kwlist.h`; the reference is release 19. SQLite's `src/parse.y` is optional: with it, statements are made from the grammar too. Each takes under a minute, with several processes. `--seed` makes other statements, `--examples` shows more of each cause, and `--help` lists the rest.

## What is tried

- the statements of the corpora, of the dialect's fixture and of its two lists
- those that the dialect accepts, each with one token removed, repeated, swapped, replaced or added
- Postgres: every keyword in every place where a name can stand
- SQLite: random statements of its grammar, and the same with a mistake
- random expressions, whose grouping is compared with the reductions of the grammar (Postgres) or by evaluating the expression with and without the brackets (SQLite)

## What to do with a finding

Each is printed under its cause, shortest first. Put it right, and add an example to `tests/lists/<dialect>_rejected.sql`. If that belongs to another ticket, add an example to `tests/lists/<dialect>_accepted_wrongly.sql`, with the ticket and the cause above it. `tests/lists.rs` reads both, without a database, and fails when an entry of the second is put right, so that it moves to the first.

`postgres.py` also counts valid statements that the dialect does not read. Those are gaps, not mistakes of the check: the tickets for new syntax list them.

## Limits

- Postgres's grammar accepts some statements that the server rejects later (`VALUES (DEFAULT)`), so a statement it accepts is not always valid.
- When SQLite reports another error before a syntax error, `sqlite.py` makes the missing table or adds a bracket to see how far the parser got. What still cannot be told is not reported.
