from pathlib import Path

import pytest
from dialect_checks.cli import app
from typer.testing import CliRunner

runner = CliRunner()


@pytest.mark.parametrize("command", ["postgres", "sqlite"])
def test_each_dialect_has_a_command(command: str) -> None:
    result = runner.invoke(app, [command, "--help"])
    assert result.exit_code == 0
    assert "--seed" in result.output


def test_a_file_that_is_not_there_is_an_error() -> None:
    result = runner.invoke(app, ["postgres", "no-gram.y", "no-kwlist.h"])
    assert result.exit_code == 2
    assert "no-gram.y" in result.output


def test_paths_are_the_callers(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "gram.y").write_text("%token A\n%%\nx: A;\n%%\n")
    (tmp_path / "kwlist.h").write_text("")
    monkeypatch.chdir("/")
    monkeypatch.setenv("BUILD_WORKING_DIRECTORY", str(tmp_path))
    result = runner.invoke(
        app, ["postgres", "gram.y", "kwlist.h", "--bison", "no-such-bison"]
    )
    assert result.exit_code == 1
    assert "no program `no-such-bison`" in result.output
