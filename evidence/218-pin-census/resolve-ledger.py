#!/usr/bin/env python3
"""Recover the exact lookup-pin cohort from a pre-preview SupportTests ledger."""

import argparse
from collections import Counter, defaultdict
import csv
from dataclasses import dataclass
from itertools import combinations
import json
from pathlib import Path


LOOKUP = "admit_image_lookup_failed"
ANCHOR = "anchor_unnamed"
SPELL = "spell_rejected"
NOTE = f"{SPELL}:{LOOKUP}"


@dataclass(frozen=True)
class Refusal:
    reason: str
    deferrable: bool
    path: str
    lo: str
    hi: str
    spell: str
    keys: tuple[str, ...]


@dataclass(frozen=True)
class Constraint:
    label: str
    sites: list[int]
    minimum: int
    maximum: int


def propagate(values, constraints):
    """Apply each exact count or bound until no further sites are forced."""
    changed = True
    while changed:
        changed = False
        branch = None
        for rule in constraints:
            active = sum(values[i] == 1 for i in rule.sites)
            unknown = [i for i in rule.sites if values[i] is None]
            if active > rule.maximum or active + len(unknown) < rule.minimum:
                return False, rule.label
            if not unknown or (active >= rule.minimum and active + len(unknown) <= rule.maximum):
                continue
            if active == rule.maximum or active + len(unknown) == rule.minimum:
                value = int(active < rule.maximum)
                for i in unknown:
                    values[i] = value
                changed = True
            elif branch is None or len(unknown) < len(branch):
                branch = unknown
    return True, branch[0] if branch else None


def feasible(values, constraints):
    valid, branch = propagate(values, constraints)
    if not valid or branch is None:
        return valid
    for option in (0, 1):
        candidate = values.copy()
        candidate[branch] = option
        if feasible(candidate, constraints):
            return True
    return False


def pin_ledger(path):
    coarse_totals = {}
    keyset = {}
    with path.open(encoding="utf-8") as source:
        for line in source:
            fields = line.rstrip("\n").split("\t")
            if fields[0] == "class":
                coarse_totals[fields[1]] = int(fields[2].removeprefix("sites="))
            if fields[0] == "pin":
                keyset[fields[1]] = (
                    int(fields[2].removeprefix("sites=")),
                    fields[3].removeprefix("classes=").split(","),
                )
    return coarse_totals, keyset


class Round:
    def __init__(self, r, rows, ledger, summary):
        self.number = r
        self.rows = rows
        self.pre_pin = summary["m4.rq.judge.pre_pin"]
        assert self.pre_pin and summary["m4.rq.judge.passes"] == 0
        assert summary["fallback_total"] == 0 and summary["m4.rq.judge.pair_pins"] == 0
        coarse_totals, self.keys = pin_ledger(ledger)
        by_class = defaultdict(list)
        by_key = defaultdict(list)
        by_spell = defaultdict(list)
        self.key_classes = defaultdict(list)
        self.key_spells = defaultdict(list)
        self.values = [None if row.deferrable else 1 for row in rows]
        self.constraints = []
        for i, row in enumerate(rows):
            by_class[row.reason].append(i)
            if row.spell:
                by_spell[row.spell].append(i)
            for key in row.keys:
                by_key[key].append(i)
                self.key_classes[key, row.reason].append(i)
                if row.spell:
                    self.key_spells[key, row.spell].append(i)
        for cls, sites in by_class.items():
            n = coarse_totals.get(cls, 0)
            self.constraints.append(Constraint(cls, sites, n, n))
        for code, sites in by_spell.items():
            n = self.pre_pin.get(f"{SPELL}:{code}", 0)
            self.constraints.append(Constraint(code, sites, n, n))
        for key, sites in by_key.items():
            n, _ = self.keys.get(key, (0, ()))
            self.constraints.append(Constraint(key, sites, n, n))
        for (key, cls), sites in self.key_classes.items():
            n, classes = self.keys.get(key, (0, ()))
            lower, upper = (1, n) if cls in classes else (0, 0)
            self.constraints.append(Constraint(f"{key}:{cls}", sites, lower, upper))
        valid, reason = propagate(self.values, self.constraints)
        assert valid, (self.number, reason)

    def constrain_code(self, key, code, present):
        sites = self.key_spells[key, code]
        return Constraint(f"{key}:{code}", sites, 1 if present else 0, len(sites) if present else 0)


def final_s6(root, ordinal):
    result = {}
    for line in (root / f"stay-explain.{ordinal}").read_text().splitlines():
        parts = line.split("\t")
        if parts[:2] == ["S6", "pin"]:
            result[parts[3]] = parts[2]
    return result


