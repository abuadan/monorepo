"""PostgreSQL's grammar as a recogniser: the rules and precedences of `gram.y`, read as text and made
into tables by `bison`, and the keywords of `kwlist.h`. No PostgreSQL code runs.
"""

import re
import subprocess
import tempfile
from pathlib import Path

SHIFT, REDUCE, ERROR, ACCEPT = "shift", "reduce", "error", "accept"


def without_code(text):
    """`text` without its comments and its actions in braces."""
    kept, depth, at = [], 0, 0
    while at < len(text):
        char = text[at]
        if text.startswith("/*", at):
            at = text.index("*/", at) + 2
            kept.append(" " if not depth else "")
        elif text.startswith("//", at):
            at = text.index("\n", at)
        elif char in "\"'":
            end = at + 1
            while text[end] != char:
                end += 2 if text[end] == "\\" else 1
            if not depth:
                kept.append(text[at : end + 1])
            at = end + 1
        else:
            depth += (char == "{") - (char == "}")
            if not depth and char != "}":
                kept.append(char)
            at += 1
    return "".join(kept)


def rules_only(gram_y):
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


def tables(gram_y_path, bison="bison"):
    """The tables of the grammar at `gram_y_path`: actions, defaults, gotos and rules."""
    with tempfile.TemporaryDirectory() as folder:
        grammar = Path(folder, "pg.y")
        grammar.write_text(rules_only(Path(gram_y_path).read_text(encoding="utf-8")))
        run = subprocess.run(
            [bison, "-v", "-o", "pg.c", "pg.y"],
            check=False,
            cwd=folder,
            capture_output=True,
            text=True,
        )
        if run.returncode:
            raise SystemExit(f"bison failed:\n{run.stderr}")
        return read_report(Path(folder, "pg.output").read_text().split("\n"))


def read_report(lines):
    actions, gotos, defaults, rules = {}, {}, {}, {}
    state, left, in_rules = None, None, False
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
                rules[int(match[1])] = (left, len(right))
        elif match := re.match(r"[Ss]tate (\d+)$", line):
            state = int(match[1])
            actions[state], gotos[state] = {}, {}
        elif state is None:
            continue
        elif match := re.match(r"\s+(\S+)\s+shift, and go to state (\d+)", line):
            actions[state][match[1]] = (SHIFT, int(match[2]))
        elif match := re.match(r"\s+(\S+)\s+reduce using rule (\d+)", line):
            if match[1] == "$default":
                defaults[state] = (REDUCE, int(match[2]))
            else:
                actions[state][match[1]] = (REDUCE, int(match[2]))
        elif match := re.match(r"\s+(\S+)\s+error \(nonassociative\)", line):
            actions[state][match[1]] = (ERROR, 0)
        elif re.match(r"\s+\$default\s+accept", line):
            defaults[state] = (ACCEPT, 0)
        elif match := re.match(r"\s+(\S+)\s+go to state (\d+)", line):
            gotos[state][match[1]] = int(match[2])
    return actions, defaults, gotos, rules


def keywords(kwlist_h_path):
    """Each keyword of `kwlist.h`, in lower case, with its token and its class."""
    text = Path(kwlist_h_path).read_text(encoding="utf-8")
    pattern = r'PG_KEYWORD\("(\w+)",\s*(\w+),\s*(\w+)'
    return {match[1]: (match[2], match[3]) for match in re.finditer(pattern, text)}


LETTER = r"[A-Za-z_\x80-\U0010ffff]"
SPACE = re.compile(r"[ \t\n\r\f\v]+|--[^\n\r]*")
STRING = re.compile(r"([eEbBxXnN]|[uU]&)?'")
NEXT_PART = re.compile(r"(?:[ \t\f\v]|--[^\n\r]*)*[\n\r](?:\s|--[^\n]*\n)*'")
QUOTED = re.compile(r'([uU]&)?"((?:[^"]|"")*)"')
DOLLAR = re.compile(rf"\$(?:{LETTER}[\w\x80-\U0010ffff]*)?\$")
PARAMETER = re.compile(r"\$\d+")
INTEGER = re.compile(r"0[xX](?:_?[0-9a-fA-F])+|0[oO](?:_?[0-7])+|0[bB](?:_?[01])+")
NUMBER = re.compile(
    r"(?:\d(?:_?\d)*)?(?:\.(?!\.)(?:\d(?:_?\d)*)?)?(?:[eE][+-]?\d(?:_?\d)*)?"
)
WORD = re.compile(rf"{LETTER}[A-Za-z0-9_$\x80-\U0010ffff]*")
OPERATOR = re.compile(r"[~!@#^&|`?+\-*/%<>=]+")
SYMBOLS = {"::": "TYPECAST", "..": "DOT_DOT", ":=": "COLON_EQUALS"}
OPERATORS = {
    "=>": "EQUALS_GREATER",
    ">=": "GREATER_EQUALS",
    "<=": "LESS_EQUALS",
    "<>": "NOT_EQUALS",
    "!=": "NOT_EQUALS",
}
STRINGS = {"b": "BCONST", "x": "XCONST", "u&": "USCONST"}


class Unreadable(Exception):
    """Text that `scan.l` has no token for, or that ends inside one."""


def end_of_comment(sql, at):
    depth = 0
    while True:
        if sql.startswith("/*", at):
            depth, at = depth + 1, at + 2
        elif sql.startswith("*/", at):
            depth, at = depth - 1, at + 2
            if not depth:
                return at
        elif at >= len(sql):
            raise Unreadable
        else:
            at += 1


