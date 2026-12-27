#!/usr/bin/env python3
"""stays.py FILE.. : per stay-explain file, the stays by reason and arm (`adl_reach_lost` rows are no stays)."""
import collections, sys
for p in sys.argv[1:]:
    rows = [l.rstrip("\n").split("\t") for l in open(p, encoding="utf-8")]
    s = [r for r in rows if r[0] != "adl_reach_lost"]
    print(f"{p.rsplit('/', 1)[-1]}: stays {len({r[3] for r in s})}, pins {sum(r[0] == 'S6' and r[1] == 'pin' for r in s)}, reach rows {len(rows) - len(s)}")
    for (k, a), n in sorted(collections.Counter((r[0], r[1]) for r in s).items()): print(f"  {k}:{a} {n}")
