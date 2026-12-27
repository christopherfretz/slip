"""Samples memory and hard-links each verify shard, until OUT/rc exists."""
import os, sys, time
out = sys.argv[1]
mem = open(out + '/memory.tsv', 'a', buffering=1)
snap = out + '/snap'
def stat(n):
    try: return open('/sys/fs/cgroup/' + n).read()
    except OSError: return ''
n, top = 0, 0
while True:
    done = os.path.exists(out + '/rc')
    rss = []
    for p in os.listdir('/proc'):
        if p.isdigit():
            try:
                c = open(f'/proc/{p}/comm').read().strip()
                r = int(open(f'/proc/{p}/statm').read().split()[1]) * 4096
                if c == 'slip' and b'migrate\0run\0' in open(f'/proc/{p}/cmdline','rb').read(): c = 'coordinator'
            except (OSError, IndexError): continue
            rss.append((r, c))
    slip = [r for r, c in rss if c == 'slip']
    co = max([r for r, c in rss if c == 'coordinator'], default=0)
    tool = [r for r, c in rss if c in ('slip', 'coordinator', 'clang', 'clang-19', 'clang++-19')]
    top = max(top, max(slip, default=0))
    s = dict(l.split() for l in stat('memory.stat').splitlines())
    ev = dict(l.split() for l in stat('memory.events').splitlines())
    if n == 0: mem.write('utc\tcgroup_current\tcgroup_anon\tcoordinator\tlargest_worker\tworkers\tsum_tool\toom_kill\n')
    if n % 12 == 0 or done: mem.write('\t'.join(map(str, (time.strftime('%FT%TZ', time.gmtime()), stat('memory.current').strip(), s.get('anon'),
        co, top, len(slip), sum(tool), ev.get('oom_kill')))) + '\n'); top = 0
    n += 1
    shards = out + '/store/shards'
    if os.path.isdir(shards):
        for plan in os.listdir(shards):
            for d in os.listdir(f'{shards}/{plan}'):
                if not d.startswith('verify.'): continue
                to = f'{snap}/{plan[:12]}/{d}'
                os.makedirs(to, exist_ok=True)
                for f in os.listdir(f'{shards}/{plan}/{d}'):
                    src = f'{shards}/{plan}/{d}/{f}'
                    if '.tmp' in f or not os.path.isfile(src): continue
                    try:
                        dst = f'{to}/{f}'
                        if os.path.exists(dst):
                            if os.path.samefile(src, dst): continue
                            dst = f'{dst}@{int(time.time())}'
                        os.link(src, dst)
                    except OSError: pass
    if done: break
    time.sleep(5)
