import json, os, subprocess, sys, collections, re
sys.setrecursionlimit(100000)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zz_common import cmds
def analyse(root, argv):
    r = subprocess.run(['clang++-19', '-fsyntax-only', '-Xclang', '-ast-dump=json'] + argv, capture_output=True, text=True)
    if r.returncode: return None
    ast = json.loads(r.stdout)
    decls = {}  # id -> (key, prev)
    declset = collections.Counter()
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
                if t: t = re.sub(r'\b[A-Za-z_]\w*::', '', t)
                key = ('own', '::'.join(qn), k, t)
            decls[n['id']] = (key, n.get('previousDecl'))
            if key[0] == 'own' and k not in ('ParmVarDecl', 'NamespaceDecl', 'UsingDirectiveDecl', 'UsingDecl', 'UsingShadowDecl', 'NamespaceAliasDecl', 'LinkageSpecDecl', 'StaticAssertDecl', 'FriendDecl'): declset[('DECL', key[1], k)] = 1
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
            refs[(ctx, k, re.sub(r'\b[A-Za-z_]\w*::', '', n['ctorType'].get('qualType') or ''))] += 1
        for c in n.get('inner', []): walk2(c, ctx)
    walk2(ast, ('TU',))
    # drop refs to implicit/builtin decls not found
    out = collections.Counter({k: v for k, v in refs.items() if k[2][0] != '?'})
    out.update(declset)
    return out
