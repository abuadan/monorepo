# M21 Project description

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m21-project-description)). Design: [design.md, project description](../../rust/crates/chronicle/design.md#project-description). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

A project describes itself once in `chronicle.toml`, and every run checks it against one stated environment. Each file is read with its engine's dialect, every name is qualified from a stated, layered context, and nothing is filled from dialect defaults.

## What a user can do when it is done

```sh
chronicle --env dev     # every file under a folder rule, each with its engine's dialect and context
chronicle --env prod    # the same files against prod's context
chronicle               # uses default_env; with none, stops and lists the environments
```

## Done when

- a project with two folder rules (two engines) and two environments checks under each with `--env`, and the findings differ where the contexts differ
- an unqualified name whose schema no layer states gives `Unknown(NoSource)` with the fix "state the search path", and no name is read as `public`, `PUBLIC` or `main` unless a context lists it (D50)
- every finding names its environment (D49)
- an error in `chronicle.toml` points at the line in `chronicle.toml`

## Notes

- Each file is checked as `chronicle project` checks one file today; binding across files comes in M22 (M22-03). Upstream projects by path need cross-file binding, so they are M22-13 (moved 14 December 2026).
- `chronicle project FILE` and `chronicle project --sql TEXT` keep working with `--dialect`, with no description: names the run created are found unqualified, any other unqualified name is `Unknown(NoSource)`, and qualified names resolve as written (M21-03).
- `chronicle.toml` will change as capabilities firm up; there is no compatibility promise before the first release (D52).
- Carried from the deleted M7-02 (folder walking, `rayon`) and M7-07 (stated environment, default schemas removed, projects reading projects).

## Tickets

- [M21-01 `chronicle.toml` tracer: one environment, one engine](issues/01-chronicle-toml-tracer.md)
- [M21-02 Folder rules and header override](issues/02-folder-rules-and-header.md)
- [M21-03 Layered resolution context; no default schemas](issues/03-layered-resolution-context.md)
- [M21-04 One environment per run](issues/04-one-environment-per-run.md)
