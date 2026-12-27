"""run.py <label> <slip> [std]: right images beside a dependency that opens the destination"""
import json,subprocess,sys,pathlib,shutil
from concurrent.futures import ThreadPoolExecutor
L,S=sys.argv[1:3]; only=sys.argv[3:]
W=pathlib.Path('$BUILD/613-scratch/refused/w')/L
D='#include "dep.h"\nnamespace @ { constexpr int f() { return 7; } }\n'
B='{ using namespace @; return f(); }'
P={
'field':'struct S { int v = [] '+B+'(); }; int g() { return S().v; }',
'field_tmpl':'template<class T> struct S { int v = [] '+B+'(); }; int g() { return S<int>().v; }',
'field_tmpl2':'template<class T> struct S { int v = [] '+B+'(); }; int g() { return S<int>().v + S<char>().v - 7; }',
'field_unused':'struct S { int v = [] { using namespace @; return 7; }(); }; int g() { return S().v; }',
'concept':'template<class T> concept C = ([] '+B+'() == 7); template<class T> int t(T) { return C<T> ? 7 : 1; } int g() { return t(1); }',
'concept_only':'template<class T> concept C = ([] '+B+'() == 7); int g() { return 7; }',
'constraint':'template<class T> requires ([] '+B+'() >= 7) int t(T) { return 7; } int g() { return t(1); }',
'constraint_nodir':'template<class T> requires ([] { return 7; }() >= 7) int t(T) { return 7; } int g() { return t(1); }',
'decltype_':'using A = decltype([] '+B+'); int g() { return A{}(); }',
'decltype_local':'int g() { using A = decltype([] '+B+'); return A{}(); }',
'decltype_nodir':'using A = decltype([] { return @::f(); }); int g() { return A{}(); }',
}
def one(n):
    r=W/n; shutil.rmtree(r,ignore_errors=True); (r/'dep').mkdir(parents=True)
    (r/'dep/dep.h').write_text('#pragma once\nnamespace mason { constexpr int d() { return 0; } }\n')
    v=[]
    for d,a in(('pre','llvm'),('post','mason')):
        (r/d).mkdir(); (r/d/'a.cpp').write_text((D+P[n]+'\nint main() { return g(); }\n').replace('@',a))
        c=subprocess.run(['clang++-19','-w','-std=c++23','-I../dep','a.cpp','-o','../'+d+'.exe'],cwd=r/d,capture_output=True,text=True)
        v.append(subprocess.run([str(r/(d+'.exe'))]).returncode if c.returncode==0 else c.stderr[:200])
    (r/'rule.txt').write_text('relocate llvm => :: mason\n')
    (r/'cdb.json').write_text(json.dumps([{'directory':str(r/'pre'),'file':'a.cpp','command':'clang++-19 -std=c++23 -I../dep -c a.cpp'}]))
    sh=lambda *a: subprocess.run([S,*a],cwd=r,capture_output=True,text=True)
    a=sh('parse','-j','1','--db','cdb.json','--store','store','--owned',str(r/'pre'))
    plan=next((l[5:].strip() for l in a.stdout.splitlines() if l.startswith('plan ')),'?')
    b=sh('declare','-j','1','--plan',plan,'--from','rule.txt','--out','rules.out','--store','store','--owned','pre','--root','pre','--post','post')
    if b.returncode: return f'{n} {v} DECLARE {(b.stdout+b.stderr)[-300:]}'
    sh('verify','-j','1','--plan',plan,'--declared','rules.out','--root','pre','--post','post','--store','store','--report','rep.json')
    j=json.loads((r/'rep.json').read_text()); shutil.rmtree(r/'store',ignore_errors=True)
    return f"{n:16} {v} {j['verdict']} "+' | '.join(f"{g.get('kind')} {g.get('name')} {g.get('field') or ''} {g.get('cause') or ''}" for g in j['findings']['groups'])
with ThreadPoolExecutor(4) as e:
    for x in e.map(one,only or list(P)): print(x,flush=True)
