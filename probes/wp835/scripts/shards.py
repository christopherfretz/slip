"""shards.py SLIP SNAPDIR OUTDIR : each judgment's shards as JSON lines (once), and judgments.tsv."""
import concurrent.futures as cf, json, os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import cell
env = dict(os.environ, SLIP_HARNESS='1')
def one(p):
    s = json.loads(subprocess.check_output([slip, 'dump', p], env=env))['sections']
    return s
def state(s):
    o, v = (s.get('outcome') or {}).get('status'), (s.get('verdict') or {})
    nw = (s.get('causes') or {}).get('not_waived') or []
    if o != 'ok': return 'not_parsed'
    if v.get('kind') == 'verified': return 'verified'
    if v.get('kind') == 'mismatch' and not nw: return 'by_outcome'
    return 'rejected' if v.get('kind') == 'mismatch' else 'unverified'
if __name__ == '__main__':
    slip, snap, out = sys.argv[1:4]
    os.makedirs(out, exist_ok=True)
    for plan in sorted(os.listdir(snap)):
        for d in sorted(os.listdir(f'{snap}/{plan}')):
            to = f'{out}/{d}.jsonl'
            fs = [f'{snap}/{plan}/{d}/{f}' for f in sorted(os.listdir(f'{snap}/{plan}/{d}')) if '@' not in f]
            if len(fs) < 104 or os.path.exists(to): continue
            with cf.ThreadPoolExecutor(3) as ex, open(to + '.tmp', 'w') as o:
                for s in ex.map(one, fs): o.write(json.dumps(s) + '\n')
            os.replace(to + '.tmp', to)
            print('dumped', d)
