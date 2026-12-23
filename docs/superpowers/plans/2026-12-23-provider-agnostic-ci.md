# Build plan: one CI setup for the monorepo

Status: not started. It waits until the Chronicle hardening is finished (the user, 23 December 2026).

Design: [provider-agnostic CI](../specs/2026-12-23-provider-agnostic-ci-design.md). One commit per step, each after the full checks pass. Every rule gets a test that is seen failing first.

## 1. Prove it works on Linux (throwaway, nothing committed)

- Start `buildpack-deps:24.04` (arm64) in Docker on this Mac, with a fresh clone of the current commit.
- Run the Cargo checks, `bazel test --config=ci //...` and the audit. Note which C++ compiler and which sandbox Bazel uses.
- Build a small image with `rules_oci` on the Mac and in the container, and compare the digests.
- **Stop here and report to you.** If something fails, I change the design before building.

## 2. `ci/run` with the `cargo`, `bazel` and `audit` checks

- Add `ci/BUILD.bazel`, `ci/run`, `ci/checks.txt` and one script per check in `ci/checks/`.
- Add `all`, `list`, `fetch` and `cache-key`.
- Tests: `all` runs every check and reports every failure; an unknown check is an error; the cache key changes when a lock file does.

## 3. The `lint` check

- Run the hook's linters over every tracked file and fix old problems in a commit of their own.
- Move the linting from `githooks/pre-commit` into `ci/checks/`. The hook passes staged files, CI passes all of them.
- Test: a bad file of each kind fails in both. I tell the M20-30 session before the hook change lands.

## 4. The CI image

- Pin the base image, Bazelisk and `rustup-init` in `MODULE.bazel`. Build for x86_64 and arm64 in `ci/image/`.
- Add the push target, `ci/images.txt`, the `image` check and `ci/run --in-image`.
- Done when `ci/run --in-image all` passes on arm64. **Uploading waits for your word.**

## 5. The GitHub file

- Write the test first: no command but `ci/run`, the right image, no check missing. See it fail on today's `ci.yml`.
- Replace `ci.yml` with one job per check that restores the cache and calls `ci/run`.

## 6. Documents

- Update conventions.md ("Verify"), CLAUDE.md and the Hardening-08 ticket, write `ci/README.md`, and run `chronicle-doc-review`.

## 7. See it on GitHub (your push)

- You allow the image upload, then push the branch. This is the first x86_64 run.
- Then Hardening-08's four bad changes, each on its own branch, must each fail.
