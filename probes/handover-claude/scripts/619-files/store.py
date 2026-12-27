"""store.py <new slip> <old slip,...>: every program of forms, seven, fail: a store one build filled, read by the other, both directions, without and with the reader's own parse"""
import sys,json,os,shutil,collections,pathlib
from concurrent.futures import ThreadPoolExecutor
new,olds=sys.argv[1],sys.argv[2].split(','); sys.argv=['sm.py','store','x','ord','none_','x']
src=open('$BUILD/619-scratch/a/sm.py').read().split('\njobs=')[0]; exec(src)
P={}
for s in('forms','fail','seven'):
    for n,q in load(s).items(): P[s+'-'+n]=q
def ver(b,w,st,pl,tag,parse):
    if parse: sh([b,'parse','-j','1','--plan',pl,'--store',st],w)
    img=['--root',w/'s','--post',w/'post']; k=tag+('p' if parse else 'n')
    o=sh([b,'declare','--plan',pl,'--store',st,'--from','rule','--out',k+'.decl','--owned','s','--readonly','dep',*img],w)
    o=sh([b,'verify','-j','1','--plan',pl,'--store',st,*img,'--declared',k+'.decl','--report',k+'.json','--findings','200'],w)
    try: x=json.loads((w/(k+'.json')).read_text())
    except Exception: return 'NOREP '+(o[1]+o[2])[-160:]
    by=x.get('verified_by_outcome'); nv=x.get('not_verified') or []; byn={q['observer'] for q in by} if isinstance(by,list) else set()
    return x['verdict'] if x['verdict']!='not_verified' else 'by_outcome' if nv and all(q['observer'] in byn for q in nv) else 'refused'
def one(j):
    n,q,std,old,rev=j; w=W/'store'/f'{n}-{std[3:]}-{old.split("/")[-1]}-{old.count("617m")}-{rev}'; shutil.rmtree(w,ignore_errors=True)
    for d in('s','post','dep'): (w/d).mkdir(parents=True)
    dep,pre=q[:2]; post=q[2] if len(q)>2 else pre.replace('legacy','acme'); (w/'dep/d.h').write_text(dep); inc='#include "d.h"\n' if dep else ''; (w/'s/m.cpp').write_text(inc+pre); (w/'post/m.cpp').write_text(inc+post)
    ccs=('clang++-19','g++-14'); v={c:[val(w,d,c,std) for d in('s','post')] for c in ccs} if not rev and old==olds[0] else None
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}])); (w/'rule').write_text('relocate legacy => :: acme\n')
    a,b=(new,old) if rev else (old,new); o=sh([a,'plan','-j','1','--db','cdb.json','--store','st'],w); pl=next((l.split()[1] for l in o[1].splitlines() if l.startswith('plan ')),'?')
    sh([a,'parse','-j','1','--plan',pl,'--store','st'],w)
    r=dict(n=n,std=std,old=old,rev=rev,val=v,first=ver(b,w,'st',pl,'x',False),parsed=ver(b,w,'st',pl,'x',True)); 
    if not rev: s2=sh([b,'plan','-j','1','--db','cdb.json','--store','st2'],w); r['fresh']=ver(b,w,'st2',next((l.split()[1] for l in s2[1].splitlines() if l.startswith('plan ')),'?'),'f',True)
    shutil.rmtree(w,ignore_errors=True); return r
jobs=[(n,q,std,old,rev) for n,q in P.items() for std in('c++20','c++23') for old in olds for rev in(False,True)]
with ThreadPoolExecutor(int(os.environ.get('J','3'))) as ex: R=list(ex.map(one,jobs))
json.dump(R,open(A+'store.json','w'))
V={(r['n'],r['std']):r['val'] for r in R if r['val']}
cl=lambda r: 'right' if all(x[0]==x[1] for x in V[r['n'],r['std']].values()) else 'WRONG'
C=collections.Counter((r['old'].split('/')[-1]+('m' if '617m' in r['old'] else ''),'new fills' if r['rev'] else 'old fills',cl(r),'first '+r['first'][:40],'parsed '+r['parsed'][:40],'fresh '+str(r.get('fresh'))[:30]) for r in R)
for k,v in sorted(C.items()): print(v,*k,sep=' | ')
for r in R:
    if cl(r)=='WRONG' and any(r.get(k) in('verified','by_outcome') for k in('first','parsed','fresh')): print('ACCEPTED WRONG',r)
