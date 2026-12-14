# M22 Binding a project

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m22-binding-a-project)). Design: [design.md, the structures](../../rust/crates/chronicle/design.md#the-structures) and [checks](../../rust/crates/chronicle/design.md#checks). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

Binding builds the semantic model for a whole project: every table, column, CTE, subquery and `*` resolved across files in any order and across the projects it reads, with an operator tree, D10 certainty on every fact, and findings reported through one checks mechanism with fixes.

## What a user can do when it is done

```sh
chronicle --env dev                          # every unknown name across the project, with fixes
chronicle --env dev --allow unknown-column   # switch any rule, correctness included
```

```text
error[unknown-column]: `orders` has no column `amout`
 --> models/revenue.sql:3:12
  |
3 | SELECT sum(amout) FROM orders
  |            ^^^^^ not a column of `analytics.orders`
  |
 ::: models/orders.sql:1:14
  |
1 | CREATE TABLE orders (id int, amount numeric)
  |              ------ defined here
  = help: did you mean `amount`?
```

## Done when

- a dbt `target/run/` project (from 01's research) reports every unknown name with a fix, in any file order, and one root cause per cascade
- binding reads only semantic models; the binder no longer depends on `chronicle-catalog` (D29)
- every fact the semantic model holds is a D10 fact with a typed reason when unknown, and the summary ranks root causes
- every query has an operator tree, logical and unrewritten (D28)
- every finding goes through the checks mechanism, with a stable rule name and a switchable level (D8)

## Notes

- Order: 01 (research) can start at once. 02 restructures binding; 03, 05 and 09 build on it; 06 to 08 and 10 to 13 follow. 12 can start after 02.
- Carried from the deleted M7 tickets 02 to 07 and 09 to 11, and M13-03 (family switches).
- Types are M23: until then column types are names, not checked.

## Tickets

- [M22-01 Research: what a dbt build leaves in `target/run/`](issues/01-research-dbt-target-run.md)
- [M22-02 Binding reads only semantic models](issues/02-binding-reads-semantic-models.md)
- [M22-03 Project files in any order](issues/03-project-files-any-order.md)
- [M22-04 In-file session state](issues/04-in-file-session-state.md)
- [M22-05 Unknown column, qualifiers and aliases](issues/05-columns-qualifiers-aliases.md)
- [M22-06 CTEs and subqueries](issues/06-ctes-and-subqueries.md)
- [M22-07 Views and `CREATE ... AS`](issues/07-views-and-ctas.md)
- [M22-08 `*` expansion](issues/08-star-expansion.md)
- [M22-09 Certainty core](issues/09-certainty-core.md)
- [M22-10 Bind what parsed in a broken statement](issues/10-partial-binding.md)
- [M22-11 The operator tree](issues/11-operator-tree.md)
- [M22-12 Checks mechanism](issues/12-checks-mechanism.md)
- [M22-13 Upstream projects by path](issues/13-upstream-projects-by-path.md)
