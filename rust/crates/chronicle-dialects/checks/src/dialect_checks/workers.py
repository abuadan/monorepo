"""Work shared out over several processes."""

import multiprocessing
from collections.abc import Callable, Iterable

PROCESSES = min(6, multiprocessing.cpu_count())
CHUNK = 200


def in_processes[Item, Result](
    work: Callable[[Item], Result],
    items: Iterable[Item],
    setup: Callable[..., None] | None = None,
    arguments: tuple[object, ...] = (),
) -> list[Result]:
    """`work` done on each item, in order. `setup(*arguments)` runs once in each process."""
    with multiprocessing.Pool(PROCESSES, setup, arguments) as pool:
        return pool.map(work, items, chunksize=CHUNK)
