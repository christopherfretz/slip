import os, shutil, sys
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b/crates/slip_digest/tests/"
P = "/Volumes/AgentWork/slip-helper/.build/review-126/d/probes/"
mode, h = sys.argv[1], sys.argv[2]
f = sys.argv[3] if len(sys.argv) > 3 else ""
dst = W + h + "/_/"
if mode == "in":
    for n in sorted(os.listdir(P)):
        if f and not any(n.startswith(x) for x in f.split(",")):
            continue
        shutil.copytree(P + n, dst + "zz_d_" + n)
        if h == "differ" and not os.path.exists(dst + "zz_d_" + n + "/expect.txt"):
            open(dst + "zz_d_" + n + "/expect.txt", "w").write("changed ZZZ_NONE\n")
else:
    for n in os.listdir(dst):
        if n.startswith("zz_d_"):
            shutil.rmtree(dst + n)
