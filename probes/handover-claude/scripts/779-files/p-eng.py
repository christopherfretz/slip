# p.py <slip> <tag> [case...]: X-macro enum; values, three modes, three standards, both compilers
import subprocess,os,json,shutil,sys
from concurrent.futures import ThreadPoolExecutor
EXE,TAG=sys.argv[1:3]; ONLY=sys.argv[3:]; W='$BUILD/tokdef/'+TAG
DEP='#pragma once\nnamespace legacy { int unrelated(); }\n'
DEF='#ifndef TOK\n#define TOK(X)\n#endif\n#ifndef PUNCTUATOR\n#define PUNCTUATOR(X, Y) TOK(X)\n#endif\nTOK(unknown)\nPUNCTUATOR(l_square, "[")\nPUNCTUATOR(r_square, "]")\n#undef PUNCTUATOR\n#undef TOK\n'
H='#pragma once\n#include "dep.h"\nnamespace legacy {\nenum Kind : unsigned short {\n#define TOK(X) X,\n#include "kinds.def"\n  NUM\n};\nint spell(Kind k);\n}\n'
C='#include "kinds.h"\nnamespace legacy {\nint spell(Kind k) {\n  switch (k) {\n#define PUNCTUATOR(X, Y) case X: return Y[0];\n#include "kinds.def"\n  default: return 0;\n  }\n}\n}\nint main() { return legacy::spell(legacy::l_square) - legacy::spell(legacy::unknown); }\n'
# the enum stays: a read-only header declares it
def base(dep,h=H,c=C,d=DEF,**more): return {'dep/dep.h':dep,'own/kinds.h':h,'own/a.cpp':c,'own/kinds.def':d,**more}
K={
'dep-declares': base('#pragma once\nnamespace legacy { int unrelated(); enum Kind : unsigned short; }\n'),
'free': base(DEP),
}
exec(open('$BUILD/tokdef/cases.py').read()) if os.path.exists('$BUILD/tokdef/cases.py') else None
MODES={'engine':['--judged-control','--judge-rounds','20'],'ladders':['--site-ladders','--judge-rounds','20'],'ordinary':[]}
def val(r,c,std):
    x=r+'.'+c; q=subprocess.run([c,f'-std=c++{std}','-w','-Idep','-Iown',*sorted('own/'+f for f in os.listdir(r+'/own') if f.endswith('.cpp')),'-o',x],cwd=r,capture_output=True,text=True)
    return subprocess.run([x]).returncode if q.returncode==0 else 'ERR '+q.stderr[:300]
def one(a):
    n,std,mode=a; d=f'{W}/{n}-{std}-{mode}'; shutil.rmtree(d,ignore_errors=True); r=d+'/s'
    for p,t in K[n].items(): os.makedirs(os.path.dirname(r+'/'+p),exist_ok=True); open(r+'/'+p,'w').write(t)
    v=[val(r,c,std) for c in ('clang++-19','g++-13')]
    json.dump([{'directory':r,'file':p,'arguments':['clang++-19',f'-std=c++{std}','-Idep','-Iown','-c',p,'-o',p.replace('/','_')+'.o']} for p in sorted(K[n]) if p.endswith('.cpp')],open(d+'/cdb.json','w'))
    o=subprocess.run([EXE,'migrate','run','--closed-world','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r+'/own','--readonly',r+'/dep','--store',d+'/st','-j','1','--patch',d+'/p','--summary',d+'/q','--relative-to',r,*(['--policy',r+'/own/policy'] if 'own/policy' in K[n] else []),*MODES[mode]],env={**os.environ,'SLIP_HARNESS':'1'},capture_output=True,text=True)
    open(d+'/err','w').write(o.stdout+o.stderr); p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; w='nothing published'
    if p: shutil.copytree(r,d+'/i'); subprocess.run(['patch','-p0','-s'],cwd=d+'/i',input=p,text=True); w=[val(d+'/i',c,std) for c in ('clang++-19','g++-13')]
    try: s=json.load(open(d+'/q'))['stop_reason']
    except Exception: s=o.stderr[:400]
    return f"{n} {std} {mode} rc {o.returncode} {s} {v} -> {w}"+(' WRONG' if p and w!=v else '')
with ThreadPoolExecutor(4) as ex:
    for l in ex.map(one,[(n,s,m) for n in K if not ONLY or n in ONLY for m in ['engine'] for s in (17,20,23)]): print(l,flush=True)
