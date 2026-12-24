"""python3 run.py <slip> <new empty directory>

The program of `before/` with its owned namespace `legacy` moved to `acme` by hand, compared by `slip verify` in the closed
world; the same without the trait, and without the template that loses an operator. Then the two units of the miss."""
import json, os, re, shutil, subprocess, sys

slip, work = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
here = os.path.dirname(os.path.abspath(__file__))
env = {**os.environ, 'SLIP_HARNESS': '1'}


def sh(*args):
    return subprocess.run([slip, *args], env=env, capture_output=True, text=True)


def values(tree, standard):
    out = []
    for compiler in ('clang++-19', 'g++-13'):
        program = os.path.join(work, 'program')
        subprocess.run([compiler, '-std=' + standard, '-w', '-I', tree, tree + '/m.cpp', '-o', program], check=True)
        out.append(subprocess.run([program]).returncode)
    return out


def edit(tree, change):
    for name in ('m.cpp', 'own.h'):
        text = open(f'{tree}/{name}').read()
        open(f'{tree}/{name}', 'w').write(change(text))


CASES = {
    'both': lambda text: text,
    'no trait': lambda text: text.replace('Trait<Has>::value', '1'),
    'no lost operator': lambda text: text.replace('use(other::W{3})', '6').replace('return t % t;', 'return t;'),
}
for case, change in CASES.items():
    for standard in ('c++17', 'c++20', 'c++23'):
        d = os.path.join(work, case.replace(' ', '-') + '-' + standard)
        src, post, store = d + '/src', d + '/post', d + '/store'
        shutil.copytree(here + '/before', src)
        edit(src, change)
        shutil.copytree(src, post)
        edit(post, lambda text: text.replace('namespace legacy', 'namespace acme').replace('legacy::run', 'acme::run'))
        with open(d + '/cdb.json', 'w') as f:
            command = ['clang++-19', '-std=' + standard, '-I', src, '-c', src + '/m.cpp']
            json.dump([{'directory': src, 'file': src + '/m.cpp', 'arguments': command}], f)
        open(d + '/policy', 'w').close()
        owned = ['--owned', src, '--readonly', src + '/dep', '--store', store, '-j', '1']
        world = ['--closed-world', '--db', d + '/cdb.json']
        # The run is there for the names that it declares as moved.
        sh('migrate', 'run', *world, '--from', 'legacy', '--to', 'acme', '--judged-control', '--policy', d + '/policy',
           '--summary', d + '/summary', '--patch', d + '/patch', *owned)
        declared = [f'{store}/declared/{n}' for n in os.listdir(store + '/declared')]
        fresh = d + '/fresh'
        owned[owned.index('--store') + 1] = fresh
        planned = sh('plan', *world, '--store', fresh, '-j', '1')
        assert planned.returncode == 0, planned.stderr
        plan = os.listdir(fresh + '/plans')[0].split('.')[0]
        parsed = sh('parse', '--plan', plan, *owned)
        assert parsed.returncode == 0, parsed.stderr
        sh('verify', '--plan', plan, '--round', '1', '--declared', declared[0], '--root', src, '--post', post,
           '--store', fresh, '-j', '1', '--report', d + '/report')
        report = json.load(open(d + '/report'))
        left = [(w['rule'], w['cause'], w['kind']) for r in report['not_verified'] for w in r.get('not_waived') or []]
        outcome = report['observers']['verified_by_outcome'] + report['observers']['verified']
        print(f'{case}, {standard}: before {values(src, standard)}, after {values(post, standard)};',
              'accepted' if outcome else 'refused', left)
        if case == 'both' and standard == 'c++20':
            units = sh('units', '--plan', plan, '--fields', '--store', fresh).stdout
            rows = [r.split('\t') for r in units.splitlines()]
            dump = [(r[0], r[2], r[-1]) for r in rows if len(r) > 5 and r[4] == 'i']
print()
for key, kind, name in dump:
    print(kind, name)
