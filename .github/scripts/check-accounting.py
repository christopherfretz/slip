#!/usr/bin/env python3
"""Every item of a sliced test step ran in exactly one slice and passed.

    python3 -I .github/scripts/check-accounting.py --step test --step kiln <dir>

`check` (.github/workflows/ci.yml, spec/harness.md §2.1 "CI") runs this on
the downloaded `gate-*` artifacts. With `--accounting <dir>` each slice of
the `test` and `kiln` steps writes `<step>.<K>-of-<N>.json`
(docs/design/notes/258r2-test-step-accounting.md §6): the step's complete
sorted item list as that slice computed it (a split binary's tests as
`<key>::<test>`), the items it ran and whether each passed, the binaries
not in the gate, and the work run once per step (`once`, the kiln step's
clippy). The files are found anywhere under <dir>.

Fails unless, for each named step:
  1. at least one file exists, and every file has `ok: true` and
     `mode: "deferred"`;
  2. every `k` and `n` is an integer (JSON `true` is not 1), all files
     agree on `n`, and their `k` values are exactly 1..n, each once, as
     integers (and match the file's name);
  3. all files hold the same `items` and the same `not_in_gate`;
  4. every item is in exactly one file's `ran`, with `ok: true`, and no
     `ran` entry is outside `items`;
  5. every name in any `once` appears in exactly one file.
It compares sets and holds no model of the gate. The absence of a file is
never a pass.
"""
import json
import pathlib
import re
import sys

NAME = re.compile(r"^([a-z-]+)\.([0-9]+)-of-([0-9]+)\.json$")


def is_int(v):
    """A JSON integer: Python's `bool` is an `int`, and is not one here."""
    return isinstance(v, int) and not isinstance(v, bool)


def load(dir_):
    """`{step: [(path, record)]}` of every accounting file under `dir_`."""
    found = {}
    for path in sorted(pathlib.Path(dir_).rglob("*.json")):
        m = NAME.match(path.name)
        if not m:
            continue
        with open(path, encoding="utf-8") as f:
            rec = json.load(f)
        found.setdefault(m.group(1), []).append((path, (int(m.group(2)), int(m.group(3))), rec))
    return found


def check_step(step, files):
    """The failures of one step's files (empty when they prove the union)."""
    bad = []
    if not files:
        return [f"{step}: no accounting file"]
    ks, ns = [], set()
    items, not_in_gate = None, None
    ran = {}
    once = {}
    for path, (fk, fn), rec in files:
        where = f"{step}: {path}"
        if not isinstance(rec, dict) or rec.get("schema") != 1:
            bad.append(f"{where}: not a schema 1 accounting file")
            continue
        if rec.get("step") != step:
            bad.append(f"{where}: names step {rec.get('step')!r}")
        if rec.get("ok") is not True:
            bad.append(f"{where}: the slice did not pass (ok: {rec.get('ok')!r})")
        if rec.get("mode") != "deferred":
            bad.append(f"{where}: mode {rec.get('mode')!r}, not deferred")
        shard = rec.get("shard") or {}
        k, n = shard.get("k"), shard.get("n")
        if not is_int(k) or not is_int(n):
            bad.append(f"{where}: shard k {k!r} / n {n!r} is not a pair of integers")
        elif (k, n) != (fk, fn):
            bad.append(f"{where}: holds shard {k}/{n}")
        ks.append(k)
        ns.add(n)
        these = rec.get("items")
        if not isinstance(these, list):
            bad.append(f"{where}: no items")
            these = []
        if len(set(these)) != len(these):
            bad.append(f"{where}: an item listed twice")
        if items is None:
            items = these
        elif sorted(these) != sorted(items):
            bad.append(f"{where}: its items differ from another slice's")
        nig = sorted(rec.get("not_in_gate") or [])
        if not_in_gate is None:
            not_in_gate = nig
        elif nig != not_in_gate:
            bad.append(f"{where}: its not_in_gate differs from another slice's")
        for entry in rec.get("ran") or []:
            ran.setdefault(entry.get("item"), []).append((path, entry.get("ok")))
        for name in rec.get("once") or []:
            once.setdefault(name, []).append(path)
    if not all(is_int(k) for k in ks) or not all(is_int(n) for n in ns):
        pass  # each file that holds one is a failure above
    elif len(ns) != 1:
        bad.append(f"{step}: the slices disagree on n: {sorted(ns)}")
    else:
        (n,) = ns
        if sorted(ks) != list(range(1, n + 1)):
            bad.append(f"{step}: slices {sorted(ks)} are not 1..{n}, each once")
    items = items or []
    for item in items:
        got = ran.get(item, [])
        if len(got) != 1:
            bad.append(f"{step}: `{item}` ran in {len(got)} slices")
        elif got[0][1] is not True:
            bad.append(f"{step}: `{item}` did not pass in {got[0][0]}")
    for item in ran:
        if item not in items:
            bad.append(f"{step}: `{item}` ran but is not an item")
    for name, where in once.items():
        if len(where) != 1:
            bad.append(f"{step}: `{name}` ran once in {len(where)} slices")
    return bad


def main(argv):
    steps, dirs, i = [], [], 0
    while i < len(argv):
        if argv[i] == "--step" and i + 1 < len(argv):
            steps.append(argv[i + 1])
            i += 2
        else:
            dirs.append(argv[i])
            i += 1
    if not steps or len(dirs) != 1:
        sys.exit("usage: check-accounting.py --step <step>... <dir>")
    found = load(dirs[0])
    bad = []
    for step in steps:
        files = found.get(step, [])
        bad.extend(check_step(step, files))
        if files:
            print(f"{step}: {len(files)} accounting file(s)")
    for line in bad:
        print(f"check-accounting: {line}", file=sys.stderr)
    if bad:
        sys.exit(1)
    print("check-accounting: every item ran in exactly one slice and passed")


if __name__ == "__main__":
    main(sys.argv[1:])
