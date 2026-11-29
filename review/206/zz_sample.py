import os, sys, time
root = int(sys.argv[1]); out = sys.argv[2]
peak_rss = 0; peak_bins = 0; peak_bins_t = 0
def tree():
    kids = {}
    for p in os.listdir('/proc'):
        if not p.isdigit(): continue
        try:
            s = open(f'/proc/{p}/stat').read()
            ppid = int(s.rsplit(')', 1)[1].split()[1])
            kids.setdefault(ppid, []).append(int(p))
        except Exception: pass
    res = []; st = [root]
    while st:
        x = st.pop(); res.append(x); st.extend(kids.get(x, []))
    return res
while os.path.exists(f'/proc/{root}'):
    rss = 0; bins = 0
    for p in tree():
        try:
            for l in open(f'/proc/{p}/status'):
                if l.startswith('VmRSS:'): rss += int(l.split()[1])
            exe = os.readlink(f'/proc/{p}/exe')
            if '/debug/deps/' in exe: bins += 1
        except Exception: pass
    if rss > peak_rss: peak_rss = rss
    if bins > peak_bins: peak_bins = bins
    open(out, 'w').write(f'peak_tree_rss_kib={peak_rss} peak_concurrent_test_binaries={peak_bins}\n')
    time.sleep(0.2)
