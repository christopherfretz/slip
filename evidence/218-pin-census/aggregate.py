#!/usr/bin/env python3
"""Join typed Map traces to a WP-218 key-site roster."""

import argparse
from collections import Counter, defaultdict
import csv
import re
from pathlib import Path


NOTE = "spell_rejected:admit_image_lookup_failed"


def read_site_observers(path):
    with path.open(newline="") as source:
        return {
            tuple(row[field] for field in ("round", "path", "lo", "hi", "observer"))
            for row in csv.DictReader(source, delimiter="\t")
        }


def read_traces(replay_root, site_observers):
    by_site = defaultdict(set)
    for trace in sorted(replay_root.glob("round-*/*.trace")):
        round_number = trace.parent.name.removeprefix("round-")
        observer = trace.stem
        with trace.open(encoding="utf-8", errors="replace") as rows:
            for line in rows:
                if not line.startswith("wp218\t"):
                    continue
                cols = line.rstrip("\n").split("\t")
                if len(cols) != 15:
                    raise ValueError(f"{trace}: unexpected trace format: {line!r}")
                _, path, lo, hi, error, softened, culprit, image, role, tier, flags, extra, qualifiers, operator, routes = cols
                site = (round_number, path, lo, hi)
                if site_observers is not None and (*site, observer) not in site_observers:
                    continue
                kind = re.match(r"^\w+", error).group()
                category = f"{kind}:lookup" if kind == "Unanswerable" or softened == "true" else f"{kind}:structural"
                by_site[site].add(
                    (category, culprit, image, role, tier, flags, extra, qualifiers, operator, routes)
                )
    return by_site


def name_shapes(typed):
    _, _, _, role, tier, flags, extra, qualifiers, operator, routes = typed
    shapes = {f"role:{role}", f"tier:{tier}"}
    # Kiln WrittenRef flags retain dependency independently of the observed
    # ordinary and selected routes.
    if int(flags) & 1 or int(extra) & 1:
        shapes.add("dependent")
    if int(extra) & 8:
        shapes.add("dependent_call")
    if int(qualifiers) or "qualified:" in routes:
        shapes.add("qualified")
    if operator == "true":
        shapes.add("operator")
    if "directive=true" in routes:
        shapes.add("using_directive")
    if "shadow=true" in routes:
        shapes.add("using_shadow")
    if "adl:" in routes or "adl_friend:" in routes:
        shapes.add("adl")
    if "adl_friend:" in routes:
        shapes.add("adl_friend")
    if "ordinary:" in routes:
        shapes.add("ordinary")
    return shapes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roster", type=Path)
    parser.add_argument("replay", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--require-covered-keys", action="store_true")
    parser.add_argument("--site-observers", type=Path)
    args = parser.parse_args()
    site_observers_path = args.site_observers or args.replay / "site-observers.tsv"
    site_observers = read_site_observers(site_observers_path) if site_observers_path.is_file() else None
    if args.site_observers and site_observers is None:
        raise SystemExit(f"no such observer membership file: {args.site_observers}")
    by_site = read_traces(args.replay, site_observers)
    args.output.mkdir(parents=True, exist_ok=True)
    keys = {}
    errors = defaultdict(set)
    shapes = defaultdict(set)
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
                shapes[key].update(name_shapes(typed))
                writer.writerow((key, row["unit"], *site, row.get("availability", "candidate"), *typed))

    counts = Counter()
    shape_counts = Counter()
    with (args.output / "key-evidence.tsv").open("w", newline="") as dest:
        writer = csv.writer(dest, delimiter="\t", lineterminator="\n")
        writer.writerow(("key", "unit", "key_classes", "typed_signature", "shapes", "untraced_sites"))
        for key, (unit, classes) in sorted(keys.items()):
            signature = "|".join(sorted(errors[key])) or "untraced"
            writer.writerow((key, unit, classes, signature, "|".join(sorted(shapes[key])), len(untraced[key])))
            cohort = "pure" if classes == NOTE else "mixed" if NOTE in classes.split("|") else "candidate"
            counts[cohort, signature] += 1
            for shape in shapes[key]:
                shape_counts[cohort, signature, shape] += 1
    with (args.output / "shapes.tsv").open("w", newline="") as dest:
        writer = csv.writer(dest, delimiter="\t", lineterminator="\n")
        writer.writerow(("cohort", "typed_signature", "shape", "keys"))
        for (cohort, signature, shape), count in sorted(shape_counts.items()):
            writer.writerow((cohort, signature, shape, count))
    if args.require_covered_keys and any(not errors[key] for key in keys):
        missing = sum(not errors[key] for key in keys)
        raise SystemExit(f"{missing} roster keys have no typed observer trace")
    print("cohort\ttyped_signature\tkeys")
    for (cohort, signature), count in sorted(counts.items()):
        print(f"{cohort}\t{signature}\t{count}")


if __name__ == "__main__":
    main()
