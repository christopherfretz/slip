import os, shutil, sys
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211/crates/slip_digest/tests/"
P = "/Volumes/AgentWork/slip-helper/.build/review-211/probes/"
mode, h = sys.argv[1], sys.argv[2]
f = sys.argv[3] if len(sys.argv) > 3 else ""
dst = W + h + "/_/"
if mode == "in":
    for n in sorted(os.listdir(P)):
        if f and not any(n.startswith(x) for x in f.split(",")):
            continue
        shutil.copytree(P + n, dst + "zz_r_" + n)
else:
    for n in os.listdir(dst):
        if n.startswith("zz_r_"):
            shutil.rmtree(dst + n)
