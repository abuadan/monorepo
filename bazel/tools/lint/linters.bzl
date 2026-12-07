"""Lint aspects (aspect_rules_lint), run by `bazel build --config=lint`.

Wired into `--config=lint` in .bazelrc, linting the sources of these kinds:
  buildifier  bzl_library
  ktlint      kt_jvm_library, kt_jvm_binary
  pmd         java_binary, java_library
  ruff        py_binary, py_library, py_test
  shellcheck  sh_binary, sh_library, sh_test

Files outside such targets are not seen here; githooks/pre-commit lints those
(and Dockerfiles, Helm charts, Swift) on commit. Rust is linted by clippy
(`--config=clippy`). Keep rules and configs in step with githooks/pre-commit.

The other linters below are kept for languages the repo does not have yet.
To enable one: create its binary in //bazel/tools/lint (stubs there) and its
config file, then add the aspect to `build:lint --aspects` in .bazelrc.
"""

load("@aspect_rules_lint//lint:buf.bzl", "lint_buf_aspect")
load("@aspect_rules_lint//lint:buildifier.bzl", "lint_buildifier_aspect")
load("@aspect_rules_lint//lint:clang_tidy.bzl", "lint_clang_tidy_aspect")
load("@aspect_rules_lint//lint:eslint.bzl", "lint_eslint_aspect")
load("@aspect_rules_lint//lint:keep_sorted.bzl", "lint_keep_sorted_aspect")
load("@aspect_rules_lint//lint:ktlint.bzl", "lint_ktlint_aspect")
load("@aspect_rules_lint//lint:lint_test.bzl", "lint_test")
load("@aspect_rules_lint//lint:pmd.bzl", "lint_pmd_aspect")
load("@aspect_rules_lint//lint:ruff.bzl", "lint_ruff_aspect")
load("@aspect_rules_lint//lint:shellcheck.bzl", "lint_shellcheck_aspect")
load("@aspect_rules_lint//lint:stylelint.bzl", "lint_stylelint_aspect")
load("@aspect_rules_lint//lint:yamllint.bzl", "lint_yamllint_aspect")

################################################################################
# Enabled in --config=lint
################################################################################

# Standalone binary from tools.lock.json: aspects don't get runfiles, which
# @buildifier_prebuilt//:buildifier's wrapper needs. Same version (10.2.0).
buildifier = lint_buildifier_aspect(
    binary = Label("@multitool//tools/buildifier"),
    warnings = "default",
)

buildifier_test = lint_test(aspect = buildifier)

# The aspect runs ktlint's self-executing jar from tools.lock.json with Bazel's
# hermetic JDK; githooks/ uses //bazel/tools/lint:ktlint. Keep versions equal.
ktlint = lint_ktlint_aspect(
    binary = Label("@multitool//tools/ktlint"),
    editorconfig = Label("//:.editorconfig"),
    baseline_file = Label("//bazel/tools/lint:ktlint-baseline.xml"),
)

ktlint_test = lint_test(aspect = ktlint)

pmd = lint_pmd_aspect(
    binary = Label("//bazel/tools/lint:pmd"),
    rulesets = [Label("//:pmd.xml")],
)

pmd_test = lint_test(aspect = pmd)

ruff = lint_ruff_aspect(
    binary = Label("@aspect_rules_lint//lint:ruff_bin"),
    configs = [
        Label("//:pyproject.toml"),
        Label("//:.ruff.toml"),
    ],
)

ruff_test = lint_test(aspect = ruff)

shellcheck = lint_shellcheck_aspect(
    binary = Label("@aspect_rules_lint//lint:shellcheck_bin"),
    config = Label("//:.shellcheckrc"),
)

shellcheck_test = lint_test(aspect = shellcheck)

################################################################################
# Not enabled yet: no sources, binaries or config files in the repo
################################################################################

buf = lint_buf_aspect(
    config = Label("//:buf.yaml"),
)

eslint = lint_eslint_aspect(
    binary = Label("//bazel/tools/lint:eslint"),
    # ESLint will resolve the configuration file by looking in the working directory first.
    # See https://eslint.org/docs/latest/use/configure/configuration-files#configuration-file-resolution
    # We must also include any other config files we expect eslint to be able to locate, e.g. tsconfigs
    configs = [
        Label("//javascript:eslintrc"),
        Label("//typescript:eslintrc"),
    ],
)

eslint_test = lint_test(aspect = eslint)

stylelint = lint_stylelint_aspect(
    binary = Label("//bazel/tools/lint:stylelint"),
    config = Label("//:stylelintrc"),
)

# flake8 = lint_flake8_aspect(
#     binary = Label("//bazel/tools/lint:flake8"),
#     config = Label("//python:.flake8"),
# )
#
# flake8_test = lint_test(aspect = flake8)
#
# pylint = lint_pylint_aspect(
#     binary = Label("//bazel/tools/lint:pylint"),
#     config = Label("//python:.pylintrc"),
# )
#
# pylint_test = lint_test(aspect = pylint)

# checkstyle = lint_checkstyle_aspect(
#     binary = Label("//bazel/tools/lint:checkstyle"),
#     config = Label("//:checkstyle.xml"),
#     data = [Label("//:checkstyle-suppressions.xml")],
# )
#
# checkstyle_test = lint_test(aspect = checkstyle)

# vale = lint_vale_aspect(
#     binary = Label("//bazel/tools/lint:vale"),
#     config = Label("//:.vale.ini"),
#     styles = Label("//bazel/tools/lint:vale_styles"),
# )
#
# vale_test = lint_test(aspect = vale)

yamllint = lint_yamllint_aspect(
    binary = Label("//bazel/tools/lint:yamllint"),
    config = Label("//:.yamllint"),
)

yamllint_test = lint_test(aspect = yamllint)

clang_tidy = lint_clang_tidy_aspect(
    binary = Label("//bazel/tools/lint:clang_tidy"),
    configs = [
        Label("//cpp:.clang-tidy"),
        Label("//src/cpp/lib:get/.clang-tidy"),
    ],
    lint_target_headers = True,
    angle_includes_are_system = False,
    verbose = False,
)

clang_tidy_test = lint_test(aspect = clang_tidy)

# an example of setting up a different clang-tidy aspect with different
# options. This one uses a single global clang-tidy file
clang_tidy_global_config = lint_clang_tidy_aspect(
    binary = Label("//bazel/tools/lint:clang_tidy"),
    global_config = [Label("//:.clang-tidy")],
    lint_target_headers = True,
    angle_includes_are_system = False,
    verbose = False,
)

# spotbugs = lint_spotbugs_aspect(
#     binary = Label("//bazel/tools/lint:spotbugs"),
#     exclude_filter = Label("//:spotbugs-exclude.xml"),
# )
#
# spotbugs_test = lint_test(aspect = spotbugs)

keep_sorted = lint_keep_sorted_aspect(
    binary = Label("@com_github_google_keep_sorted//:keep-sorted"),
)

keep_sorted_test = lint_test(aspect = keep_sorted)
