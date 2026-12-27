#!/usr/bin/env python3
"""top.py ROWS.json JUDGMENT [N]: rejected readers of one judgment by place of their not-waived rows, by rule set, and the diagnostics of the unparsed."""
import collections, json, sys
d = json.load(open(sys.argv[1])); j = int(sys.argv[2]); n = int(sys.argv[3]) if len(sys.argv) > 3 else 10
rows = d[sorted(d)[j - 1]]
rej = [r for r in rows if r["class"] == "rejected"]
rd, rw, kinds = collections.Counter(), collections.Counter(), collections.defaultdict(set)
for r in rej:
    seen = set()
    for k, place, node, cause, c in r["places"]:
        seen.add(place); rw[place] += c; kinds[place].add(f"{k} {node}".strip() + (f" ({cause})" if cause else ""))
    rd.update(seen)
print(f"judgment {j}: {len(rej)} rejected of {len(rows)}")
print("| place | readers | rows | kind |\n|---|---|---|---|")
for p, c in sorted(rd.items(), key=lambda x: (-x[1], x[0]))[:n]: print(f"| `{p}` | {c} | {rw[p]} | {'; '.join(sorted(kinds[p]))} |")
print("\nsets of (rule, cause, kind):")
for s, c in collections.Counter(tuple((x["rule"], x["cause"], x["kind"]) for x in r["not_waived"]) for r in rej).most_common(12): print(f"{c}\t" + "; ".join(" / ".join(x) for x in s))
print("\nfirst message of the unparsed:")
for s, c in collections.Counter(json.loads(r["message"])["message"] if r["message"].endswith("}") else r["message"] for r in rows if r["class"] == "not_parsed").most_common(12): print(f"{c}\t{s[:200]}")
