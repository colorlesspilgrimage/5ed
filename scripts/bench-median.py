#!/usr/bin/env python3
"""Emit a bench.sh-compatible median for five runs on the same workload."""
import csv
import math
import statistics
import sys


def read(path):
    metrics = {}
    with open(path, newline="", encoding="utf8") as data:
        for scene, name, value, unit in csv.reader(data, delimiter="\t"):
            key = (scene, name)
            if key in metrics or not math.isfinite(float(value)):
                raise SystemExit(f"{path}: invalid measurement {scene}/{name}")
            metrics[key] = (float(value), unit)
    if not metrics:
        raise SystemExit(f"{path}: no measurements")
    return metrics


def main(paths):
    if len(paths) != 5:
        raise SystemExit("Usage: bench-median.py run1.tsv run2.tsv run3.tsv run4.tsv run5.tsv")
    runs = [read(path) for path in paths]
    first = runs[0]
    if any(run.keys() != first.keys() for run in runs):
        raise SystemExit("Missing or mismatched measurements")
    for key, (_, unit) in first.items():
        values = [run[key][0] for run in runs]
        if any(run[key][1] != unit for run in runs):
            raise SystemExit(f"Mixed units for {key}")
        if key[1] in {"file_lines", "file_size", "files", "commits", "output_size"} and len(set(values)) != 1:
            raise SystemExit(f"Workload changed for {key}")
        # bench.sh stops waiting for an idle window at 120 s. A timeout
        # only gives a lower bound, so it cannot be used for a ratio.
        if key[1] == "settled" and unit == "ms" and max(values) >= 119000:
            print(f"Excluded {key}: idle timeout", file=sys.stderr)
            continue
        print(*key, f"{statistics.median(values):.12g}", unit, sep="\t")


if __name__ == "__main__":
    main(sys.argv[1:])
