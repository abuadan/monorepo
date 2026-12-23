# One CI setup for the monorepo, on any provider

Status: approved on 23 December 2026. Nothing is built yet.

## Why

CI should cover the whole monorepo, not only Chronicle, and moving between GitHub Actions, TeamCity or another provider should not mean writing it again. Today the commands, the Bazel installation, the cache rules and the pinned versions are all in `.github/workflows/ci.yml` (Hardening-08). That file has never run, so it is cheap to replace now.

## Goals

- The repository holds every check. A provider file says only when to run, on which machine, and which check.
- A developer runs the same checks with the same commands as CI.
- Every provider runs them in the same Linux image, built by Bazel.
- Adding a provider means adding one small file.

## Not in this work

- A TeamCity file. It is written when there is a server to try it on.
- Python, Node or other application base images. They are made with the first application that needs one; the rules are below.
- A shared cache of build results, and remote execution.
- Swift. It needs a Mac with Xcode, so it stays opt-in (`--config=swift`) and out of the Linux image.

**What would make this a failure:** a check that only works on one provider, or a CI image that must change whenever a language or version is added.

## Approaches

| Approach | For | Against |
|---|---|---|
| **Bazel targets in `ci/`, run in an image built with `rules_oci` (chosen)** | Uses what the repository already has. One list of checks | The Cargo checks still run outside Bazel's sandbox |
| Pipelines as code (Dagger) | Built for moving between providers | Another tool, and an engine to run beside Bazel |
| Shell scripts on each provider's own machine | Least to build | Machines differ, so a check can pass on one and fail on another |

The user chose a `ci/` folder, Bazel's OCI support, one CI image kept in GitHub's registry, and a separate image for each application.

## Layout

```text
ci/
  BUILD.bazel      one runnable target per check, and //ci:all
  run              the command people and providers call
  checks/          the script behind each check
  checks.txt       each check and the image it runs in
  image/           the CI image and its push target
  images.txt       each image's address and exact digest
  tests/           the rules for provider files
  README.md        how to add a check, a provider or an image
.github/workflows/ci.yml   GitHub requires this path
```

## Commands

```text
ci/run all          every check; reports all failures, then exits non-zero
ci/run cargo        one check
ci/run list         the names of the checks
ci/run fetch        only download what Bazel needs
ci/run cache-key    a key made of the lock files, for a provider's cache
```

`ci/run cargo` is `bazel run //ci:cargo`. `ci/run --in-image cargo` runs it in the pinned image through Docker, on a fresh clone of the current commit, so that Linux results never mix with the Mac's build folders.

`ci/run` needs `bazel` on the machine and says so if it is missing.

## Checks

| Name | What it runs |
|---|---|
| `cargo` | formatting, clippy with `-D warnings`, tests with doc tests, and docs, as conventions.md, "Verify", lists them |
| `bazel` | `bazel test --config=ci //...` |
| `audit` | cargo-deny: advisories, bans, licences and sources |
| `lint` | what only the commit hook checks today: Markdown, Dockerfiles, Helm charts, whitespace errors and file sizes |
| `image` | builds the CI image and fails if its digest is not the one in `images.txt` |

The linting code moves out of `githooks/pre-commit` into `ci/checks/`. The hook passes it the staged files, CI passes it every tracked file, and the exclusions are kept. The hook keeps its fixing of files, and formatting stays with `--config=ci`. `pre-push` stays a fast part of the checks.

## The CI image

- **Base:** `buildpack-deps:24.04` by digest, for x86_64 and arm64. It has Git, curl, certificates and a C compiler, which Cargo needs for `stacker`. It is about 270 MB to download.
- **Added by Bazel:** Bazelisk and `rustup-init`, each pinned by checksum. No Dockerfile.
- **No language versions inside.** Bazel downloads Python, Node, Go, Java and Rust. For the Cargo checks, rustup installs the version in `rust/rust-toolchain.toml` at run time. A new version of a language does not change the image.
- **Stored** in `ghcr.io`, private, like the repository. `bazel run //ci/image:push` uploads it. A provider needs only a token that can read it.
- **Changing it:** edit `ci/image/`, push the image, and commit the new digest. That commit runs every check on the new image. Reverting the commit goes back, so old images are kept in the registry.

## Provider files

A provider file may check out the code, restore and save a cache folder, choose the image, and call `ci/run`. A test fails when:

- a step runs a command other than `ci/run`
- an image is not the one `images.txt` and `checks.txt` give for that check
- a check is missing

GitHub's file stays as strict as today: actions pinned by commit, `contents: read`, and no secrets of ours. It gains `packages: read`, for downloading the image with the token GitHub gives each run.

**The cache** holds only Bazel's downloads, as now: Bazel checks those against pinned checksums. Without a cache everything still works, only slower. Pull requests read it and never write it.

## Application images

- Each application has its own image, defined beside its code and built with `rules_oci`. It holds the application and what it needs to run, and no build tools.
- Applications in one language share a small base in `containers/base/<language>`, pinned by digest. There is no base shared by all languages: a fix for one would rebuild the others.
- An application is never built on the CI image.
- If an application needs system libraries to build (Backstage's Node packages may), they go into the CI image when small. Otherwise the check that builds it gets its own image in `checks.txt`.

## To prove first

Nothing here has run on Linux. These are tried first, in the image on this Mac (arm64 Linux), and before the rest is built:

1. **The C++ compiler.** `MODULE.bazel` registers the pinned LLVM before GCC 14, so LLVM should be chosen. LLVM may still need system libraries that the base lacks.
2. **Sandboxing.** Bazel's Linux sandbox may not work inside a container. If not, Bazel's weaker `processwrapper-sandbox` is used, and the README says so.
3. **The image's digest.** It must be the same when built on a Mac and on Linux. If it is not, the `image` check compares a hash of the image's inputs.

x86_64 Linux, which GitHub's machines use, is first tested by the first push.

## Order

1. The three proofs above
2. `ci/run` and the `cargo`, `bazel` and `audit` checks
3. The `lint` check, shared with the commit hook. It may find old problems in files nobody has touched since; those are fixed first, in their own commit
4. The image, `ci/run --in-image` and the `image` check
5. The GitHub file and the test for provider files
6. The documents: conventions.md ("Verify"), CLAUDE.md, `ci/README.md` and the Hardening-08 ticket

Uploading the image and pushing a branch each wait for the user's word.

## Done when

- `ci/run all` passes on the Mac, and `ci/run --in-image all` passes in the image
- GitHub's file holds no command but `ci/run`, and its test has been seen failing for each of the three rules
- after the user's push, CI is green on GitHub, and Hardening-08's four bad changes each fail there
