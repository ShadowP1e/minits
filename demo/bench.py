import shutil
import time
from datetime import UTC, datetime
from pathlib import Path

from rich import box
from rich.console import Console
from rich.table import Table
from tinyflux import MeasurementQuery, Point, TagQuery, TimeQuery, TinyFlux

from minits import Db

console = Console()

TOTAL_POINTS = 1_000_000
BATCH_SIZE = 10_000
START_TIMESTAMP = 1_700_000_000_000

LABELS = {"__name__": "cpu.load", "host": "web1"}
MEASUREMENT = "cpu.load"
TAGS = {"host": "web1"}


def generate_points():
    for batch_start in range(0, TOTAL_POINTS, BATCH_SIZE):
        yield [
            (
                START_TIMESTAMP + (batch_start + i) * 1000,  # timestamp
                40.0 + (i % 50) / 10.0,  # value
            )
            for i in range(BATCH_SIZE)
        ]


def get_directory_size(directory: Path) -> int:
    return sum(file.stat().st_size for file in directory.rglob("*") if file.is_file())


def benchmark_minits():
    directory = Path("./bench-minits")
    shutil.rmtree(directory, ignore_errors=True)

    db = Db(str(directory))

    start = time.perf_counter()

    for points in generate_points():
        db.write(LABELS, points)

    write_time = time.perf_counter() - start

    start = time.perf_counter()
    result = db.query(LABELS, 0, START_TIMESTAMP * 2)
    query_time = time.perf_counter() - start

    return {
        "write": write_time,
        "query": query_time,
        "size": get_directory_size(directory),
        "count": len(result),
    }


def benchmark_tinyflux():
    directory = Path("./bench-tinyflux")
    shutil.rmtree(directory, ignore_errors=True)
    directory.mkdir()

    db = TinyFlux(str(directory / "db.csv"))

    start = time.perf_counter()

    for batch in generate_points():
        db.insert_multiple(
            Point(
                time=datetime.fromtimestamp(
                    timestamp / 1000,
                    tz=UTC,
                ),
                measurement=MEASUREMENT,
                tags=TAGS,
                fields={"value": value},
            )
            for timestamp, value in batch
        )

    write_time = time.perf_counter() - start

    start_time = datetime.fromtimestamp(0, tz=UTC)
    end_time = datetime.fromtimestamp(
        START_TIMESTAMP * 2 / 1000,
        tz=UTC,
    )

    query = (
        (MeasurementQuery() == MEASUREMENT)
        & (TagQuery().host == "web1")
        & (TimeQuery() >= start_time)
        & (TimeQuery() <= end_time)
    )

    start = time.perf_counter()
    result = db.search(query)
    query_time = time.perf_counter() - start

    return {
        "write": write_time,
        "query": query_time,
        "size": get_directory_size(directory),
        "count": len(result),
    }


def print_results(minits, tinyflux):
    table = Table(
        title=f"Benchmark · {TOTAL_POINTS:,} points",
        box=box.ROUNDED,
        header_style="bold cyan",
        border_style="bright_blue",
    )

    table.add_column("Metric", style="bold")
    table.add_column("Minits", justify="right", style="green")
    table.add_column("TinyFlux", justify="right", style="yellow")
    table.add_column("Difference", justify="right", style="bold")

    table.add_row(
        "Write",
        f"{minits['write'] * 1000:.0f} ms",
        f"{tinyflux['write'] * 1000:.0f} ms",
        f"{tinyflux['write'] / minits['write']:.1f}x",
    )

    table.add_row(
        "Query",
        f"{minits['query'] * 1000:.0f} ms",
        f"{tinyflux['query'] * 1000:.0f} ms",
        f"{tinyflux['query'] / minits['query']:.1f}x",
    )

    table.add_row(
        "Disk",
        f"{minits['size'] / TOTAL_POINTS:.1f} B/pt",
        f"{tinyflux['size'] / TOTAL_POINTS:.1f} B/pt",
        f"{tinyflux['size'] / minits['size']:.1f}x",
    )

    console.print()
    console.print(table)


def main():
    minits_results = benchmark_minits()
    tinyflux_results = benchmark_tinyflux()

    print_results(minits_results, tinyflux_results)


if __name__ == "__main__":
    main()