def end_of_string(sql, at, escapes):
    """The end of the string whose first quote is before `at`, with the parts that go on after it."""
    while at < len(sql):
        if escapes and sql[at] == "\\":
            at += 2
        elif sql[at] != "'":
            at += 1
        elif sql.startswith("''", at):
            at += 2
        elif part := NEXT_PART.match(sql, at + 1):
            at = part.end()
        else:
            return at + 1
    raise Unreadable


def operator_text(text):
    """The operator that `text`, a run of operator characters, begins with."""
    for comment in ("/*", "--"):
        text = text.split(comment)[0]
    if text[-1] in "+-" and not re.search(r"[~!@#^&|`?%]", text):
        text = text[0] + text[1:].rstrip("+-")
    return text


class Grammar:
    """What Postgres's lexer and grammar accept."""

    def __init__(self, gram_y_path, kwlist_h_path, bison="bison"):
        self.actions, self.defaults, self.gotos, self.rules = tables(gram_y_path, bison)
        self.keywords = keywords(kwlist_h_path)

    def lex(self, sql):
        """The tokens of `sql`, each with its text."""
        tokens, at = [], 0
        while at < len(sql):
            start = at
            if space := SPACE.match(sql, at):
                at = space.end()
                continue
            if sql.startswith("/*", at):
                at = end_of_comment(sql, at)
                continue
            if string := STRING.match(sql, at):
                prefix = (string[1] or "").lower()
                at = end_of_string(sql, string.end(), prefix == "e")
                if prefix == "n":
                    tokens.append(("NCHAR", ""))
                kind = STRINGS.get(prefix, "SCONST")
            elif quoted := QUOTED.match(sql, at):
                if not quoted[2]:
                    raise Unreadable
                at, kind = quoted.end(), "UIDENT" if quoted[1] else "IDENT"
            elif dollar := DOLLAR.match(sql, at):
                end = sql.find(dollar[0], dollar.end())
                if end < 0:
                    raise Unreadable
                at, kind = end + len(dollar[0]), "SCONST"
            elif parameter := PARAMETER.match(sql, at):
                at, kind = parameter.end(), "PARAM"
            elif re.match(r"\.?[0-9]", sql[at : at + 2]):
                number = INTEGER.match(sql, at)
                whole = number or not re.search(r"[.eE]", NUMBER.match(sql, at)[0])
                at = (number or NUMBER.match(sql, at)).end()
                big = (
                    whole
                    and int(sql[start:at].replace("_", ""), 0 if number else 10)
                    >= 2**31
                )
                kind = "ICONST" if whole and not big else "FCONST"
            elif word := WORD.match(sql, at):
                at = word.end()
                lower = re.sub("[A-Z]", lambda letter: letter[0].lower(), word[0])
                kind = self.keywords.get(lower, ("IDENT",))[0]
            elif sql[at : at + 2] in SYMBOLS:
                at, kind = at + 2, SYMBOLS[sql[at : at + 2]]
            elif run := OPERATOR.match(sql, at):
                text = operator_text(run[0])
                at += len(text)
                kind = (
                    f"'{text}'"
                    if text in set("+-*/%^<>=")
                    else OPERATORS.get(text, "Op")
                )
            elif sql[at] in ",()[].;:":
                at, kind = at + 1, f"'{sql[at]}'"
            else:
                raise Unreadable
            if kind in ("PARAM", "ICONST", "FCONST") and re.match(
                LETTER, sql[at : at + 1]
            ):
                raise Unreadable
            tokens.append((kind, sql[start:at]))
        return tokens

    def tokens(self, sql):
        """What `parser.c` gives the grammar: it looks one token ahead at a few words, and joins a
        `UESCAPE` to its string."""
        tokens = self.lex(sql)
        ahead = {
            "FORMAT": ("JSON",),
            "NOT": ("BETWEEN", "IN_P", "LIKE", "ILIKE", "SIMILAR"),
            "NULLS_P": ("FIRST_P", "LAST_P"),
            "WITH": ("TIME", "ORDINALITY"),
            "WITHOUT": ("TIME",),
        }
        joined, at = [], 0
        while at < len(tokens):
            kind, text = tokens[at]
            following = [kind for kind, _ in tokens[at + 1 : at + 3]]
            if following[:1] and following[0] in ahead.get(kind, ()):
                kind = kind.removesuffix("_P") + "_LA"
            elif kind in ("UIDENT", "USCONST"):
                kind = "IDENT" if kind == "UIDENT" else "SCONST"
                if following == ["UESCAPE", "SCONST"]:
                    at += 2
            joined.append((kind, text))
            at += 1
        return joined

    def stops_at(self, sql):
        """The token the grammar stops at in `sql`, one statement; `None` if it accepts it."""
        return self.parse(sql)[0]

    def grouped(self, sql):
        """`sql` with brackets round every operator, as the grammar groups it; `None` if it rejects
        it."""
        return self.parse(sql)[1]

    def parse(self, sql):
        try:
            tokens = [*self.tokens(sql), ("$end", "")]
        except Unreadable:
            return "a token", None
        states, values, at = [0], [], 0
        while True:
            state, (kind, text) = states[-1], tokens[at]
            action = self.actions[state].get(kind) or self.defaults.get(state)
            if action is None or action[0] == ERROR:
                return kind, None
            if action[0] == ACCEPT:
                return None, values[0]
            if action[0] == SHIFT:
                if kind == "$end":
                    return None, values[0]
                states.append(action[1])
                values.append(text)
                at += 1
                continue
            left, length = self.rules[action[1]]
            parts = values[len(values) - length :] if length else []
            if length:
                del states[-length:], values[-length:]
            value = " ".join(part for part in parts if part)
            if left in ("a_expr", "b_expr") and length > 1:
                value = f"({value})"
            values.append(value)
            states.append(self.gotos[states[-1]][left])
