"""Checks the types of the package and its tests with `ty`, against the packages Bazel gives them."""

import os
import subprocess
import sys
from pathlib import Path

PACKAGE = Path(__file__).parent


def main() -> int:
    installed = [path for path in sys.path if path.endswith("site-packages")]
    searched = [f"--extra-search-path={path}" for path in installed]
    ty = Path(os.environ["TY"]).absolute()
    command = [ty, "check", "--error-on-warning", f"--project={PACKAGE}", *searched]
    return subprocess.run(
        [*command, PACKAGE / "src", PACKAGE / "tests"], check=False
    ).returncode


if __name__ == "__main__":
    sys.exit(main())
