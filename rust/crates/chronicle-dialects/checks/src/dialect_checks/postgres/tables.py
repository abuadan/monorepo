"""PostgreSQL's grammar as tables: the rules and precedences of `gram.y`, read as text and made into
tables by `bison`, and the keywords of `kwlist.h`. No PostgreSQL code runs.
"""

import re
import subprocess
import tempfile
from collections.abc import Iterable
from dataclasses import dataclass, field
from pathlib import Path

from dialect_checks.yacc import without_code


@dataclass(frozen=True)
class Shift:
    state: int


@dataclass(frozen=True)
class Reduce:
    rule: int


@dataclass(frozen=True)
class Accept:
    pass


@dataclass(frozen=True)
class Reject:
    """What `%nonassoc` makes of a second operator."""


type Action = Shift | Reduce | Accept | Reject


@dataclass(frozen=True)
class Rule:
    left: str
    length: int


@dataclass
class Tables:
    """An LALR automaton. Each list of actions and gotos is by state, then by symbol."""

    actions: dict[int, dict[str, Action]] = field(default_factory=dict)
    defaults: dict[int, Action] = field(default_factory=dict)
    gotos: dict[int, dict[str, int]] = field(default_factory=dict)
    rules: dict[int, Rule] = field(default_factory=dict)


class BisonError(Exception):
    """`bison` is not there, or refused the grammar."""


def rules_only(gram_y: str) -> str:
    """The declarations and rules of `gram.y` that decide what it accepts, as a grammar for bison."""
    prologue, rules = gram_y.split("\n%%\n")[:2]
    prologue = re.sub(r"/\*.*?\*/", " ", prologue, flags=re.DOTALL)
    prologue = without_code(re.sub(r"%\{.*?%\}", " ", prologue, flags=re.DOTALL))
    declared = [
        f"%{match[1]} {' '.join(re.sub(r'<\w+>', '', match[2]).split())}"
        for match in re.finditer(
            r"^%(token|left|right|nonassoc|start)\b((?:.|\n(?!%))*)",
            prologue,
            re.MULTILINE,
        )
    ]
    if not any(line.startswith("%start") for line in declared):
        declared.append("%start parse_toplevel")
    return "\n".join(declared) + "\n%%\n" + without_code(rules) + "\n%%\n"


def tables(gram_y: Path, bison: str = "bison") -> Tables:
    """The tables of the grammar in the file `gram_y`."""
    with tempfile.TemporaryDirectory() as folder:
        grammar = Path(folder, "pg.y")
        grammar.write_text(rules_only(gram_y.read_text(encoding="utf-8")))
        try:
            subprocess.run(
                [bison, "-v", "-o", "pg.c", "pg.y"],
                check=True,
                cwd=folder,
                capture_output=True,
                text=True,
            )
        except FileNotFoundError as error:
            raise BisonError(f"there is no program `{bison}`") from error
        except subprocess.CalledProcessError as error:
            raise BisonError(f"`{bison}` failed: {error.stderr.strip()}") from error
        return read_report(Path(folder, "pg.output").read_text().splitlines())


def read_report(lines: Iterable[str]) -> Tables:
    """The tables in the report that `bison -v` writes."""
    made = Tables()
    state: int | None = None
    left, in_rules = "", False
    for line in lines:
        if line.startswith("Grammar"):
            in_rules = True
        elif line.startswith("Terminals"):
            in_rules = False
        elif in_rules:
            match = re.match(r"\s+(\d+)\s+(\||\S+:) ?(.*)$", line)
            if match:
                if match[2] != "|":
                    left = match[2][:-1]
                right = re.sub(r"/\* empty \*/|%empty|ε", "", match[3]).split()
                made.rules[int(match[1])] = Rule(left, len(right))
        elif match := re.match(r"[Ss]tate (\d+)$", line):
            state = int(match[1])
            made.actions[state], made.gotos[state] = {}, {}
        elif state is None:
            continue
        elif match := re.match(r"\s+(\S+)\s+shift, and go to state (\d+)", line):
            made.actions[state][match[1]] = Shift(int(match[2]))
        elif match := re.match(r"\s+(\S+)\s+reduce using rule (\d+)", line):
            if match[1] == "$default":
                made.defaults[state] = Reduce(int(match[2]))
            else:
                made.actions[state][match[1]] = Reduce(int(match[2]))
        elif match := re.match(r"\s+(\S+)\s+error \(nonassociative\)", line):
            made.actions[state][match[1]] = Reject()
        elif re.match(r"\s+\$default\s+accept", line):
            made.defaults[state] = Accept()
        elif match := re.match(r"\s+(\S+)\s+go to state (\d+)", line):
            made.gotos[state][match[1]] = int(match[2])
    return made
