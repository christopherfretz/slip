# usage: zz_eqlist.py <tag> <jsonl>  -> writes logs/<tag>.lists.json: {pkg|kind|name: {exe, tests:[...], ignored:[...]}}
import json, sys, subprocess, os
tag, path = sys.argv[1], sys.argv[2]
CR = '/Volumes/AgentWork/slip-helper/scripts/capped-run.sh'
res = {}
env = dict(os.environ, SLIP_TEST_RSS_CAP_KB='6291456')
for k in list(env):
    if k.startswith('CARGO_TARGET_') and k.endswith('_RUNNER'): del env[k]
for line in open(path):
    line = line.strip()
    if not line.startswith('{'): continue
    m = json.loads(line)
    if m.get('reason') != 'compiler-artifact' or not m.get('profile', {}).get('test') or not m.get('executable'): continue
    pkg = m['package_id'].split('#')[0].rsplit('/', 1)[-1]
    t = m['target']; key = f"{pkg}|{','.join(t['kind'])}|{t['name']}"
    cwd = os.path.dirname(m['manifest_path'])
    def lst(extra):
        r = subprocess.run([CR, m['executable'], '--list'] + extra, cwd=cwd, env=env, capture_output=True, text=True, timeout=300)
        names = [l.rsplit(': ', 1)[0] for l in r.stdout.splitlines() if l.endswith(': test') or l.endswith(': benchmark')]
        return r.returncode, names, r.stdout
    rc, tests, raw = lst([]); rci, ign, _ = lst(['--ignored'])
    if key in res: key += '#dup'
    res[key] = dict(exe=os.path.basename(m['executable']), rc=rc, tests=sorted(tests), ignored=sorted(ign), raw_lines=len(raw.splitlines()))
json.dump(res, open(f'/build/slip-helper/zz-206c/logs/{tag}.lists.json', 'w'), indent=1)
print(tag, len(res), 'binaries', sum(len(v['tests']) for v in res.values()), 'tests', sum(len(v['ignored']) for v in res.values()), 'ignored')
