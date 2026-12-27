#!/usr/bin/env python3
"""only.py ROWS.json : per judgment, rejected readers with a row at Hashing.h:366, those held by nothing else, and those with `changed` rows."""
import json, sys
d = json.load(open(sys.argv[1]))
print("| judgment | rejected | with a row at Hashing.h:366 | held by that place alone | with `changed` rows |\n|---|---|---|---|---|")
for j, r in enumerate(sorted(d), 1):
    rej = [x for x in d[r] if x["class"] == "rejected"]
    h = [x for x in rej if any("Hashing.h:366" in p[1] for p in x["places"])]
    print(f"| {j} | {len(rej)} | {len(h)} | {sum(all('Hashing.h:366' in p[1] for p in x['places']) for x in h)} | {sum(any(n['kind'] == 'changed' for n in x['not_waived']) for x in rej)} |")
