#!/usr/bin/env python3
"""Export pre-image Kiln identities of the final selected movers from a keep."""
import argparse
import collections
import concurrent.futures
import json
import os
from pathlib import Path
import subprocess


def export(args):
    keep = args.keep.resolve(strict=True)
    root = args.source_root.resolve(strict=True)
    env = os.environ | {"KILN_RESOURCE_DIR": str(args.resource.resolve(strict=True))}
    prefix = [str(args.binary.resolve(strict=True)), str(keep), args.plan, str(root)]

    def worker(index):
        command = [*prefix, str(index), str(args.jobs)]
        output = subprocess.run(command, check=True, text=True, stdout=subprocess.PIPE, env=env)
        return [json.loads(line) for line in output.stdout.splitlines()]

    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        rows = [row for batch in pool.map(worker, range(args.jobs)) for row in batch]
    rows.sort(key=lambda row: (row["main"], row["command_id"]))
    if not rows or len({row["command_id"] for row in rows}) != len(rows):
        raise ValueError("export must have one row per PLAN observer")
    if any(Path(row["main"]).is_absolute() or ".." in Path(row["main"]).parts for row in rows):
        raise ValueError("main paths must be relative to the requested source root")

    summary = json.loads((keep / "summary.json").read_text())
    expected = set(summary["sides"]["movers"])
    if {row["command_id"] for row in rows} != {row["observer"] for row in summary["units"]}:
        raise ValueError("PLAN observers differ from the final migration summary")
    matched = {unit for row in rows for unit in row["matched_units"]}
    unkeyable = {unit for row in rows for unit in row["unkeyable_units"]}
    counts = {
        "observers": len(rows),
        "statuses": collections.Counter(row["status"] for row in rows),
        "pre_inputs": collections.Counter(row["inputs"] for row in rows),
        "observer_input_exceptions": [
            {field: row[field] for field in ("main", "command_id", "status", "inputs")}
            for row in rows
            if row["status"] != "ok" or row["inputs"] != "matched"
        ],
        "plan_mover_units": len(expected),
        "matched_mover_units": len(matched),
        "unmatched_mover_units": sorted(expected - matched),
        "unkeyable_units": sorted(unkeyable),
        "unique_kiln_keys": len({key for row in rows for key in row["moved_keys"]}),
        "observer_key_pairs": sum(len(row["moved_keys"]) for row in rows),
    }
    with args.output.open("x") as stream:
        for row in rows:
            public = {field: row[field] for field in ("main", "command_id", "moved_keys")}
            print(json.dumps(public, separators=(",", ":")), file=stream)
    with args.output.with_suffix(args.output.suffix + ".coverage.json").open("x") as stream:
        json.dump(counts, stream, indent=2, sort_keys=True)
        stream.write("\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("keep", type=Path)
    parser.add_argument("plan")
    parser.add_argument("source_root", type=Path)
    parser.add_argument("resource", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("-j", "--jobs", type=int, default=4)
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be at least one")
    export(args)


if __name__ == "__main__":
    main()
