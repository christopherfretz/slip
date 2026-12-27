"""shards.py SLIP OUT : each finished judgment's shards, from OUT/snap, as JSON lines in OUT/dump (once).
A judgment is finished when its round file is there or a later judgment has begun. Where the tool wrote a
shard twice in one judgment, the last text counts (watch.py keeps every one, the later ones as NAME@time)."""
import concurrent.futures as cf, json, os, subprocess, sys
env = dict(os.environ, SLIP_HARNESS='1')
FIRST = 1 << 63
def state(s):
    o, v = (s.get('outcome') or {}).get('status'), (s.get('verdict') or {})
    nw = (s.get('causes') or {}).get('not_waived') or []
    if o != 'ok': return 'not_parsed'
    if v.get('kind') == 'verified': return 'verified'
    if v.get('kind') == 'mismatch' and not nw: return 'by_outcome'
    return 'rejected' if v.get('kind') == 'mismatch' else 'unverified'
if __name__ == '__main__':
    slip, out = sys.argv[1:3]
    os.makedirs(out + '/dump', exist_ok=True)
    def one(p): return subprocess.check_output([slip, 'dump', p], env=env)
    for plan in sorted(os.listdir(out + '/snap')):
        base = f'{out}/snap/{plan}'; rounds = sorted(os.listdir(base), key=lambda d: int(d.split('.')[1]))
        for n, d in enumerate(rounds):
            to = f'{out}/dump/{d}.jsonl'; r = d.split('.')[1]
            done = n + 1 < len(rounds) or os.path.exists(f'{out}/rounds/site-ladders-{r}.json') or os.path.exists(out + '/rc')
            if os.path.exists(to) or not done: continue
            last = {}
            for f in sorted(os.listdir(f'{base}/{d}'), key=lambda f: int(f.split('@')[1]) if '@' in f else 0): last[f.split('@')[0]] = f
            twice = sum('@' in f for f in last.values())
            with cf.ThreadPoolExecutor(3) as ex, open(to + '.tmp', 'w') as o:
                for f, t in zip(sorted(last), ex.map(one, [f'{base}/{d}/{last[f]}' for f in sorted(last)])):
                    s = json.loads(t)['sections']; s['shard'] = f; o.write(json.dumps(s) + '\n')
            os.replace(to + '.tmp', to); print('dumped judgment', int(r) - FIRST + 1, 'shards', len(last), 'written twice', twice)
