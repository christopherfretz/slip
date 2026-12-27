#!/usr/bin/env python3
"""img.py <slip> <label> [name...]: each program (images.py) as before/after; clang++-19 compiles both, prints the AST lines of
interest (the entity's declaration line:col resolves it); then slip parse, declare, verify."""
import json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S=pathlib.Path(__file__).resolve().parent; sys.path.insert(0,str(S)); from images import P,USE
slip,label=sys.argv[1:3]; W=pathlib.Path('$BUILD/613-scratch/places/w')/label; CC='/usr/bin/clang++-19'
def sh(a,cwd,env=None): return subprocess.run([str(x) for x in a],capture_output=True,text=True,cwd=cwd,env=env)
def ast(f,want):
    c=sh([CC,'-std=c++20','-fsyntax-only','-w',f],f.parent)
    if c.returncode: return ['DOES NOT COMPILE '+c.stderr[:300]]
    o=sh([CC,'-std=c++20','-fsyntax-only','-w','-Xclang','-ast-dump=json',f],f.parent).stdout
    j=json.loads(o); q={}; out=[]
    def walk(n,path):
        if not isinstance(n,dict): return
        nm=n.get('name')
        k=n.get('kind','')
        here=path+[nm or f'({k})'] if k in('NamespaceDecl','EnumDecl','CXXRecordDecl','FunctionDecl','VarDecl','CXXMethodDecl') else path
        if n.get('id') and k in('NamespaceDecl','EnumDecl','FunctionDecl','VarDecl','CXXRecordDecl','TypedefDecl','TypeAliasDecl'): q.setdefault(n['id'],'::'.join(here))
        for c in n.get('inner',[]): walk(c,here)
    walk(j,[])
    def w2(n,fn):
        k=n.get('kind','')
        if k in('FunctionDecl','CXXMethodDecl'): fn=n.get('name')
        t=n.get('nominatedNamespace') or n.get('aliasedNamespace') or n.get('target')
        if k=='DeclRefExpr' and PR: out.append(f"after the using-declaration the name is {q.get(n['referencedDecl']['id'])}")
        if k=='VarDecl' and PR and fn=='g': out.append(f"after the using-declaration the type is {n['type'].get('desugaredQualType') or n['type'].get('qualType')} (={n['type']})")
        if k in want and t: out.append(f"{k} in {fn}: {q.get(t['id'],t.get('name'))}")
        for c in n.get('inner',[]): w2(c,fn)
    w2(j,None); return list(dict.fromkeys(out))
PR=False
def one(n):
    global PR
    rule,pre,post,want=P[n]; r=W/n
    if r.exists(): shutil.rmtree(r)
    for d,t in(('pre',pre),('post',post)):
        (r/d).mkdir(parents=True); (r/d/'a.cpp').write_text(t)
    (r/'rule.txt').write_text(rule+'\n')
    out=[f'== {n}  [{rule}]','   - '+' '.join(pre.split()),'   + '+' '.join(post.split()),
         '   clang before: '+'; '.join(ast(r/'pre'/'a.cpp',want)),'   clang after:  '+'; '.join(ast(r/'post'/'a.cpp',want))]
    if n in USE:
        PR=True
        for d,x in(('pre',pre),('post',post)):
            (r/('probe-'+d)).mkdir(); f=r/('probe-'+d)/'a.cpp'; f.write_text(x.replace('/*P*/',USE[n])); out.append(f'   clang {d} probe `{USE[n]}`: '+'; '.join(ast(f,[])))
        PR=False
    cdb=r/'cdb.json'; cdb.write_text(json.dumps([{'directory':str(r/'pre'),'file':'a.cpp','command':f'{CC} -std=c++20 -I. -c a.cpp'}]))
    e=dict(os.environ)
    if e.get('LOGDIR'): e['ZZ602_LOG']=str(r/'zz.log')
    a=sh([slip,'parse','-j','1','--db',cdb,'--store',r/'store','--owned',r/'pre'],r,e)
    plan=next((l[5:].strip() for l in a.stdout.splitlines() if l.startswith('plan ')),None)
    b=sh([slip,'declare','-j','1','--plan',plan,'--from','rule.txt','--out','rules.out','--store','store','--owned','pre','--root','pre','--post','post'],r,e)
    if b.returncode: out.append('   DECLARE '+(b.stdout+b.stderr)[-300:]); return '\n'.join(out)
    c=sh([slip,'verify','-j','1','--plan',plan,'--declared','rules.out','--root','pre','--post','post','--store','store','--report','rep.json'],r,e)
    v=json.loads((r/'rep.json').read_text()) if (r/'rep.json').exists() else {}
    out.append(f"   VERIFY exit {c.returncode} {v.get('verdict',(c.stdout+c.stderr)[-300:])} by_outcome={v.get('observers',{}).get('verified_by_outcome')}")
    for g in v.get('findings',{}).get('groups',[]): out.append(f"      {g.get('kind')} {g.get('name')} field={g.get('field')} cause={g.get('cause')}")
    if v.get('agreement',{}).get('stale'): out.append('      stale '+json.dumps(v['agreement']['stale'])[:300])
    if (r/'zz.log').exists(): out+=['      rec '+l for l in (r/'zz.log').read_text().replace(str(r),'').splitlines()]
    return '\n'.join(out)
with ThreadPoolExecutor(1) as ex:
    for t in ex.map(one,sys.argv[3:] or list(P)): print(t,flush=True)
