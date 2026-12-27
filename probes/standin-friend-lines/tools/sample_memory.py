"""Every 5 s: coordinator RSS, largest worker RSS, sum of RSS of the run's process tree, container anon (KiB)."""
import os, sys, time
root, out = int(sys.argv[1]), open(sys.argv[2], "w", buffering=1)
out.write("t\tcoordinator_kib\tlargest_worker_kib\tall_rss_kib\tprocs\tcontainer_anon_kib\n")
def rss(p):
    try:
        for l in open(f"/proc/{p}/status"):
            if l.startswith("VmRSS"): return int(l.split()[1])
    except OSError: pass
    return 0
def kids(p):
    r = []
    try:
        for t in os.listdir(f"/proc/{p}/task"):
            r += map(int, open(f"/proc/{p}/task/{t}/children").read().split())
    except OSError: pass
    return r
t0 = time.time()
while os.path.exists(f"/proc/{root}"):
    tree, todo = [], kids(root)
    while todo:
        p = todo.pop(); tree.append(p); todo += kids(p)
    c, w = rss(root), [rss(p) for p in tree]
    try: anon = next(int(l.split()[1]) // 1024 for l in open("/sys/fs/cgroup/memory.stat") if l.startswith("anon "))
    except (OSError, StopIteration): anon = 0
    out.write(f"{time.time()-t0:.0f}\t{c}\t{max(w, default=0)}\t{c+sum(w)}\t{1+len(w)}\t{anon}\n")
    time.sleep(5)
