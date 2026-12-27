"""ordv.py <slip>: hand-made pairs (parse before, verify after) of the reordering programs: which finding names the change."""
import json,os,re,shutil,sys,pathlib
sys.path.insert(0,'$BUILD/617-scratch'); import ord2 as o
from concurrent.futures import ThreadPoolExecutor as T
S={**o.S,**o.S0}; W=pathlib.Path('$BUILD/617-scratch/ordv3')
o.RO['tmask.h']='#include "tx.h"\n'
o.K['tainted']=('#define FLAG 0\n#include "tx.h"\n#include "tmask.h"\n',[])
o.K['string-abi']=('#include <string>\n',['-D_GLIBCXX_USE_CXX11_ABI=1'])
def one(a):
    s,k,std=a; mask,fl=o.K[k]; w=W/f'{s}.{k}.{std}'; shutil.rmtree(w,ignore_errors=True); (w/'pre').mkdir(parents=True); (w/'post').mkdir()
    for n,t in o.RO.items(): p=w/'ro'/n; p.parent.mkdir(parents=True,exist_ok=True); p.write_text(t)
    t=o.M+S[s]+mask+o.E; (w/'pre/m.cpp').write_text(t); (w/'post/m.cpp').write_text(t.replace('NS legacy','NS acme').replace('legacy::f','acme::f'))
    for d in ('pre','post'): (w/d/'tx.h').write_text('#pragma once\n#if FLAG\n#include "missing.h"\n#endif\n')
    f=['-std='+std,'-w','-I'+str(w/'ro'),'-I'+str(w/'pre'),*fl]; (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'pre'),'file':'m.cpp','arguments':['clang++',*f,'-c','m.cpp']}]))
    S_=sys.argv[1]; (w/'rule').write_text('relocate legacy => ::acme\n')
    q=o.sh([S_,'parse','-j','1','--db','cdb.json','--store','st','--owned','pre','--readonly','ro','--readonly','/usr'],w); plan=next((l[5:].strip() for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
    a=o.sh([S_,'declare','-j','1','--plan',plan,'--from','rule','--out','d','--store','st','--owned','pre','--readonly','ro','--readonly','/usr','--root','pre','--post','post'],w)
    b=o.sh([S_,'verify','-j','1','--findings','1000','--plan',plan,'--declared','d','--root','pre','--post','post','--store','st','--report','r.json'],w)
    if not (w/'r.json').exists(): return f'{s} {k} {std} NOREPORT {a.stderr[-200:]} {b.stderr[-300:]}',''
    j=json.loads((w/'r.json').read_text()); return f'{s:19}{k:13}{std} {j["verdict"]:13}','; '.join(' '.join(str(g[x]) for x in ('kind','name','cause','count','pre','post') if g.get(x)) for g in j['findings'].get('groups',[]))
if __name__=='__main__':
    J=[(s,k,std) for s in S for k in (o.K if len(sys.argv)<3 else ['tainted']) for std in('c++17','c++23')]
    with T(5) as e:
        for r,out in e.map(one,J): print(r, out[:900],flush=True)
