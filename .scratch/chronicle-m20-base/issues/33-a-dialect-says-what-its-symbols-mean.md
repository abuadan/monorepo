# M20-33 A dialect says what its symbols mean, where they differ

Type: task
Status: open
Blocked by: none

## Goal

A dialect can say that one of its operators means something other than usual, and lowering follows it (D21, D73).

Today a dialect declares how an operator is written and how tightly it binds. What it means is decided by `BinaryOp::written` and its neighbours in `chronicle-ast/src/lower/expr.rs`, from the spelling, the same for every dialect. That is right for nearly every operator (`+` adds everywhere), but a dialect cannot say otherwise:

- **A meaning is lost.** In SQLite `a IS b` is `a IS NOT DISTINCT FROM b`. Chronicle keeps it as an operator only SQLite has, named `IS`, so nothing above lowering can read it. `what_sqlite_reads_its_own_way_has_a_place` in `chronicle/tests/ast/queries.rs` pins this.
- **A meaning would be wrong.** In MySQL `||` is `OR` under the default settings. A MySQL dialect would lower `a || b` to a text join, with no error.

## Slice

With `--dialect sqlite`, `a IS b` and `a IS NOT DISTINCT FROM b` lower to the same expression. A test dialect that says `||` means "or" lowers `a || b` to the same expression as `a OR b`; with `ansi` it stays a text join.

```rust
Operator::infix(Symbol::Plus)                                         // usual: it adds
Operator::infix(Symbol::Concat).means(InfixMeaning::Or)               // MySQL
Operator::infix(Keyword::Is).means(InfixMeaning::IsNotDistinctFrom)   // SQLite
```

## Touches

- `chronicle-parser`, `operators.rs`: `InfixMeaning`, `PrefixMeaning` and `PostfixMeaning`, and `Operator::means`, which a dialect calls only where its meaning differs from the usual one. A meaning for the wrong place (a prefix meaning on an infix operator) is an error when the dialect is built. The types name no SQL word, so the parser still holds none (D90)
- the usual meanings stay in `chronicle-ast`, as one list from an operator's place and form to its meaning, made of what `BinaryOp::written`, `Lowerer::prefix`, `postfix` and `Lowerer::infix` hold today
- lowering asks one function for an operator's meaning: what the dialect states, or else the usual one, or else the operator is the dialect's own (`BinaryOp::Dialect` and its like), as today. A core node a hook builds is asked the same way, so SQLite's `IS NULL`, which `IsTest` reads and no operator table holds, keeps its usual meaning
- set operators: `.set_operator_meaning(word, ..)`, beside `.operator_quantifiers(word, ..)`, so that a dialect's `MINUS` can be `EXCEPT`
- whether two operators share a level is asked by the form that was written, not by the meaning, because two spellings of one meaning can sit on different levels. This is so in `Lowerer::join_one_chain`, and in `Lowerer::on_one_level` for set operators, which takes the first word with the same meaning
- `sqlite.rs` states the meanings of `IS` and `IS NOT`. No other built-in dialect states any

## Notes

- A forgotten meaning is not caught: a MySQL dialect without its `||` line lowers it to a text join. Making every dialect state every operator would catch it, and was refused as too much repetition; a dialect tests what it reads differently.
- A meaning says which operator it is, not what it does to types. Whether `/` drops the remainder of two whole numbers depends on their types, so it belongs to the operator's signatures (D11, M23).
- Before 32, which adds operators to Postgres, some of them another spelling of a usual meaning (`a ISNULL`).

## Done when

Tests first (conventions.md).

- both halves of the slice, tested on the lowered expression
- in SQLite, `a IS NOT b` lowers as `a IS DISTINCT FROM b`, and `a IS NULL` still lowers to the null test
- a test dialect puts two spellings of one meaning on different levels, and a bracketed chain of both keeps its grouping; the same for two set operators
- a test dialect's `MINUS` lowers to `EXCEPT`
- an operator that is not in the usual list and has no stated meaning is still the dialect's own
- a meaning for the wrong place fails the dialect's build
- snapshots change only for SQLite's `IS` and `IS NOT`, each shown to the user first; parsing, corpus lists and messages are unchanged

## Out of scope

- what a dialect's own node kinds mean: `LowerHook` (07)
- operators with three operands (`BETWEEN`, `LIKE .. ESCAPE`): no dialect we know reads them differently
- a variant of another dialect that changes an operator it inherits: declaring it again is `DuplicateOperator` today
- meanings that depend on a setting, such as MySQL's `PIPES_AS_CONCAT`: no dialect has such a setting yet
- types, signatures and the functions behind operators (M23)

## Docs

- design.md "Operator precedence" (an operator has its usual meaning unless the dialect says otherwise), and the table of a dialect's parts (a stated operator meaning is data in the `Syntax`)
- roadmap.md, "Where the code differs from the decisions": the row for this ticket goes

## Comments

- 24 December 2026: a first draft made every dialect state the meaning of every operator. The user refused it (no dialect should have to say that plus is plus) and approved the wording now in D73.
