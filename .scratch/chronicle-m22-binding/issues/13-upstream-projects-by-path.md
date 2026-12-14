# M22-13 Upstream projects by path

Type: task
Status: open
Blocked by: chronicle-m21-project/03, chronicle-m22-binding/03, chronicle-m22-binding/09

## Goal

A project can read tables other projects define (D51). `prod-looker` builds on `prod-analytics`: checking `prod-looker` alone must not report `prod-analytics`'s tables as unknown, nor report `prod-analytics`'s own findings.

## Slice

```toml
[[upstream]]
name = "analytics"
path = "../analytics"
```

`chronicle --env prod` in the downstream project resolves `analytics.orders`, which `../analytics/models/orders.sql` defines, and reports nothing from inside `../analytics`.

## Touches

- `[[upstream]]` with `name` and `path`; the upstream is built from its own `chronicle.toml`, against its environment of the same name, which it must declare (an error names the missing environment otherwise)
- upstream definitions fill only names the project does not define; they bind as definitions of the upstream's semantic models, through the same path as the project's own files (D29)
- two projects defining the same fully qualified key is a project-description error naming both definitions
- upstream syntax errors and findings are not reported; a name that depends on a broken upstream definition is `Unknown(DependsOn)` with the upstream file as root
- cycles between upstream projects are an error naming the cycle

## Notes

- Moved from M21 (14 December 2026): filling names from another project's files is cross-file binding (03), and `DependsOn` roots need the certainty core (09). Published declarations (`declarations = ...`, the other form of upstream) come with `chronicle-inspect` in M29.

## Done when

Tests first (conventions.md).

- the slice resolves `analytics.orders` and reports none of the upstream's own findings
- both projects defining `analytics.orders` is one error with a label in each project
- an upstream without a `prod` environment is an error naming it

## Out of scope

- published declarations (M29); upstream projects in other engines (M31)

## Docs

- design.md project description, if the rules differ
