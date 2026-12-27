"""every holder kind beside an unrelated program in one run: eng.py <jud|lad|ord> [names]; env BINS=name=path,..."""
import os,sys,json,pathlib,shutil,re
mode,argv=sys.argv[1],sys.argv[2:]
sys.argv=['h.py']; os.environ['CAST']='1'
import h; q5=h.q5
q5.sh=h._sh
O={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'jud':['--judged-control','--judge-rounds','40']}[mode]
B=dict(x.split('=') for x in os.environ['BINS'].split(','))
W=pathlib.Path('$BUILD/641-scratch/q/eng-'+mode); W.mkdir(exist_ok=True)
U='namespace llvm::sys { inline int uf() { return 7; } }\nint main() { return llvm::sys::uf(); }\n'
def val(src,f,std,o,vfs=()):
    c=q5.sh([q5.CC,'-w','-std='+std,*vfs,src/f,'-o',o]); return q5.sh([o]).returncode if c.returncode==0 else 'NB'
def one(t):
    n,std=t; out=[]
    r=W/f'{n}-{std}'; shutil.rmtree(r,ignore_errors=True); src=r/'src'; src.mkdir(parents=True)
    P=q5.P[n]; (src/'os.h').write_text(P[0]); (src/'m.cpp').write_text(P[1]); (src/'u.cpp').write_text(U); (r/'bm.h').write_text(P[2])
    (r/'cdb.json').write_text(json.dumps([{'directory':str(src),'file':str(src/f),'arguments':[q5.CC,'-std='+std,'-c',str(src/f)]} for f in('m.cpp','u.cpp')]))
    pre=val(src,'m.cpp',std,r/'a')
    if pre=='NB': shutil.rmtree(r); return f'{n} {std} NB\n'
    for b,slip in B.items():
        d=r/b; d.mkdir()
        q=q5.sh([slip,'migrate','run','--from','llvm::sys','--to','llvm::msys','-j','1',*O,'--db',r/'cdb.json','--owned',src,'--readonly',r/'bm.h','--store',d/'st','--patch',d/'p','--summary',d/'s.json','--declared',d/'d','--relative-to',src,'--vfs',d/'v.json'])
        s=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}
        p=(d/'p').read_text() if (d/'p').exists() else ''; ed={l.split()[1] for l in p.splitlines() if l.startswith('+++ ')}
        v=['-ivfsoverlay',d/'v.json']; m=val(src,'m.cpp',std,r/'b',v) if ed&{'os.h','m.cpp'} else '-'; u=val(src,'u.cpp',std,r/'c',v) if 'u.cpp' in ed else '-'
        out.append(f'{n} {std} {b} {pre} -> {m} unrelated {u} exit {q.returncode} {s.get("stop_reason")}'+('' if s else q.stderr[-200:]))
    shutil.rmtree(r); return '\n'.join(out)+'\n'
T=[(n,s) for n in q5.P if not argv or n in argv for s in('c++17','c++20','c++23') if int(s[3:])>=h.S[n.split('_',1)[1]] and (mode!='jud' or s!='c++17')]
from concurrent.futures import ThreadPoolExecutor
with ThreadPoolExecutor(5) as ex:
    for x in ex.map(one,T): print(x,end='',flush=True)
