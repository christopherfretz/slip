"""writes ../gate-files/: one directory per program (m.cpp), and TABLE.md from gate.txt"""
import pathlib,re
from gate import P
D=pathlib.Path(__file__).resolve().parent.parent/'gate-files'; D.mkdir(exist_ok=True)
R={}; cur=None
for l in open('gate.txt'):
    m=re.match(r'(\S+)\s+(ord|lad|jud) (.{20}) (\d+)->(\S+) exit=(\S+) .*moved=(\S+) verify=(.*)$',l)
    if m: cur=R.setdefault(m[1],{}).setdefault(m[2],dict(st=m[3].strip(),pre=m[4],post=m[5],exit=m[6],moved=m[7],ver=m[8],rows=[]))
    elif l.startswith('   find') and cur is not None: cur['rows'].append(re.sub(r' cause=None','',l.strip()[5:]))
T=['| Program | before -> after (ordinary) | verify of the published image | rows | ordinary | ladders | judged |','|---|---|---|---|---|---|---|']
for n,(r,f) in P.items():
    (D/(n+'.cpp')).write_text(f['m.cpp']); o=R[n]['ord']
    w=lambda m:('WRONG' if 'WRONG' in R[n][m]['st'] else 'right' if 'same' in R[n][m]['st'] else 'no')
    T.append(f"| {n} | {o['pre']} -> {o['post'] if o['post']!='-' else 'not published'} | {o['ver'] or '-'} | {'; '.join('`'+x+'`' for x in o['rows']) or '-'} | {w('ord')} | {w('lad')} | {w('jud')} |")
(D/'TABLE.md').write_text('''# The publication gate does not count findings in derived units, nor indeterminate ones (RUN 2026-12-22)
C++17, one file each, no policy: `slip migrate run --from llvm::sys --to llvm::msys --owned <src> ...` (ladders: `--site-ladders --judge-rounds 20`; judged: `--judged-control --judge-rounds 40` on the engine probe).
Every original returns 7. "Published": WRONG = published, exit 0, and the image returns 50; right = published, returns 7; no = nothing published.
`NAME_right` is the right twin of `NAME`: the same shape, all of it moves, the same overload is chosen; it must stay published.
Runner: ../607-files/run.py with gate.py (`python3 run.py gate gate`), raw output ../607-files/gate.txt. Main binary: e05a4ed57 (= ef28137779 in digest, verify, front end).

'''+'\n'.join(T)+'''

Notes
- f_plain, f_tmpl_expl_inst, range_plain: controls, the row is `changed` in a declared unit and the gate rejects the reader today (frozen, `verify_rejected`).
- vla, vla_param (GNU array of run-time bound, clang's default in C++17): the only declared row is `indeterminate`, a rule for `derived_changed` alone does not stop them.
  Their right twins carry the same rows and ARE published today by ordinary and ladders: rejecting every `indeterminate` reader would lose them.
- C++20 programs with the same end (defaulted comparisons at namespace scope): gain_class, gain_lex_class, gain_adl_class, gain3_class, gain3_implicit_eq (derived_changed), gain_outside (indeterminate) in ../607-files/r1.py.
''')

# The verify hole (local class, function defaulted on its first declaration): NOT fixed by the gate
import r6
rows=['','## Not the gate: accepted by outcome and published by ALL THREE modes (local class with `= default`; verify does not compare that body)','| Program | before -> after | verify | rows | ordinary | ladders | judged |','|---|---|---|---|---|---|---|']
R={}
for l in open('r6p.txt'):
    m=re.match(r'(\S+)\s+(ord|lad|jud) (.{20}) (\d+)->(\S+) exit=(\S+) .*verify=(.*)$',l)
    if m: cur=R.setdefault(m[1],{}).setdefault(m[2],dict(st=m[3],post=m[5],ver=m[7],rows=[]))
    elif l.startswith('   find'): cur['rows'].append(l.strip()[5:].replace(' field=None',''))
for n in ('pure_expl_local','pure_expl_lambda','pure_expl_local_right','pure_expl_lambda_right'):
    (D/(n+'.cpp')).write_text(r6.P[n][1]['m.cpp']); o=R[n]['ord']; w=lambda m:'WRONG' if 'WRONG' in R[n][m]['st'] else 'right'
    rows.append(f"| {n} | 7 -> {o['post']} | {o['ver']} | {'; '.join('`'+x+'`' for x in o['rows'])} | {w('ord')} | {w('lad')} | {w('jud')} |")
(D/'TABLE.md').write_text((D/'TABLE.md').read_text()+chr(10).join(rows)+chr(10))
