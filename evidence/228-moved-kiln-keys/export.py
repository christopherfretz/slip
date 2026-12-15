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
        if args.compare_kiln:
            command.append("--compare-kiln")
        output = subprocess.run(command, check=True, text=True, stdout=subprocess.PIPE, env=env)
        return [json.loads(line) for line in output.stdout.splitlines()]

    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        rows = [row for batch in pool.map(worker, range(args.jobs)) for row in batch]
    rows.sort(key=lambda row: (row["main"], row["command_id"]))
    if not rows or len({row["command_id"] for row in rows}) != len(rows):
        raise ValueError("export must have one row per PLAN observer")
    versions = {(row["plan_kiln"], row["export_kiln"]) for row in rows}
    if len(versions) != 1:
        raise ValueError("export observers disagree on the Kiln versions")
    (plan_kiln, export_kiln), = versions
    if any(Path(row["main"]).is_absolute() or ".." in Path(row["main"]).parts for row in rows):
        raise ValueError("main paths must be relative to the requested source root")

    summary = json.loads((keep / "summary.json").read_text())
    expected = set(summary["sides"]["movers"])
    if {row["command_id"] for row in rows} != {row["observer"] for row in summary["units"]}:
        raise ValueError("PLAN observers differ from the final migration summary")
    matched = {unit for row in rows for unit in row["matched_units"]}
    unkeyable = {unit for row in rows for unit in row["unkeyable_units"]}
    failures = [
        {"main": row["main"], "command_id": row["command_id"], **failure}
        for row in rows
        for failure in sorted(row["unkeyable_details"], key=lambda item: item["unit"])
    ]
    if {failure["unit"] for failure in failures} != unkeyable:
        raise ValueError("unkeyable source records differ from the coverage set")
    if any(
        (path := failure["file"]) is not None and
        (Path(path).is_absolute() or ".." in Path(path).parts)
        for failure in failures
    ):
        raise ValueError("mover paths must be relative to the requested source root")
    counts = {
        "plan_kiln": plan_kiln,
        "export_kiln": export_kiln,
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
    target = args.output.stem.removeprefix("moved-keys-")
    with args.output.with_name(f"unkeyable-{target}.jsonl").open("x") as stream:
        for failure in failures:
            print(json.dumps(failure, separators=(",", ":")), file=stream)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("keep", type=Path)
    parser.add_argument("plan")
    parser.add_argument("source_root", type=Path)
    parser.add_argument("resource", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("-j", "--jobs", type=int, default=4)
    parser.add_argument("--compare-kiln", action="store_true")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be at least one")
    export(args)


if __name__ == "__main__":
    main()
