#!/usr/bin/env python3
"""moved.py A/rows.json B/rows.json JUDGMENT : readers whose class differs between two runs, and places of r4 rows by cause in each."""
import collections, json, sys
a, b = (json.load(open(p)) for p in sys.argv[1:3]); r = str(sorted(a)[int(sys.argv[3]) - 1])
x, y = ({q["reader"]: q for q in d[r]} for d in (a, b))
print("class A -> class B:", dict(collections.Counter(f'{x[k]["class"]} -> {y[k]["class"]}' for k in x)))
for k in sorted(x):
    if x[k]["class"] != y[k]["class"]: print(f'{x[k]["class"]} -> {y[k]["class"]}\t{k}')
for n, d in (("A", x), ("B", y)):
    c = collections.Counter(p[1] + " " + p[0] + " " + p[2] for q in d.values() if q["class"] == "rejected" for p in q["places"] if p[0] == "derived_indeterminate")
    print(f"{n}: readers with r4 rows", sum(any(m["rule"] == "r4" for m in q["not_waived"]) for q in d.values() if q["class"] == "rejected"))
    print(f"{n}: kinds of r4 rows by readers", dict(collections.Counter(z for q in d.values() if q["class"] == "rejected" for z in {m["kind"] for m in q["not_waived"] if m["rule"] == "r4"})))
    for p, m in c.most_common(12): print(f"  {m}\t{p}")
