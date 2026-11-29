# Samples, every 0.1 s, the xtask `ci` process: its direct non-cargo children
# (test binaries / runner wrappers) and the RSS of its whole tree.
import os, sys, time
root = int(sys.argv[1]); out = sys.argv[2]
peak_rss = 0; peak_kids = 0; samples = 0
def table():
    kids = {}; info = {}
    for p in os.listdir('/proc'):
        if not p.isdigit(): continue
        try:
            s = open(f'/proc/{p}/stat').read()
            rest = s.rsplit(')', 1)[1].split()
            ppid = int(rest[1]); comm = s[s.index('(')+1:s.rindex(')')]
            kids.setdefault(ppid, []).append(int(p)); info[int(p)] = comm
        except Exception: pass
    return kids, info
def tree(kids, r):
    res = []; st = [r]
    while st:
        x = st.pop(); res.append(x); st.extend(kids.get(x, []))
    return res
xt = None
while os.path.exists(f'/proc/{root}'):
    kids, info = table()
    if xt is None or not os.path.exists(f'/proc/{xt}'):
        xt = None
        for p in tree(kids, root):
            try:
                a = open(f'/proc/{p}/cmdline','rb').read().split(b'\0')
                if a[0].endswith(b'/debug/xtask') and len(a) > 1 and a[1] == b'ci': xt = p
            except Exception: pass
    if xt is not None:
        direct = [c for c in kids.get(xt, []) if info.get(c) not in ('cargo',)]
        n = len(direct)
        rss = 0
        for p in tree(kids, xt):
            try:
                for l in open(f'/proc/{p}/status'):
                    if l.startswith('VmRSS:'): rss += int(l.split()[1])
            except Exception: pass
        if n: samples += 1
        peak_kids = max(peak_kids, n); peak_rss = max(peak_rss, rss)
        open(out, 'w').write(f'peak_direct_children={peak_kids} peak_tree_rss_kib={peak_rss} samples_with_children={samples}\n')
    time.sleep(0.1)