def geometry(file, nondeferable):
    rounds = defaultdict(list)
    with file.open(newline="") as source:
        for r, reason, optional, path, lo, hi, spell, keys in csv.reader(source, delimiter="\t"):
            can_defer = optional == "true" and (r, path, lo, hi) not in nondeferable
            rounds[int(r)].append(
                Refusal(reason, can_defer, path, lo, hi, spell, tuple(filter(None, keys.split(","))))
            )
    return rounds


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("store", type=Path)
    parser.add_argument("geometry", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--nondeferable", type=Path)
    args = parser.parse_args()
    store, output = args.store, args.output
    nondeferable = set()
    if args.nondeferable:
        with args.nondeferable.open(newline="") as source:
            nondeferable = {
                tuple(row[field] for field in ("round", "path", "lo", "hi"))
                for row in csv.DictReader(source, delimiter="\t")
                if int(row["without_offer"]) > 0
            }
    output.mkdir(parents=True, exist_ok=True)
    summary = json.loads((store / "summary.json").read_text())
    root = store / "migrate-store"
    final = final_s6(root, summary["rounds_run"])
    expected = {
        frozenset(classes.split(",")): count
        for classes, count in summary["stayer_census"]["pinned_by_class"].items()
        if NOTE in classes.split(",")
    }
    rounds = {
        r: Round(r, rows, root / f"pins-explain.{r}", summary["rounds"][r - 1])
        for r, rows in sorted(geometry(args.geometry, nondeferable).items())
    }
    seen = set()
    cohort = {}
    undecided = []
    for r, round in rounds.items():
        for key, (_, coarse) in round.keys.items():
            if key in seen or key not in final or SPELL not in coarse:
                continue
            sites = round.key_classes[key, SPELL]
            possible = {round.rows[i].spell for i in sites if round.values[i] != 0}
            if LOOKUP not in possible:
                continue
            certain = {round.rows[i].spell for i in sites if round.values[i] == 1}
            if len(possible) == 1:
                certain = possible
            cohort[key] = (r, set(coarse) - {SPELL}, certain | {LOOKUP})
            still_possible = possible - certain - {LOOKUP}
            if still_possible:
                assert still_possible == {ANCHOR}, (key, still_possible)
                undecided.append(key)
        seen.update(round.keys)
    # A possible member uses a genuine raw lookup refusal. Its membership is
    # exact once this upper bound has the published total cardinality.
    assert len(cohort) == sum(expected.values()), (len(cohort), expected)

    mixed_expected = expected[frozenset((NOTE, f"{SPELL}:{ANCHOR}"))]
    already_mixed = sum(
        coarse == set() and codes == {LOOKUP, ANCHOR} for _, coarse, codes in cohort.values()
    )
    undecided_rounds = sorted({cohort[key][0] for key in undecided})
    assignments = []
    for overlapping in combinations(undecided, mixed_expected - already_mixed):
        enabled = set(overlapping)
        extra = defaultdict(list)
        for key in undecided:
            r, _, _ = cohort[key]
            round = rounds[r]
            extra[r].append(round.constrain_code(key, LOOKUP, True))
            extra[r].append(round.constrain_code(key, ANCHOR, key in enabled))
        if all(feasible(rounds[r].values.copy(), rounds[r].constraints + extra[r]) for r in undecided_rounds):
            assignments.append(enabled)
    assert len(assignments) == 1, assignments
    for key in assignments[0]:
        cohort[key][2].add(ANCHOR)

    classes = {key: frozenset(coarse | {f"{SPELL}:{code}" for code in spells})
               for key, (_, coarse, spells) in cohort.items()}
    assert Counter(classes.values()) == expected, Counter(classes.values())
    for key, (r, _, spells) in cohort.items():
        round = rounds[r]
        round.constraints.append(round.constrain_code(key, LOOKUP, True))
        for (pin, code) in round.key_spells:
            if pin == key and code != LOOKUP:
                round.constraints.append(round.constrain_code(key, code, code in spells))
    for round in rounds.values():
        valid, reason = propagate(round.values, round.constraints)
        assert valid, (round.number, reason)

    def can_be(round, i, value):
        if round.values[i] is not None:
            return round.values[i] == value
        trial = round.values.copy()
        trial[i] = value
        return feasible(trial, round.constraints)

    with (output / "keys.tsv").open("w", newline="") as dest:
        writer = csv.writer(dest, delimiter="\t", lineterminator="\n")
        writer.writerow(("key", "unit", "round", "key_classes"))
        for key, (r, _, _) in sorted(cohort.items()):
            writer.writerow((key, final[key], r, "|".join(sorted(classes[key]))))
    with (output / "key-sites.tsv").open("w", newline="") as dest:
        writer = csv.writer(dest, delimiter="\t", lineterminator="\n")
        writer.writerow(("round", "key", "unit", "path", "lo", "hi", "key_classes", "availability"))
        for r, round in rounds.items():
            for i, row in enumerate(round.rows):
                participating = [key for key in row.keys if key in cohort and cohort[key][0] == r]
                if row.spell != LOOKUP or not participating or not can_be(round, i, 1):
                    continue
                status = "possible" if can_be(round, i, 0) else "active"
                for key in participating:
                    writer.writerow((r, key, final[key], row.path, row.lo, row.hi, "|".join(sorted(classes[key])), status))
    print(f"{len(cohort)} keys, {expected[frozenset((NOTE,))]} pure, {len(cohort) - expected[frozenset((NOTE,))]} mixed")


if __name__ == "__main__":
    main()
