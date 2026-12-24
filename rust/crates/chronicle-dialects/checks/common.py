"""What the check of each dialect shares: the statements to try, what Chronicle makes of them, and the
report.
"""

import json
import multiprocessing
import random
import re
import subprocess
import tempfile
from collections import defaultdict
from pathlib import Path

DIALECTS = Path(__file__).resolve().parent.parent
RUST = DIALECTS.parent.parent
CORPUS = RUST / "crates/chronicle-benchmark/corpus"
VERDICTS = RUST / "target/release/verdicts"
PROCESSES = min(6, multiprocessing.cpu_count())

TOKEN = re.compile(
    r"""--[^\n]*|/\*.*?\*/|'(?:[^']|'')*'|"[^"]*"|(\$\w*\$).*?\1|\w+|::|[<>=!]=|<>|\|\||->|\S""",
    re.DOTALL,
)


def tokens(sql):
    return [
        match[0]
        for match in TOKEN.finditer(sql)
        if not match[0].startswith(("--", "/*"))
    ]


def corpus(name):
    """The statements of every corpus file called `name`.jsonl."""
    return [
        json.loads(line)["sql"]
        for path in sorted(CORPUS.rglob(f"{name}.jsonl"))
        for line in path.read_text(encoding="utf-8").splitlines()
    ]


def listed(dialect):
    """The statements of the dialect's conformance fixture, between its `--!` lines, and of its two
    lists, one a line."""
    fixture = (DIALECTS / f"tests/{dialect}.sql").read_text(encoding="utf-8")
    lists = [
        path.read_text(encoding="utf-8")
        for path in DIALECTS.glob(f"tests/lists/{dialect}_*.sql")
    ]
    lines = [
        line
        for text in lists
        for line in text.splitlines()
        if not line.startswith("--")
    ]
    return [
        sql.strip()
        for sql in re.split(r"^--.*$", fixture, flags=re.MULTILINE) + sorted(lines)
        if sql.strip()
    ]


def one_statement(sql):
    return bool(sql.strip()) and ";" not in sql.strip().rstrip(";")


def with_mistakes(statements, count, seed):
    """`count` statements, each one of `statements` with a token removed, repeated, swapped with the
    next, replaced or added."""
    rnd = random.Random(seed)
    split = [words for words in map(tokens, statements) if 1 < len(words) < 300]
    anything = sorted({word for words in split for word in words if len(word) < 14})
    made = set()
    for _ in range(20 * count):
        if len(made) == count:
            break
        words = list(rnd.choice(split))
        at = rnd.randrange(len(words) - 1)
        change = rnd.randrange(5)
        if change == 0:
            del words[at]
        elif change == 1:
            words.insert(at, words[at])
        elif change == 2:
            words[at], words[at + 1] = words[at + 1], words[at]
        elif change == 3:
            words[at] = rnd.choice(anything)
        else:
            words.insert(at, rnd.choice(anything))
        made.add(" ".join(words))
    return sorted(made)


def expressions(operators, operands, suffixes, count, seed):
    """`count` queries of one expression, with the spaces the tokens need."""
    rnd = random.Random(seed)

    def expression():
        parts = []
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


def chronicle(dialect, statements, binary):
    """What `dialect` makes of each statement: as it groups it, or `None` if it rejects it."""
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder, "statements")
        file.write_text(
            "".join(sql + "\0" for sql in statements), encoding="utf-8", newline=""
        )
        run = subprocess.run(
            [binary, dialect, file], check=False, capture_output=True, encoding="utf-8"
        )
    if run.returncode:
        raise SystemExit(run.stderr)
    lines = run.stdout.split("\n")[:-1]
    if len(lines) != len(statements):
        raise SystemExit(f"{len(statements)} statements, but {len(lines)} verdicts")
    return [line[1:] if line[0] == "+" else None for line in lines]


def in_processes(work, items, setup=None, arguments=()):
    with multiprocessing.Pool(PROCESSES, setup, arguments) as pool:
        return pool.map(work, items, chunksize=200)


def same_grouping(one, other):
    """Whether two bracketed statements differ in spaces alone."""
    return "".join(one.split()) == "".join(other.split())


def report(title, found, trees, examples):
    """Print `found`, pairs of a cause and a statement, by cause, with the shortest `examples`, and how
    many statements were read, of those `trees` is for."""
    read = sum(tree is not None for tree in trees)
    print(f"\n{title}: {len(found)} of {read} accepted, of {len(trees)}")
    causes = defaultdict(list)
    for cause, statement in found:
        causes[cause].append(" ".join(statement.split()))
    for cause, statements in sorted(causes.items(), key=lambda item: -len(item[1])):
        print(f"  {len(statements):6} {cause}")
        for statement in sorted(statements, key=len)[:examples]:
            print(f"           {statement[:160]}")
