#!/usr/bin/env python3
"""Join the C-1 projection answers to the recorded D-1 refusal cohort."""

import argparse
from collections import Counter, defaultdict
import gzip
from pathlib import Path
import re


def trace_rows(path):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt") as source:
        for line in source:
            fields = line.rstrip("\n").split("\t")
            if fields[0] != "c1-admit-compare":
                continue
            _, file, lo, hi, _, role, result, keys = fields
            # Match the original stored geometry independently of the hub's root.
            file = file.rsplit("/llvm/src/llvm/", 1)[-1]
            yield (file, lo, hi), role, result, set(filter(None, keys.split(",")))


def category(replies):
    if not replies:
        return "missing"
    if all(reply.startswith("Ok(") for reply in replies):
        return "certified"
    if any(reply.startswith("Ok(") for reply in replies):
        return "mixed"
    return "refused"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("traces", type=Path, nargs="+")
    args = parser.parse_args()
    cohort = Path(__file__).with_name("c1-cohort.tsv")
    replies = defaultdict(set)
    keys = defaultdict(set)
    roles = defaultdict(set)
    for trace in args.traces:
        observer = trace.name.split(".")[0]
        for site, role, result, subjects in trace_rows(trace):
            replies[observer, site].add(result)
            keys[observer, site].update(subjects)
            roles[observer, site].add(role)
    tally = Counter()
    subjects = defaultdict(set)
    refused = Counter()
    for row in cohort.read_text().splitlines():
        observer, file, lo, hi, initial = row.split("\t")
        site = (file.rsplit("/llvm/src/llvm/", 1)[-1], lo, hi)
        readings = replies[observer, site]
        outcome = category(readings)
        tally[observer, initial, outcome] += 1
        subjects[observer, initial, outcome].update(keys[observer, site])
        subjects["all", initial, outcome].update(keys[observer, site])
        for reply in readings:
            if not reply.startswith("Ok("):
                succinct = re.sub(r"DeclId\(\d+\)|Loc\(\d+\)", "<id>", reply)
                refused[observer, initial, succinct] += 1
        print("site", observer, initial, outcome, *site, ",".join(sorted(roles[observer, site])),
              ",".join(sorted(keys[observer, site])), sorted(readings), sep="\t")
    for (observer, initial, outcome), ranges in sorted(tally.items()):
        print("count", observer, initial, outcome, ranges,
              len(subjects[observer, initial, outcome]), sep="\t")
    for (observer, initial, outcome), found in sorted(subjects.items()):
        if observer == "all":
            print("distinct_keys", initial, outcome, len(found), sep="\t")
    for (observer, initial, reason), count in refused.most_common():
        print("reason", observer, initial, reason, count, sep="\t")


if __name__ == "__main__":
    main()
