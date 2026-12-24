"""What a check found, and how it is shown."""

from collections import defaultdict
from dataclasses import dataclass, field

from rich.console import Console
from rich.table import Table
from rich.text import Text

LONGEST = 160


@dataclass(frozen=True)
class Findings:
    """The statements of one set on which Chronicle and the database differ, by cause."""

    title: str
    tried: int
    accepted: int
    causes: dict[str, list[str]]
    # Valid statements that Chronicle does not read: gaps, which the check counts and does not list.
    unread: int | None = None

    @property
    def count(self) -> int:
        return sum(map(len, self.causes.values()))


@dataclass
class Collector:
    """Gathers the findings of one set of statements."""

    title: str
    causes: defaultdict[str, list[str]] = field(
        default_factory=lambda: defaultdict(list)
    )

    def add(self, cause: str, sql: str) -> None:
        self.causes[cause].append(" ".join(sql.split()))

    def findings(self, trees: list[str | None], unread: int | None = None) -> Findings:
        """The findings, of the statements Chronicle made `trees` of."""
        accepted = sum(tree is not None for tree in trees)
        return Findings(self.title, len(trees), accepted, dict(self.causes), unread)


def show(console: Console, findings: Findings, examples: int) -> None:
    """Print the causes, the most frequent first, each with its shortest `examples`."""
    style = "yellow" if findings.count else "green"
    console.print()
    console.print(
        Text.assemble(
            (findings.title, "bold"),
            ": ",
            (f"{findings.count:,}", f"bold {style}"),
            f" of {findings.accepted:,} accepted, of {findings.tried:,}",
        )
    )
    if findings.unread is not None:
        console.print(f"Valid, and rejected or not supported yet: {findings.unread:,}")
    if not findings.count:
        return
    table = Table(header_style="bold")
    table.add_column("Count", justify="right")
    table.add_column("Cause", overflow="fold")
    table.add_column("Shortest examples", overflow="fold")
    for cause, statements in sorted(
        findings.causes.items(), key=lambda item: -len(item[1])
    ):
        shortest = sorted(statements, key=len)[:examples]
        shown = "\n".join(statement[:LONGEST] for statement in shortest)
        # `Text`, because SQL such as `a[b]` would be read as rich's markup.
        table.add_row(f"{len(statements):,}", Text(cause), Text(shown))
    console.print(table)
