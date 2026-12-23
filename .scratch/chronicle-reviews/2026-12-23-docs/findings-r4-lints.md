# Doc review: R4 and the workspace lints (23 December 2026)

Change review of the last step of Hardening-09, against 6ba3c1a. In scope: conventions.md R4, the `chronicle-doc-review` skill's check "Rules hold in every crate", Hardening-09. Read against R1, R5, D83, conventions.md "Working rules" (Cargo and Bazel, "Verify"), Hardening-18 and 27.

## Findings

Nothing failed.

## Checked

- **The rule holds in every crate.** Nothing under a crate's `src/` allows `unwrap_used`. Every `#[allow(clippy::expect_used)]` there gives its reason.
- **No old wording is left.** No live document quotes the per-crate line. Older reviews and the archive keep it, as they were.
- **Hardening-27** plans `allow_attributes`, which turns each `#[allow]` into an `#[expect]`. R4 says `#[allow]` until then; that ticket's "Docs" names R4.
- **Hardening-18** removes some of the `expect`s that R4 permits. The two agree.
