import json, os, subprocess, sys, collections
sys.setrecursionlimit(100000)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zz_common import cmds
TREES, CASES, LIST = sys.argv[1], sys.argv[2], sys.argv[3]
import importlib.util
spec = importlib.util.spec_from_file_location('zr', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'zz_refs2_lib.py')); zr = importlib.util.module_from_spec(spec); spec.loader.exec_module(zr)
analyse = zr.analyse
for c in open(LIST).read().split():
    case = os.path.join(CASES, c)
    if not os.path.isdir(os.path.join(case, 'post')): continue
    pre_root = os.path.join(TREES, c, 'pre'); post_root = os.path.join(TREES, c, 'post')
    pc = cmds(case, pre_root); qc = cmds(case, post_root)
    ok = True; n = 0
    for a, b in zip(pc, qc):
        A = analyse(pre_root, a); B = analyse(post_root, b)
        if A is None or B is None: print('ERRDUMP', c); ok = False; continue
        n += len(A)
        if A != B:
            ok = False
            print('DIFF', c, os.path.basename(a[-1]), ' '.join(x for x in a if x.startswith('-D')))
            for k in sorted(set(A) | set(B), key=str):
                if A[k] != B[k]: print('   pre', A[k], 'post', B[k], k)
    if ok: print('SAME', c, n, 'distinct refs')
