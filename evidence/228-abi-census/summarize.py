#!/usr/bin/env python3
"""Pair raw Kiln names by Verify key and report observed provider coverage."""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Row:
    symbol: str
    emission: str
    owner: str
    edited: str
    declaration: str
    definition: str

    @classmethod
    def decode(cls, fields):
        name, emission, owner, edited, decl, definition = fields
        return cls(decode(name), emission, owner, edited, decode(decl), decode(definition))

    @property
    def is_provider(self):
        return self.emission in {"emits", "on-use", "definition"} and bool(self.definition)


def decode(value):
    return bytes.fromhex(value).decode("utf-8", "backslashreplace")


def read_side(path, failures):
    rows = defaultdict(set)
    for line in path.read_text().splitlines():
        fields = line.split("\t")
        if fields[0] == "#":
            _, reason, count = fields
            failures[reason] += int(count)
            continue
        key, variant, *details = fields
        rows[key, variant].add(Row.decode(details))
    return rows


def status(observations, before, after):
    pre_providers = [(obs, row) for obs in before for row in before[obs] if row.is_provider]
    post_providers = [(obs, row) for obs in after for row in after[obs] if row.is_provider]
    providers = pre_providers + post_providers
    if any(row.owner in {"readonly", "rebuilt"} for _, row in providers):
        return "provider_in_readonly_or_rebuilt"
    if any(row.emission == "unknown" or not row.symbol for _, *sides in observations for side in sides for row in side):
        return "unknown_emission_or_name"
    if not providers:
        return "no_visible_provider"
    if any(row.owner == "unknown" for _, row in providers):
        return "unknown_provider_ownership"
    if any(not before.get(obs) or not after.get(obs) for obs, _ in providers):
        return "unpaired_provider_observer"
    transitions = {
        (next(iter(old_names)), next(iter(new_names)))
        for _, old, new in observations
        if len(old_names := names(old)) == 1 and len(new_names := names(new)) == 1
    }
    if len({old for old, _ in transitions}) != 1 or len({new for _, new in transitions}) != 1:
        return "inconsistent_symbol_transition"
    if {obs for obs, _ in pre_providers} != {obs for obs, _ in post_providers}:
        return "provider_emission_changed"
    if any(row.edited == "no" for _, row in providers):
        return "visible_provider_in_unchanged_file"
    if any(row.edited == "-" for _, row in providers):
        return "visible_provider_edit_membership_unknown"
    return "all_observed_provider_files_edited"


def names(rows):
    return {row.symbol for row in rows if row.symbol}


def by_observer(directory):
    paths = defaultdict(dict)
    for path in sorted(directory.glob("*.tsv")):
        observer, side, _ = path.name.split(".")
        if side in {"pre", "post"}:
            paths[observer][side] = path
    return paths


def matches(old, new):
    old_names, new_names = names(old), names(new)
    return len(old_names) == len(new_names) == 1 and old_names != new_names


def read_pair(tables, failures):
    return [
        read_side(tables[side], failures) if side in tables else {}
        for side in ("pre", "post")
    ]


def scan(directory, details):
    sides = by_observer(directory)
    failures, missing, stats = Counter(), Counter(), Counter()
    candidates = set()
    stats["changed_symbol_variants"] = 0
    stats["no_visible_provider"] = 0
    stats["provider_in_readonly_or_rebuilt"] = 0
    for tables in sides.values():
        old, new = read_pair(tables, failures)
        missing["observers_missing_pre"] += int("pre" not in tables)
        missing["observers_missing_post"] += int("post" not in tables)
        candidates.update(key for key in old.keys() & new.keys() if matches(old[key], new[key]))
        stats["unpaired_observer_rows"] += len(old.keys() ^ new.keys())
        stats["ambiguous_matched_observer_rows"] += sum(
            len(names(old[key])) != 1 or len(names(new[key])) != 1
            for key in old.keys() & new.keys()
        )

    comparisons = defaultdict(list)
    for observer, tables in sorted(sides.items()):
        old, new = read_pair(tables, Counter())
        for key_variant in (old.keys() | new.keys()) & candidates:
            comparisons[key_variant].append((observer, old.get(key_variant, set()), new.get(key_variant, set())))

    changed_keys = set()
    details.write("key\tvariant\tcoverage\tpre_names\tpost_names\tobservers\tdeclarations\tprovider_files\n")
    for (key, variant), observations in sorted(comparisons.items()):
        before = {obs: old for obs, old, _ in observations if old}
        after = {obs: new for obs, _, new in observations if new}
        transitions = [
            (obs, names(old), names(new))
            for obs, old, new in observations
            if len(names(old)) == len(names(new)) == 1 and names(old) != names(new)
        ]
        if not transitions:
            continue
        changed_keys.add(key)
        coverage = status(observations, before, after)
        stats[coverage] += 1
        stats["changed_symbol_variants"] += 1
        stats[f"changed_variant/{variant}"] += 1
        stats["changed_observer_rows"] += len(transitions)
        declarations = {row.declaration for rows in before.values() for row in rows if row.declaration}
        definitions = {row.definition for rows in before.values() for row in rows if row.is_provider}
        details.write("\t".join([
            key, variant, coverage,
            ",".join(sorted(set().union(*(old for _, old, _ in transitions)))),
            ",".join(sorted(set().union(*(new for _, _, new in transitions)))),
            ",".join(obs for obs, _, _ in transitions),
            " | ".join(sorted(declarations)), " | ".join(sorted(definitions)),
        ]) + "\n")

    stats["unique_changed_entity_keys"] = len(changed_keys)
    stats["observers_with_sidecars"] = len(sides)
    stats["observers_with_both_sides"] = sum(len(tables) == 2 for tables in sides.values())
    stats.update(missing)
    stats.update(failures)
    for label, count in sorted(stats.items()):
        print(f"{label}\t{count}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sidecars", type=Path)
    parser.add_argument("details", type=Path)
    args = parser.parse_args()
    with args.details.open("w") as stream:
        scan(args.sidecars, stream)
