"""PostgreSQL's lexer: what `scan.l` and `parser.c` make of a statement, with the words of `kwlist.h`."""

import re
from pathlib import Path
from typing import NamedTuple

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


def end_of_comment(sql: str, at: int) -> int:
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


def end_of_string(sql: str, at: int, *, escapes: bool) -> int:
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


def operator_text(text: str) -> str:
    """The operator that `text`, a run of operator characters, begins with."""
    for comment in ("/*", "--"):
        text = text.split(comment)[0]
    if text[-1] in "+-" and not re.search(r"[~!@#^&|`?%]", text):
        text = text[0] + text[1:].rstrip("+-")
    return text


class Token(NamedTuple):
    """A token by its name in `gram.y`, with its text."""

    kind: str
    text: str


type Keywords = dict[str, str]
"""Each keyword, in lower case, with its token."""


def keywords(kwlist_h: Path) -> Keywords:
    """The keywords in the file `kwlist_h`."""
    text = kwlist_h.read_text(encoding="utf-8")
    return dict(re.findall(r'PG_KEYWORD\("(\w+)",\s*(\w+)', text))


def integer_kind(value: int) -> str:
    """A whole number that does not fit in 32 bits is read as one with a fraction is."""
    return "ICONST" if value < 2**31 else "FCONST"


def lex(sql: str, words: Keywords) -> list[Token]:
    """The tokens of `sql`, as `scan.l` makes them."""
    tokens: list[Token] = []
    at = 0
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
            at = end_of_string(sql, string.end(), escapes=prefix == "e")
            if prefix == "n":
                tokens.append(Token("NCHAR", ""))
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
        elif number := INTEGER.match(sql, at):
            at = number.end()
            kind = integer_kind(int(number[0].replace("_", ""), 0))
        elif re.match(r"\.?[0-9]", sql[at : at + 2]) and (
            number := NUMBER.match(sql, at)
        ):
            at = number.end()
            whole = not re.search(r"[.eE]", number[0])
            kind = integer_kind(int(number[0].replace("_", ""))) if whole else "FCONST"
        elif word := WORD.match(sql, at):
            at = word.end()
            lower = re.sub("[A-Z]", lambda letter: letter[0].lower(), word[0])
            kind = words.get(lower, "IDENT")
        elif sql[at : at + 2] in SYMBOLS:
            at, kind = at + 2, SYMBOLS[sql[at : at + 2]]
        elif run := OPERATOR.match(sql, at):
            text = operator_text(run[0])
            at += len(text)
            kind = (
                f"'{text}'" if text in set("+-*/%^<>=") else OPERATORS.get(text, "Op")
            )
        elif sql[at] in ",()[].;:":
            at, kind = at + 1, f"'{sql[at]}'"
        else:
            raise Unreadable
        if kind in ("PARAM", "ICONST", "FCONST") and re.match(LETTER, sql[at : at + 1]):
            raise Unreadable
        tokens.append(Token(kind, sql[start:at]))
    return tokens


def tokens(sql: str, words: Keywords) -> list[Token]:
    """What `parser.c` gives the grammar: it looks one token ahead at a few words, and joins a
    `UESCAPE` to its string."""
    lexed = lex(sql, words)
    ahead = {
        "FORMAT": ("JSON",),
        "NOT": ("BETWEEN", "IN_P", "LIKE", "ILIKE", "SIMILAR"),
        "NULLS_P": ("FIRST_P", "LAST_P"),
        "WITH": ("TIME", "ORDINALITY"),
        "WITHOUT": ("TIME",),
    }
    joined: list[Token] = []
    at = 0
    while at < len(lexed):
        kind, text = lexed[at]
        following = [token.kind for token in lexed[at + 1 : at + 3]]
        if following[:1] and following[0] in ahead.get(kind, ()):
            kind = kind.removesuffix("_P") + "_LA"
        elif kind in ("UIDENT", "USCONST"):
            kind = "IDENT" if kind == "UIDENT" else "SCONST"
            if following == ["UESCAPE", "SCONST"]:
                at += 2
        joined.append(Token(kind, text))
        at += 1
    return joined
