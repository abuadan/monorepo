"""The statements to try: those the repository has, and others made from them."""

import json
import random
import re
from collections.abc import Iterable, Sequence

from dialect_checks.chronicle import BENCHMARK, DIALECTS

TOKEN = re.compile(
    r"""--[^\n]*|/\*.*?\*/|'(?:[^']|'')*'|"[^"]*"|(\$\w*\$).*?\1|\w+|::|[<>=!]=|<>|\|\||->|\S""",
    re.DOTALL,
)


def tokens(sql: str) -> list[str]:
    """The tokens of `sql`, without its comments."""
    found = (match[0] for match in TOKEN.finditer(sql))
    return [token for token in found if not token.startswith(("--", "/*"))]


def corpus(name: str) -> list[str]:
    """The statements of every corpus file called `name`.jsonl."""
    return [
        json.loads(line)["sql"]
        for path in sorted((BENCHMARK / "corpus").rglob(f"{name}.jsonl"))
        for line in path.read_text(encoding="utf-8").splitlines()
    ]


def listed(dialect: str) -> list[str]:
    """The statements of the dialect's conformance fixture, between its `--!` lines, and of its two
    lists, one a line."""
    tests = DIALECTS / "tests"
    fixture = (tests / f"{dialect}.sql").read_text(encoding="utf-8")
    lines = [
        line
        for path in tests.glob(f"lists/{dialect}_*.sql")
        for line in path.read_text(encoding="utf-8").splitlines()
        if not line.startswith("--")
    ]
    written = re.split(r"^--.*$", fixture, flags=re.MULTILINE) + sorted(lines)
    return [sql.strip() for sql in written if sql.strip()]


def one_statement(sql: str) -> bool:
    return bool(sql.strip()) and ";" not in sql.strip().rstrip(";")


def with_mistakes(statements: Iterable[str], count: int, seed: int) -> list[str]:
    """`count` statements, each one of `statements` with a token removed, repeated, swapped with the
    next, replaced or added."""
    rnd = random.Random(seed)
    split = [words for words in map(tokens, statements) if 1 < len(words) < 300]
    anything = sorted({word for words in split for word in words if len(word) < 14})
    made: set[str] = set()
    for _ in range(20 * count):
        if len(made) == count:
            break
        words = list(rnd.choice(split))
        at = rnd.randrange(len(words) - 1)
        match rnd.randrange(5):
            case 0:
                del words[at]
            case 1:
                words.insert(at, words[at])
            case 2:
                words[at], words[at + 1] = words[at + 1], words[at]
            case 3:
                words[at] = rnd.choice(anything)
            case _:
                words.insert(at, rnd.choice(anything))
        made.add(" ".join(words))
    return sorted(made)


def expressions(
    operators: Sequence[str],
    operands: Sequence[str],
    suffixes: Sequence[str],
    count: int,
    seed: int,
) -> list[str]:
    """`count` queries of one expression, with the spaces the tokens need."""
    rnd = random.Random(seed)

    def expression() -> str:
        parts: list[str] = []
        for number in range(rnd.randint(2, 5)):
            if number:
                parts.append(rnd.choice(operators))
                if "BETWEEN" in parts[-1]:
                    parts += [rnd.choice(operands), "AND"]
            parts += [
                rnd.choice(["", "", "", "", "NOT", "-", "+"]),
                rnd.choice(operands),
            ]
            if rnd.random() < 0.25:
                parts.append(rnd.choice(suffixes))
        return "SELECT " + " ".join(filter(None, parts))

    return sorted({expression() for _ in range(count)})


def same_grouping(one: str, other: str) -> bool:
    """Whether two bracketed statements differ in spaces alone."""
    return "".join(one.split()) == "".join(other.split())
