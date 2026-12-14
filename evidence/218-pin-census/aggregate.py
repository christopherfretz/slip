#!/usr/bin/env python3
"""Join typed Map traces to a WP-218 key-site roster."""

import argparse
from collections import Counter, defaultdict
import csv
import re
from pathlib import Path


NOTE = "spell_rejected:admit_image_lookup_failed"


def read_traces(replay_root):
    by_site = defaultdict(set)
    for trace in sorted(replay_root.glob("round-*/*.trace")):
        round_number = trace.parent.name.removeprefix("round-")
        with trace.open(encoding="utf-8", errors="replace") as rows:
            for line in rows:
                if not line.startswith("wp218\t"):
                    continue
                cols = line.rstrip("\n").split("\t")
                if len(cols) != 15:
                    raise ValueError(f"{trace}: unexpected trace format: {line!r}")
                _, path, lo, hi, error, softened, culprit, image, role, tier, flags, extra, qualifiers, operator, routes = cols
                kind = re.match(r"^\w+", error).group()
                category = f"{kind}:lookup" if kind == "Unanswerable" or softened == "true" else f"{kind}:structural"
                by_site[(round_number, path, lo, hi)].add(
                    (category, culprit, image, role, tier, flags, extra, qualifiers, operator, routes)
                )
    return by_site


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roster", type=Path)
    parser.add_argument("replay", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--require-covered-keys", action="store_true")
    args = parser.parse_args()
    by_site = read_traces(args.replay)
    args.output.mkdir(parents=True, exist_ok=True)
    keys = {}
    errors = defaultdict(set)
    untraced = defaultdict(set)

    with args.roster.open(newline="") as source, (args.output / "site-evidence.tsv").open("w", newline="") as dest:
        writer = csv.writer(dest, delimiter="\t", lineterminator="\n")
        writer.writerow(("key", "unit", "round", "path", "lo", "hi", "availability", "class", "culprit", "image", "role", "tier", "flags", "extra", "qualifiers", "operator", "routes"))
        for row in csv.DictReader(source, delimiter="\t"):
            key = row["key"]
            classes = row.get("key_classes") or "raw-candidate"
            keys[key] = row["unit"], classes
            site = tuple(row[field] for field in ("round", "path", "lo", "hi"))
            traces = by_site.get(site, ())
            if not traces:
                untraced[key].add(site)
            for typed in sorted(traces):
                errors[key].add(typed[0])
                writer.writerow((key, row["unit"], *site, row.get("availability", "candidate"), *typed))

    counts = Counter()
    with (args.output / "key-evidence.tsv").open("w", newline="") as dest:
        writer = csv.writer(dest, delimiter="\t", lineterminator="\n")
        writer.writerow(("key", "unit", "key_classes", "typed_signature", "untraced_sites"))
        for key, (unit, classes) in sorted(keys.items()):
            signature = "|".join(sorted(errors[key])) or "untraced"
            writer.writerow((key, unit, classes, signature, len(untraced[key])))
            cohort = "pure" if classes == NOTE else "mixed" if NOTE in classes.split("|") else "candidate"
            counts[cohort, signature] += 1
    if args.require_covered_keys and any(not errors[key] for key in keys):
        missing = sum(not errors[key] for key in keys)
        raise SystemExit(f"{missing} roster keys have no typed observer trace")
    print("cohort\ttyped_signature\tkeys")
    for (cohort, signature), count in sorted(counts.items()):
        print(f"{cohort}\t{signature}\t{count}")


if __name__ == "__main__":
    main()
