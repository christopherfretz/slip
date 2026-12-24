"""One command for the figure: python3 run.py --slip BIN --new-gcc PREFIX --compare DIR --work DIR [--old-cxx g++-13] [--old-install-dir DIR] [tree...]

For each directory of `trees/` beside this file (src/, include/, dep/ for read-only code): build it (files that use reflection with the new g++ at C++26, the others with the old g++ at C++23), run its
program, plan `legacy` -> `acme` with the judged search, apply the patch, build and run it again, and compare the emitted code of every
file at -O0 and -O2. PREFIX is an installed g++ 16 (bin/g++, include/c++/<version>). --compare is this directory.
Prints one line per tree and writes WORK/<tree>/{summary.json,patch,compare.txt}. Exit code 0: every program gave the same output."""
import argparse, glob, json, os, re, shutil, subprocess as sp, sys

a = argparse.ArgumentParser(); add = a.add_argument
add('--slip', required=True); add('--new-gcc', required=True); add('--new-cxx'); add('--compare', required=True); add('--work', required=True)
add('--old-cxx', default='g++-13'); add('--old-install-dir', default='/usr/lib/gcc/x86_64-linux-gnu/13'); add('tree', nargs='*')
a = a.parse_args(); here = os.path.dirname(os.path.abspath(__file__)); work = os.path.abspath(a.work)
slip, cmpdir = os.path.abspath(a.slip), os.path.abspath(a.compare)
newcxx = a.new_cxx or a.new_gcc + '/bin/g++'
inc = sorted(glob.glob(a.new_gcc + '/include/c++/*'))[-1]
lib = ['-nostdinc++', '-isystem', inc, '-isystem', inc + '/x86_64-linux-gnu']  # slip reads the same library as the new g++
env = {k: v for k, v in os.environ.items() if 'MAKEFLAGS' not in k and 'JOBSERVER' not in k}; env['SLIP_HARNESS'] = '1'
def run(c, **k): return sp.run(c, capture_output=True, text=True, **k)
def files(t):
    for f in sorted(os.listdir(t + '/src')):
        new = '^^' in open(f'{t}/src/{f}').read()
        yield f'src/{f}', newcxx if new else a.old_cxx, ['-std=c++26', '-freflection'] if new else ['-std=c++23'], lib if new else ['--gcc-install-dir=' + a.old_install_dir]
def build(t, out):
    os.makedirs(out); objs = []
    for f, cxx, std, _ in files(t):
        o = f'{out}/{os.path.basename(f)}.o'; r = run([cxx, *std, '-O2', '-I' + t + '/include', '-I' + t, '-c', f'{t}/{f}', '-o', o])
        if r.returncode: return f'{f} does not compile: ' + '; '.join(re.findall('error: .*', r.stderr)[:3])
        objs.append(o)
    r = run([newcxx, *objs, '-o', out + '/x'])
    if r.returncode: return 'does not link: ' + r.stderr[-300:]
    r = run([out + '/x']); return f'exit {r.returncode}: {r.stdout.strip()}'
bad = 0
for name in a.tree or sorted(os.listdir(here + '/trees')):
    d = f'{work}/{name}'
    if os.path.exists(d): sys.exit(d + ' exists')
    s, g = d + '/src', d + '/after'; os.makedirs(d); shutil.copytree(f'{here}/trees/{name}', s); before = build(s, d + '/b0')
    db = [dict(directory=s, file=f'{s}/{f}', arguments=[c, *std, *l, '-O2', '-I' + s + '/include', '-I' + s, '-c', f'{s}/{f}']) for f, c, std, l in files(s)]
    json.dump(db, open(d + '/cdb.json', 'w'))
    r = run([slip, 'migrate', 'run', '--closed-world', '--from', 'legacy', '--to', 'acme', '-j', '3', '--db', d + '/cdb.json', '--owned', s, *(['--readonly', s + '/dep'] if os.path.isdir(s + '/dep') else []),
             '--store', d + '/store', '--summary', d + '/summary.json', '--relative-to', s, '--patch', d + '/patch', '--judged-control', '--judge-rounds', '40'], env=env)
    open(d + '/slip.txt', 'w').write(r.stdout + r.stderr)
    try: m = json.load(open(d + '/summary.json'))['stayer_census']; moved = f'moved {m["movers"]} of {m["movers"] + m["stayers"]}'
    except (OSError, KeyError): moved = 'no figure'
    after, verdicts = 'no patch', {}
    if os.path.exists(d + '/patch') and os.path.getsize(d + '/patch'):
        shutil.copytree(s, g); r = run(['patch', '-p0', '-s'], cwd=g, stdin=open(d + '/patch')); after = build(g, d + '/b1') if not r.returncode else 'patch fails'
        plan = json.load(open(d + '/summary.json'))['plan']; u = run(['bash', cmpdir + '/units.sh', slip, plan, d + '/store', d + '/cdb.json']); open(d + '/units.txt', 'w').write(u.stdout)
        with open(d + '/compare.txt', 'w') as log:
            for f, c, _, _ in files(s):
                for o in '-O0', '-O2':
                    r = run(['python3', cmpdir + '/compare.py', '--db', d + '/cdb.json', '--tree', f'{s}={g}', '--summary', d + '/summary.json', '--units', d + '/units.txt', '--cc', c, '--flag=' + o,
                             '--only', os.path.basename(f), '--out', d + '/cmp.json', *([] if c == newcxx else ['--gcc-install-dir', a.old_install_dir])])
                    log.write(f'{o} {r.stdout}{r.stderr}\n'); v = re.search(r'(?m)^(equal|differs|undecided|not compared)', r.stdout); v = v[1] if v else 'no answer'; verdicts[v] = verdicts.get(v, 0) + 1
    bad += before != after; print(f'{name}: {moved}; program {"same" if before == after else f"DIFFERS: {before} / {after}"}; emitted code {verdicts}', flush=True)
sys.exit(bool(bad))
