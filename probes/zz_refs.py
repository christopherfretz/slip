import json, os, subprocess, sys, collections
sys.setrecursionlimit(100000)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zz_common import cmds
TREES, CASES, LIST = sys.argv[1], sys.argv[2], sys.argv[3]
def analyse(root, argv):
    r = subprocess.run(['clang++-19', '-fsyntax-only', '-Xclang', '-ast-dump=json'] + argv, capture_output=True, text=True)
    if r.returncode: return None
    ast = json.loads(r.stdout)
    decls = {}  # id -> (key, prev)
    curfile = [None]
    st = {'file': None, 'line': None}
    def bare(l):
        if not l: return (None, None, None)
        if 'file' in l: st['file'] = l['file']
        if 'line' in l: st['line'] = l['line']
        return (st['file'], st['line'], l.get('col'))
    def one(l):
        if not l: return (None, None, None)
        if 'spellingLoc' in l or 'expansionLoc' in l:
            bare(l.get('spellingLoc'))
            return bare(l.get('expansionLoc'))
        return bare(l)
    def locs(n):
        r = one(n.get('loc'))
        rg = n.get('range', {})
        one(rg.get('begin')); one(rg.get('end'))
        return r
    # first pass: decls
    def walk1(n, stack):
        k = n.get('kind', '')
        f, line, col = locs(n)
        name = n.get('name')
        if k.endswith('Decl') and 'id' in n and not n.get('isImplicit'):
            q = stack + [name or '(anon)']
            if q and q[0] in ('legacy', 'acme'): qn = ['ROOT'] + q[1:]
            else: qn = q
            rel = os.path.relpath(f, root) if f else '?'
            if rel.startswith('dep/'):
                key = ('dep', rel, line, col, name)
            else:
                t = n.get('type', {}); t = t.get('desugaredQualType', t.get('qualType'))
                if t: t = t.replace('legacy::', '').replace('acme::', '')
                key = ('own', '::'.join(qn), k, t)
            decls[n['id']] = (key, n.get('previousDecl'))
        push = []
        if k in ('NamespaceDecl', 'CXXRecordDecl', 'ClassTemplateSpecializationDecl', 'ClassTemplatePartialSpecializationDecl', 'EnumDecl') and not n.get('isImplicit'):
            push = [name or '(anon)']
        for c in n.get('inner', []):
            walk1(c, stack + push)
    walk1(ast, [])
    def canon(i):
        seen = set()
        while i in decls and decls[i][1] and decls[i][1] in decls and i not in seen:
            seen.add(i); i = decls[i][1]
        return decls[i][0] if i in decls else ('?', i)
    refs = collections.Counter()
    st['file'] = None; st['line'] = None
    def walk2(n, ctx):
        k = n.get('kind', '')
        if k in ('FunctionDecl', 'CXXMethodDecl', 'VarDecl', 'FieldDecl', 'CXXRecordDecl') and 'id' in n and n['id'] in decls:
            ctx = canon(n['id'])
        if k == 'StaticAssertDecl': ctx = ('static_assert',)
        for fld in ('referencedDecl', 'referencedMemberDecl'):
            if fld in n:
                d = n[fld]; i = d['id'] if isinstance(d, dict) else d
                refs[(ctx, k, canon(i))] += 1
        if k == 'CXXConstructExpr' and 'ctorType' in n:
            refs[(ctx, k, n['ctorType'].get('qualType'))] += 1
        for c in n.get('inner', []): walk2(c, ctx)
    walk2(ast, ('TU',))
    # drop refs to implicit/builtin decls not found
    return collections.Counter({k: v for k, v in refs.items() if k[2][0] != '?'})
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
