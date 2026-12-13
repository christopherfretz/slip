#!/usr/bin/env python3
"""Count distinct pin keys by precise refusal class from `slip dump` of EDTS."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path


def range_at(row):
    return row["file"], row["lo"], row["hi"]


def insertion_at(row):
    return row["file"], row["at"], row["side"], row["rank"]


def key_classes(sections, counted_classes=None):
    edit_set = sections["set"]
    codes, sessions = defaultdict(set), defaultdict(set)
    for row in edit_set["reports"]:
        report = row["report"]
        place, message = report["place"], report["message"]
        if place is None or not isinstance(message, str):
            continue
        label, separator, value = message.partition(": ")
        if separator and label == "spell_rejected":
            codes[range_at(place)].add(value)
        elif separator and label == "requal_session":
            sessions[range_at(place)].add(value)

    pins_by_site = {}
    for entry in sections.get("pins", []):
        site = entry["site"]
        if "range" in site:
            pins_by_site[range_at(site["range"])] = entry["pins"]
        else:
            pins_by_site[insertion_at(site["insert"])] = entry["pins"]

    by_key = defaultdict(set)
    ranges = ((range_at(row), row) for row in edit_set["refusals"])
    inserts = (
        (insertion_at(row), row)
        for row in sections.get("insertions", {}).get("refusals", [])
    )
    for tagged_rows in (ranges, inserts):
        for site, row in tagged_rows:
            cause = row["cause"]
            if cause == "no_edit":
                continue
            coarse = row["reason"] if cause == "site_refused" else cause
            precise = coarse
            if coarse == "spell_rejected":
                precise += ":" + (",".join(sorted(codes[site])) or "unnoted")
                if site in sessions:
                    precise += "@" + "+".join(sorted(sessions[site]))
            for key in pins_by_site.get(site, []):
                if counted_classes is None or coarse in counted_classes.get(key, ()):
                    by_key[key].add(precise)
    return by_key


def read_explained_classes(path):
    with path.open() as source:
        return {
            key: set(classes.removeprefix("classes=").split(","))
            for line in source
            if line.startswith("pin\t")
            for _, key, _, classes in [line.strip().split("\t")]
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("edit_set", type=Path, help="JSON output of slip dump")
    parser.add_argument("--pins-explain", type=Path, help="contemporaneous pin classes from the runner")
    parser.add_argument("--key-class", default="spell_rejected:kiln_qualifier_unstable@with_split_segments")
    args = parser.parse_args()
    with args.edit_set.open() as source:
        sections = json.load(source)["sections"]
    explained = read_explained_classes(args.pins_explain) if args.pins_explain else None
    by_key = key_classes(sections, explained)
    if explained is not None and set(explained) != set(by_key):
        parser.error("dump and pins-explain mention different pin keys")
    with_class = {key for key, reasons in by_key.items() if args.key_class in reasons}
    only_class = sorted(key for key in with_class if by_key[key] == {args.key_class})
    counts = Counter(reason for reasons in by_key.values() for reason in reasons)
    print(json.dumps({
        "round": sections["set"]["round"],
        "basis": sections["set"]["basis"],
        "total_pin_keys": len(by_key),
        "keys_by_class": counts,
        "focus_class": args.key_class,
        "focus_keys": len(with_class),
        "focus_only_keys": len(only_class),
        "focus_only_key_ids": only_class,
    }, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
