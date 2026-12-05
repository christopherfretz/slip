#!/usr/bin/env python3
"""The real test steps' binary lists, read from the gate's accounting files.

    python3 -I .github/scripts/check-step-lists.py bench/ci-shards.toml <dir>

`check` (.github/workflows/ci.yml, spec/harness.md §2.1 "CI") runs this
after check-accounting.py, on the same downloaded `gate-*` artifacts. Until
WP-258 fix round 4, three `ci_github` tests made these checks by running
`xtask ci --list-binaries kiln`. That build of the Kiln crates' tests ran
in the `test` job. The `kiln` slices already build and list those
binaries, and their accounting files hold the list (`items`), so the
checks moved here (ruling (a) of the round's cost question). Fix round 5
moved the `test` halves too (re-check e Q4): the `test` job's accounting
file `test.1-of-1.json` holds that step's list, so `ci_github` no longer
builds and lists the workspace's tests (A0) to check it. The exact cover of
the slices stays in `ci_github`, on synthetic lists.

A binary is an item's first three `::` parts: the timing key
`<package>::<kind>::<target>` (a split binary's tests are
`<key>::<test>`). Fails unless:
  1. the `kiln` step lists more than 10 binaries, one of them
     `slip_kiln::…`, and the `test` step more than 10, one of them
     `xtask::test::ci_github` (formerly `list_binaries_names_the_steps`
     and `the_real_steps_slices_cover_them`);
  2. each step's items are sorted and unique
     (`the_real_steps_slices_cover_them`);
  3. no binary is in both steps (`list_binaries_names_the_steps`);
  4. no item of a step belongs to a binary in that step's `not_in_gate`
     (`list_binaries_names_the_steps`);
  5. every `[split]` name of the cost table is a binary of one of the steps
     (`the_checked_in_cost_table_parses_and_names_real_binaries`).
The absence of a step's files is never a pass.
"""
import json
import pathlib
import re
import sys
import tomllib

NAME = re.compile(r"^(test|kiln)\.([0-9]+)-of-([0-9]+)\.json$")


def binary(item):
    """The timing key an item belongs to."""
    return "::".join(item.split("::")[:3])


def load(dir_):
    """`{step: (items, not_in_gate)}` of the first accounting file of each step.

    check-accounting.py has already failed the run unless every slice of a
    step holds the same `items` and `not_in_gate`.
    """
    found = {}
    for path in sorted(pathlib.Path(dir_).rglob("*.json")):
        m = NAME.match(path.name)
        if not m or m.group(1) in found:
            continue
        with open(path, encoding="utf-8") as f:
            rec = json.load(f)
        found[m.group(1)] = (list(rec.get("items") or []), list(rec.get("not_in_gate") or []))
    return found


def check(table, found):
    """The failures (empty when every check holds)."""
    bad = []
    for step in ("test", "kiln"):
        if step not in found:
            bad.append(f"{step}: no accounting file")
    if bad:
        return bad
    bins = {step: {binary(i) for i in items} for step, (items, _) in found.items()}
    kiln = bins["kiln"]
    for step in ("test", "kiln"):
        if len(bins[step]) <= 10:
            bad.append(f"{step}: {len(bins[step])} binaries, not more than 10: {sorted(bins[step])}")
    if not any(b.startswith("slip_kiln::") for b in kiln):
        bad.append(f"kiln: no `slip_kiln::` binary: {sorted(kiln)}")
    if "xtask::test::ci_github" not in bins["test"]:
        bad.append(f"test: no `xtask::test::ci_github` binary: {sorted(bins['test'])}")
    for step, (items, not_in_gate) in found.items():
        if items != sorted(set(items)):
            bad.append(f"{step}: its items are not sorted and unique")
        for item in items:
            if binary(item) in not_in_gate:
                bad.append(f"{step}: `{item}` is not in the gate (`not_in_gate`)")
    for b in sorted(bins["test"] & kiln):
        bad.append(f"`{b}` is in both steps")
    for b in sorted(table.get("split") or {}):
        if b not in bins["test"] | kiln:
            bad.append(f"[split] names `{b}`, which no step runs")
    return bad


def main(argv):
    if len(argv) != 2:
        sys.exit("usage: check-step-lists.py <bench/ci-shards.toml> <dir>")
    with open(argv[0], "rb") as f:
        table = tomllib.load(f)
    found = load(argv[1])
    bad = check(table, found)
    for line in bad:
        print(f"check-step-lists: {line}", file=sys.stderr)
    if bad:
        sys.exit(1)
    n = {step: len({binary(i) for i in found[step][0]}) for step in found}
    print(f"check-step-lists: test {n['test']} and kiln {n['kiln']} binaries hold the checks")


if __name__ == "__main__":
    main(sys.argv[1:])
