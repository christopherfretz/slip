#!/usr/bin/env python3
"""side.py A/rows.json B/rows.json : the counts of two runs side by side, per judgment."""
import collections, json, sys
a, b = (json.load(open(p)) for p in sys.argv[1:3])
def cell(d, r):
    if r not in d: return "- | - | -"
    c = collections.Counter(x["class"] for x in d[r])
    return f"{c['verified'] + c['vbo']} ({c['verified']}+{c['vbo']}) | {c['rejected']} | {c['not_parsed']}"
print("| Judgment | A accepted | A rejected | A not parsed | B accepted | B rejected | B not parsed |\n|---|---|---|---|---|---|---|")
for j, r in enumerate(sorted(set(a) | set(b)), 1): print(f"| {j} | {cell(a, r)} | {cell(b, r)} |")
