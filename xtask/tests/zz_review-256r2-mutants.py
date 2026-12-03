import sys
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-256r2/"
M = {
    # ME (mine): two runs count as one when their env is equal, whatever
    # their OUT_DIR (S2's two runs have the same env, other OUT_DIRs).
    "ME": ("xtask/src/test_runner.rs",
           "        if !distinct.contains(&run) {\n",
           "        if !distinct.iter().any(|d| d.env == run.env) {\n"),
}
f, a, b = M[sys.argv[1]]
p = W + f
t = open(p).read()
assert t.count(a) == 1, (sys.argv[1], t.count(a))
open(p, "w").write(t.replace(a, b))
print(f)
