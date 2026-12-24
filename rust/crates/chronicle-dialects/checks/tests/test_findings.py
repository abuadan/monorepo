import io

from dialect_checks.findings import Collector, Findings, show
from rich.console import Console


def shown(findings: Findings, examples: int = 1) -> str:
    console = Console(file=io.StringIO(), width=100)
    with console.capture() as capture:
        show(console, findings, examples)
    return capture.get()


def test_causes_are_shown_by_number_with_their_shortest_statements() -> None:
    found = Collector("Mistakes")
    found.add("rare", "SELECT 3")
    found.add("often", "SELECT   a[b]")
    found.add("often", "SELECT a[b], c")
    text = shown(found.findings(["SELECT 1", None, "SELECT 2"], unread=7))
    assert "Mistakes: 3 of 2 accepted, of 3" in text
    assert "not supported yet: 7" in text
    assert text.index("often") < text.index("rare")
    # Not read as rich's markup, and one example only.
    assert "SELECT a[b]" in text
    assert "SELECT a[b], c" not in text


def test_nothing_found_is_one_line() -> None:
    text = shown(Collector("Mistakes").findings(["SELECT 1"]))
    assert text.split("\n") == ["", "Mistakes: 0 of 1 accepted, of 1", ""]
