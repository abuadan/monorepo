"""PostgreSQL's grammar as a recogniser."""

from dataclasses import dataclass
from pathlib import Path
from typing import Self

from dialect_checks.postgres.lexer import Keywords, Token, Unreadable, keywords, tokens
from dialect_checks.postgres.tables import Accept, Reduce, Shift, Tables, tables

END = Token("$end", "")
EXPRESSIONS = ("a_expr", "b_expr")


@dataclass(frozen=True)
class Stopped:
    """The grammar rejects the statement at the token `at`."""

    at: str


@dataclass(frozen=True)
class Grouped:
    """The grammar accepts the statement; `sql` is it with brackets round every operator."""

    sql: str


@dataclass(frozen=True)
class Grammar:
    """What Postgres's lexer and grammar accept."""

    tables: Tables
    keywords: Keywords

    @classmethod
    def of_files(cls, gram_y: Path, kwlist_h: Path, bison: str = "bison") -> Self:
        return cls(tables(gram_y, bison), keywords(kwlist_h))

    def parse(self, sql: str) -> Stopped | Grouped:
        """What the grammar makes of `sql`, one statement."""
        try:
            read = [*tokens(sql, self.keywords), END]
        except Unreadable:
            return Stopped("a token")
        states, values, at = [0], [], 0
        while True:
            state, token = states[-1], read[at]
            action = self.tables.actions[state].get(
                token.kind
            ) or self.tables.defaults.get(state)
            match action:
                case Accept():
                    return Grouped(values[0])
                case Shift() if token is END:
                    return Grouped(values[0])
                case Shift(state=following):
                    states.append(following)
                    values.append(token.text)
                    at += 1
                case Reduce(rule=number):
                    rule = self.tables.rules[number]
                    kept = len(values) - rule.length
                    value = " ".join(filter(None, values[kept:]))
                    del values[kept:], states[kept + 1 :]
                    if rule.left in EXPRESSIONS and rule.length > 1:
                        value = f"({value})"
                    values.append(value)
                    states.append(self.tables.gotos[states[-1]][rule.left])
                case _:
                    return Stopped(token.kind)
