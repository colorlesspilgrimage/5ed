#!/usr/bin/env python3
"""Validate and compare two runs or aggregate five runs of the same workload."""
import csv
import math
import statistics
import sys


WORKLOAD = {"file_lines", "file_size", "files", "commits", "output_size"}


def read(path):
    metrics = {}
    with open(path, newline="", encoding="utf8") as data:
        for scene, name, value, unit in csv.reader(data, delimiter="\t"):
            key = (scene, name)
            number = float(value)
            if (not scene or not name or not unit or key in metrics
                    or not math.isfinite(number) or number < 0
                    or (unit == "frames" and number == 0)):
                raise SystemExit(f"{path}: invalid measurement {scene}/{name}")
            # Older versions of bench.sh returned a lower bound on timeout.
            if name == "settled" and unit == "ms" and number >= 119000:
                raise SystemExit(f"{path}: possible idle timeout in {scene}")
            metrics[key] = (number, unit)
    if not metrics:
        raise SystemExit(f"{path}: no measurements")
    return metrics


def compare(old, new):
    if old.keys() != new.keys():
        raise SystemExit(f"Unmatched measurements: {sorted(old.keys() ^ new.keys())}")
    for key, (baseline, unit) in old.items():
        value, other_unit = new[key]
        if unit != other_unit:
            raise SystemExit(f"Mixed units for {key}")
        if key[1] in WORKLOAD and baseline != value:
            raise SystemExit(f"Workload changed for {key}")
    for (scene, name), (baseline, unit) in old.items():
        value = new[scene, name][0]
        ratio = f"{value / baseline:.2f}x" if baseline else "n/a"
        note = ""
        if baseline and unit == "ms":
            if value > 1.10 * baseline:
                note = "slower"
            elif value < 0.90 * baseline:
                note = "faster"
        print(f"{scene:14} {name:26} {baseline:12.12g} {value:12.12g} {ratio:>8} {unit} {note}")


def main(paths):
    if len(paths) == 3 and paths[0] == "--compare":
        return compare(read(paths[1]), read(paths[2]))
    if len(paths) != 5:
        raise SystemExit("Usage: bench-median.py run1.tsv run2.tsv run3.tsv run4.tsv run5.tsv")
    runs = [read(path) for path in paths]
    first = runs[0]
    if any(run.keys() != first.keys() for run in runs):
        raise SystemExit("Missing or mismatched measurements")
    rows = []
    for key, (_, unit) in first.items():
        values = [run[key][0] for run in runs]
        if any(run[key][1] != unit for run in runs):
            raise SystemExit(f"Mixed units for {key}")
        if key[1] in WORKLOAD and len(set(values)) != 1:
            raise SystemExit(f"Workload changed for {key}")
        rows.append((*key, f"{statistics.median(values):.12g}", unit))
    for row in rows:
        print(*row, sep="\t")


if __name__ == "__main__":
    main(sys.argv[1:])
