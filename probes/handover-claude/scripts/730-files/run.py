"""python3 run.py <slip> <standards> <work directory> [program...]

Runs `slip migrate run` on each program at each standard and prints its return code, what the judging engine refuses, and the
values of the program before and after the published patch, with both compilers. MODE holds the options of the mode:
"" the ordinary mode; "--site-ladders --judge-rounds 20"; the default "--judged-control --judge-rounds 40", the engine.
The summary, the patch and the image stay in <work directory>/<program>-<standard>, which is emptied first."""
import json, os, re, runpy, shutil, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
SLIP, STDS, WORK = os.path.abspath(sys.argv[1]), sys.argv[2].split(','), os.path.abspath(sys.argv[3])
MODE = os.environ.get('MODE', '--judged-control --judge-rounds 40').split()
P = runpy.run_path(os.environ.get('PROGS', HERE + '/programs.py'))['P']


def sh(c, **k):
    return subprocess.run(c, capture_output=True, text=True, **k)


def value(src, units, std, compilers):
    out = {}
    for cc in compilers:
        r = sh([cc, '-std=' + std, '-w', '-I', src, '-o', src + '/../prog', *[f'{src}/{u}' for u in units]])
        out[cc] = 'does not compile' if r.returncode else sh([src + '/../prog']).returncode
    return out


if __name__ == '__main__':
    for name in sys.argv[4:] or P:
        for std in STDS:
            p = P[name]
            d = f'{WORK}/{name}-{std}'
            src = d + '/src'
            shutil.rmtree(d, ignore_errors=True)
            for k, t in p.items():
                if isinstance(t, str) and k not in p.get('late', []):
                    os.makedirs(os.path.dirname(f'{src}/{k}'), exist_ok=True)
                    open(f'{src}/{k}', 'w').write(t)
            units = [k for k in p if k.endswith('.cpp')]
            json.dump([{'directory': src, 'file': f'{src}/{u}', 'arguments': ['clang++-19', '-std=' + std, '-I', src, '-c', f'{src}/{u}']}
                       for u in units if u not in p.get('absent', [])], open(d + '/cc.json', 'w'))
            open(d + '/policy', 'w').close()
            r = sh([SLIP, 'migrate', 'run', '--from', 'legacy', '--to', 'acme', '-j', '2', *MODE, *[o.replace('@SRC@', src) for o in p['opts'] if not ('--open-world' in MODE and o == '--closed-world')],
                    '--db', d + '/cc.json', '--policy', d + '/policy', '--owned', src, '--readonly', src + '/dep', '--store', d + '/st',
                    '--summary', d + '/s.json', '--rounds-dir', d + '/r', '--patch', d + '/p', '--vfs', d + '/v.json', '--declared', d + '/d'],
                   env={**os.environ, 'SLIP_HARNESS': '1'})
            late = {k: p[k] for k in p.get('late', [])}
            for k, t in late.items():
                open(f'{src}/{k}', 'w').write(t)
            print(end='', flush=True); print('==', name, std, 'rc', r.returncode, 'before', value(src, units, std, p['cc']))
            try:
                summary = json.load(open(d + '/s.json'))
                rounds, reason = summary['rounds'], summary['stop_reason']
            except (OSError, ValueError, KeyError):
                print('  no summary:', r.stderr[-600:])
                continue
            for rd in rounds:
                c = (rd.get('site_ladders') or {}).get('judged_control') or {}
                bad = [(os.path.basename(q['main']), sorted({(x['reason'], (x.get('evidence') or {}).get('kind') or '') for x in q['rows']}))
                       for q in (c.get('unpublished') or {}).get('readers', [])]
                if bad:
                    print('  refused:', *bad)
            patch = open(d + '/p').read() if os.path.exists(d + '/p') else ''
            if not patch:
                print('  no patch:', reason)
                continue
            img = d + '/img/src'
            shutil.copytree(src, img)
            for k in p.get('absent', []):  # as it is: no patch reaches it
                os.makedirs(os.path.dirname(f'{img}/{k}'), exist_ok=True)
                shutil.copy(f'{src}/{k}', f'{img}/{k}')
            q = re.sub(r'^(---|\+\+\+) (?:[ab]/)?(\S*/src/)', lambda m: m.group(1) + ' ', patch, flags=re.M)
            a = sh(['patch', '-p0', '-s', '-d', img], input=q)
            added = [x[1:] for x in patch.splitlines() if x.startswith('+') and not x.startswith('+++')]
            print('  after', value(img, units, std, p['cc']) if not a.returncode else 'patch does not apply')
            print(*['    | ' + x for x in added], sep='\n')
