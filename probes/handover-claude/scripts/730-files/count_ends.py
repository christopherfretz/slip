"""Counts the engine runs of the tests that expect a refusal, from the raw rows.
Usage: count_ends.py <rows>. One row per run: test | root | wanted | stop | before -> after | ... | held ... | patch"""
import collections, re, sys
rows = [[x.strip() for x in l.rstrip("\n").split(" | ")] for l in open(sys.argv[1])]
ends, tests, changed, same = collections.Counter(), collections.Counter(), collections.Counter(), collections.Counter()
for r in rows:
    test, stop, values = r[0], r[3], r[4]
    before, after = values.split(" -> ")
    ends[stop] += 1
    tests[test, stop] += 1
    if after == "None":
        assert r[-1] == "patch []", r
        continue
    after = re.fullmatch(r"Some\((.*)\)", after).group(1)
    held = "; ".join(re.sub(r"held | named=\S+| files=\d+", "", x) for x in r if x.startswith("held"))
    (same if after == before else changed)[test, before + " -> " + after, held] += 1
print("runs", len(rows), "| the rest published", sum(same.values()) + sum(changed.values()),
      "| nothing published", ends["base_verified"] + ends["gate_rejected"], "|", dict(ends))
print("\npublished, a value CHANGED:", sum(changed.values()))
for (t, v, h), n in sorted(changed.items()): print(f"{n:4} {t} | {v} | held {h}")
print("\npublished, values equal:", sum(same.values()))
for (t, v, h), n in sorted(same.items()): print(f"{n:4} {t} | {v} | held {h}")
print("\nnothing published:")
for (t, s), n in sorted(tests.items()):
    if s != "refusal_free": print(f"{n:4} {t} | {s}")
