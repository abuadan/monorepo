"""Random statements made from SQLite's own grammar. `parse.y` is read as text; nothing of it runs."""

import random
import re
from collections import defaultdict
from pathlib import Path

from postgres_grammar import without_code

SPELLED = {
    "LP": "(", "RP": ")", "COMMA": ",", "DOT": ".", "STAR": "*", "PLUS": "+", "MINUS": "-", "SLASH": "/",
    "REM": "%", "EQ": "=", "NE": "<>", "LT": "<", "LE": "<=", "GT": ">", "GE": ">=", "BITAND": "&",
    "BITOR": "|", "LSHIFT": "<<", "RSHIFT": ">>", "BITNOT": "~", "CONCAT": "||", "PTR": "->",
    "SEMI": ";", "INTEGER": "1", "FLOAT": "1.5", "STRING": "'s'", "BLOB": "x'00'", "VARIABLE": "?",
    "QNUMBER": "1_0", "COLUMNKW": "COLUMN", "LIKE_KW": "LIKE", "CTIME_KW": "CURRENT_DATE",
    "JOIN_KW": "LEFT", "AUTOINCR": "AUTOINCREMENT", "ANY": "a",
}  # fmt: skip


def default_build(text):
    """The lines of `text` that a build without options has: `%ifndef SQLITE_OMIT_...` is on."""
    kept, open_ = [], []
    for line in text.split("\n"):
        match = re.match(r"\s*%(ifdef|ifndef|if|else|endif)\b(.*)", line)
        if not match:
            if all(open_):
                kept.append(line)
        elif match[1] == "else":
            open_[-1] = not open_[-1]
        elif match[1] == "endif":
            open_.pop()
        else:
            open_.append(
                match[1] == "ifndef" or match[1] == "if" and "!defined" in match[2]
            )
    return "\n".join(kept)


class Generator:
    def __init__(self, parse_y_path, seed):
        self.random = random.Random(seed)
        text = without_code(
            default_build(Path(parse_y_path).read_text(encoding="utf-8"))
        )
        classes = re.finditer(r"%token_class\s+(\w+)\s+([\w|]+)\.", text)
        self.classes = {match[1]: match[2].split("|") for match in classes}
        self.rules = defaultdict(list)
        rule = r"^([a-z]\w*)(?:\(\w+\))?\s*::=\s*(.*?)\.(?=\s*(?:\[\w+\])?\s*(?:\n|$))"
        for match in re.finditer(rule, text, re.MULTILINE | re.DOTALL):
            symbols = re.sub(r"\(\w+\)", "", match[2]).split()
            self.rules[match[1]].append([symbol.split("|") for symbol in symbols])
        self.sizes = {}
        self.measure()

    def measure(self):
        """The size of the smallest text of each rule, so that a statement can be kept small."""
        changed = True
        while changed:
            changed = False
            for name, rules in self.rules.items():
                size = 1 + min(map(self.size, rules))
                if size < self.sizes.get(name, float("inf")):
                    self.sizes[name], changed = size, True

    def size(self, rule):
        return sum(min(map(self.symbol_size, choice)) for choice in rule)

    def symbol_size(self, symbol):
        return self.sizes.get(symbol, float("inf")) if symbol in self.rules else 1

    def text(self, choice, room):
        """The tokens of one of the symbols in `choice`, about `room` of them at most."""
        symbol = self.random.choice(choice)
        symbol = self.random.choice(self.classes.get(symbol, [symbol]))
        if symbol == "ID":
            return [self.random.choice(["a", "b", "t", "u", "x1"])]
        if symbol not in self.rules:
            return [SPELLED.get(symbol, symbol)]
        rules = self.rules[symbol]
        fitting = [rule for rule in rules if self.size(rule) <= room]
        rule = self.random.choice(fitting or [min(rules, key=self.size)])
        room = room * 0.62 if len(rule) > 1 else room - 1
        return [token for choice in rule for token in self.text(choice, room)]

    def statements(self, count):
        """`count` statements: a third are queries and a third single expressions."""
        made = set()
        for _ in range(count):
            room = self.random.choice([12, 25, 45, 80])
            kind = self.random.randrange(3)
            if kind == 0:
                words = self.text(["select"], room)
            elif kind == 1:
                words = ["SELECT", *self.text(["expr"], room)]
            else:
                words = self.text(["cmd"], room)
            made.add(" ".join(words))
        return sorted(made)
