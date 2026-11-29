import os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zz_common import *
CASES, OUT, LIST = sys.argv[1], sys.argv[2], sys.argv[3]
for c in open(LIST).read().split():
    case = os.path.join(CASES, c)
    for which in ('pre', 'post'):
        if which == 'post' and not os.path.isdir(os.path.join(case, 'post')): continue
        root = tree(case, which, OUT)
        for a in cmds(case, root):
            r = subprocess.run(['clang++-19', '-fsyntax-only', '-Wall', '-Wextra', '-pedantic'] + a, capture_output=True, text=True)
            status = 'OK' if r.returncode == 0 else 'ERR'
            warn = ' WARN' if r.stderr.strip() else ''
            print(f'{status}{warn} {c} {which} {" ".join(x for x in a if x.startswith("-D") or x.startswith("-std"))} {os.path.relpath(a[-1], root)}')
            if r.stderr.strip(): print('   ' + r.stderr.strip().replace('\n', '\n   ')[:2500])
