#!/usr/bin/env python3
"""The gate's slices ran, every one of them, and passed.

    python3 -I .github/scripts/check-records.py <dir>

`check` (.github/workflows/ci.yml, spec/harness.md §2.1 "CI") runs this on
the downloaded `gate-*` artifacts. Each work job's `gate-slice.sh` writes a
`record.json` (its arguments, the gate's exit status, each step's seconds,
or null for a step that failed) whatever the gate's verdict. A job whose
gate never ran (a condition, a no-op shell, a step that swallows the
status) writes none, or one that says so, and this fails. The jobs'
results alone cannot tell: they only say the job's steps exited 0.

Fails unless:
  1. every record has `exit_status` 0, and a number of seconds for each
     `--step` it was given;
  2. the steps of all records together are exactly the gate's steps
     (GATE_STEPS, xtask/src/ci.rs `STEPS`; `ci_github` keeps them equal);
  3. a step run with `--shard K/N` is run in exactly the slices 1..N, once
     each, all with the same N, and never also unsliced; a step without
     `--shard` runs in one record (`preflight` runs in every one).
The absence of a record is never a pass.
"""
import json
import pathlib
import sys

GATE_STEPS = (
    "preflight",
    "lint",
    "fmt",
    "clippy",
    "test",
    "kiln",
    "transform",
    "clang-lint",
    "release",
)
EVERY_SLICE = "preflight"


def parse_args(args):
    """The `--step` names and the `--shard (K, N)` of a gate's arguments."""
    steps, shard, i = [], None, 0
    while i < len(args):
        a = args[i]
        if a in ("--step", "--shard") and i + 1 < len(args):
            v = args[i + 1]
            if a == "--step":
                steps.append(v)
            else:
                k, _, n = v.partition("/")
                if not (k.isdigit() and n.isdigit() and 1 <= int(k) <= int(n)):
                    raise ValueError(f"bad --shard `{v}`")
                shard = (int(k), int(n))
            i += 2
        elif a.startswith("--step=") or a.startswith("--shard="):
            raise ValueError(f"`{a}`: the gate's arguments are `--step NAME`, `--shard K/N`")
        else:
            i += 1
    return steps, shard


def is_seconds(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool) and v >= 0


def check(records):
    """The problems with `records` (a list of (name, parsed record))."""
    problems = []
    if not records:
        return ["no record: no slice of the gate ran"]
    unsliced = {}
    sliced = {}
    for name, r in records:
        if not isinstance(r, dict):
            problems.append(f"{name}: not a record")
            continue
        status = r.get("exit_status")
        if status != 0 or isinstance(status, bool):
            problems.append(f"{name}: the gate's exit status is {status!r}, not 0")
        args = r.get("args")
        if not isinstance(args, list) or not all(isinstance(a, str) for a in args):
            problems.append(f"{name}: no argument list")
            continue
        try:
            steps, shard = parse_args(args)
        except ValueError as e:
            problems.append(f"{name}: {e}")
            continue
        if not steps:
            problems.append(f"{name}: no `--step`")
        times = r.get("steps")
        if not isinstance(times, dict):
            times = {}
        for s in steps:
            if not is_seconds(times.get(s)):
                problems.append(f"{name}: step `{s}` has no time ({times.get(s)!r}): it did not pass")
            if s == EVERY_SLICE:
                continue
            if shard is None:
                unsliced.setdefault(s, []).append(name)
            else:
                sliced.setdefault(s, []).append((shard, name))
    ran = set(unsliced) | set(sliced)
    for s in GATE_STEPS:
        if s != EVERY_SLICE and s not in ran:
            problems.append(f"step `{s}` ran in no slice")
    for s in sorted(ran - set(GATE_STEPS)):
        problems.append(f"step `{s}` is not a step of the gate")
    if not any(EVERY_SLICE in parse_args(r.get("args", []))[0] for _, r in records
               if isinstance(r, dict) and isinstance(r.get("args"), list)):
        problems.append(f"step `{EVERY_SLICE}` ran in no slice")
    for s, names in sorted(unsliced.items()):
        if len(names) > 1:
            problems.append(f"step `{s}` ran in {len(names)} records: {', '.join(names)}")
        if s in sliced:
            problems.append(f"step `{s}` ran both sliced and whole")
    for s, parts in sorted(sliced.items()):
        totals = {n for (_, n), _ in parts}
        if len(totals) != 1:
            problems.append(f"step `{s}`: slices disagree on N: {sorted(totals)}")
            continue
        n = totals.pop()
        got = sorted(k for (k, _), _ in parts)
        if got != list(range(1, n + 1)):
            problems.append(f"step `{s}`: slices {got} ran, not 1..{n} once each")
    return problems


def main(argv):
    if len(argv) != 2:
        sys.exit("usage: check-records.py <dir>")
    root = pathlib.Path(argv[1])
    records = []
    for path in sorted(root.rglob("record.json")):
        name = str(path.relative_to(root))
        try:
            records.append((name, json.loads(path.read_text(encoding="utf-8"))))
        except (OSError, ValueError) as e:
            records.append((name, None))
            print(f"{name}: unreadable: {e}", file=sys.stderr)
    for name, r in records:
        if isinstance(r, dict):
            print(f"{name}: {json.dumps({k: r.get(k) for k in ('job', 'args', 'exit_status', 'steps')})}")
    problems = check(records)
    for p in problems:
        print(f"check-records: {p}", file=sys.stderr)
    if problems:
        sys.exit(f"check-records: FAILED ({len(problems)} problems in {len(records)} records)")
    print(f"check-records: ok ({len(records)} records cover the gate's {len(GATE_STEPS)} steps)")


if __name__ == "__main__":
    main(sys.argv)
