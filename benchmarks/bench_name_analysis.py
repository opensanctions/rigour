"""Measure throughput of independent analyze_names calls on standard CPython.

Run python -m benchmarks.bench_name_analysis after a release build.
Each pass splits the same number of calls evenly among workers. Time
includes Python argument conversion, result construction and disposal.
"""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from statistics import median
from time import perf_counter

from rigour.names import NameTypeTag, analyze_names

ALIASES = Path(__file__).resolve().parents[1] / "contrib" / "putin_names.txt"


def bench(names: list[str], calls: int, workers: int) -> float:
    def run(count: int) -> None:
        for _ in range(count):
            analyze_names(NameTypeTag.PER, names)

    run(1)  # Initialise the shared tagger before starting threads.
    with ThreadPoolExecutor(max_workers=workers) as pool:

        def elapsed() -> float:
            start = perf_counter()
            list(pool.map(run, [calls // workers] * workers))
            return perf_counter() - start

        elapsed()  # Warm up the workers and their transliterators.
        return median(elapsed() for _ in range(7)) * 1e6 / calls


if __name__ == "__main__":
    aliases = ALIASES.read_text(encoding="utf-8").splitlines()
    cases = [
        (["John Smith"], 16000),
        (["Jean-Luc Dupont", "Владимир Путин", "李小明", "خان"], 4000),
        (aliases, 320),
    ]
    print("Wall time per call (µs, lower is better)")
    print(" names    1 thread   2 threads   4 threads")
    for names, calls in cases:
        times = [bench(names, calls, workers) for workers in (1, 2, 4)]
        print(f"{len(names):6d}" + "".join(f"{t:12.2f}" for t in times))
