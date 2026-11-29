import sys
sys.path.insert(0, "/Volumes/AgentWork/slip-helper/.build/review-172/b/mut")
from mutants import M, W
mid = sys.argv[1]
for (i, g, f, old, new) in M:
    if i == mid:
        p = W + f
        s = open(p).read()
        n = s.count(old)
        if n != 1:
            print(f"BADCOUNT {n}"); sys.exit(2)
        s = s.replace(old, new)
        # H7 / Q6: use the early lists in Output so it is not dead code
        if i in ("H7", "Q6-S5-before-ownlists"):
            o2 = "        (output.owned_lists, output.owned_unkeyed) = crate::owned_lists::lists(&mut w);"
            assert s.count(o2) == 1
            s = s.replace(o2, "        (output.owned_lists, output.owned_unkeyed) = zz_ol;")
        open(p, "w").write(s)
        print(g, f); sys.exit(0)
print("NOMUT"); sys.exit(3)
