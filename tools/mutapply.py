#!/usr/bin/env python3
"""mutapply.py ID[+ID...] : apply the named mutants of mutate.py to the worktree (no run, no revert); prints the files touched."""
import sys
src = open("/Volumes/AgentWork/slip-helper/.build/review-106/d/tools/mutate.py").read().split("ids = sys.argv")[0]
ns = {"__name__": "mutapply"}
exec(src, ns)
M, SRC = ns["M"], ns["SRC"]
touched = set()
for mid in sys.argv[1].split("+"):
    fn, old, new, cnt = M[mid]
    t = open(SRC + fn).read()
    n = t.count(old)
    if n != cnt:
        sys.exit(f"{mid}: pattern count {n} want {cnt}")
    open(SRC + fn, "w").write(t.replace(old, new))
    touched.add(fn)
print(" ".join("crates/slip_digest/src/" + f for f in sorted(touched)))
