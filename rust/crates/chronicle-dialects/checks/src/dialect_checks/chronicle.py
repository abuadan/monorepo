"""What Chronicle makes of a statement, and the files of its crates that the checks read."""

import subprocess
import tempfile
from collections.abc import Sequence
from pathlib import Path

# Not resolved: in what Bazel lays out for a run these are the files its targets declare.
DIALECTS = Path(__file__).absolute().parents[3]
BENCHMARK = DIALECTS.parent / "chronicle-benchmark"
VERDICTS = BENCHMARK / "verdicts"


class VerdictsError(Exception):
    """The program `verdicts` failed, or did not answer for every statement."""


def verdicts(
    dialect: str, statements: Sequence[str], program: Path
) -> list[str | None]:
    """What `dialect` makes of each statement: as it groups it, or `None` if it rejects it."""
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder, "statements")
        text = "".join(f"{sql}\0" for sql in statements)
        file.write_text(text, encoding="utf-8", newline="")
        run = subprocess.run(
            [program, dialect, file], check=False, capture_output=True, encoding="utf-8"
        )
    if run.returncode:
        raise VerdictsError(run.stderr.strip())
    lines = run.stdout.split("\n")[:-1]
    if len(lines) != len(statements):
        raise VerdictsError(f"{len(statements)} statements, but {len(lines)} verdicts")
    return [line[1:] if line[0] == "+" else None for line in lines]
