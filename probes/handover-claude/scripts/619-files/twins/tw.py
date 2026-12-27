"""tw.py <out label> <slip,...> [names]: each twin at C++20/23: exits before/after on both compilers, findings of each slip"""
import importlib,json,pathlib,subprocess,sys,shutil
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$BUILD/619-scratch'); M=sys.argv[1]; P=importlib.import_module(M).P; S=[x for x in sys.argv[2].split(',') if x]; pick=set(sys.argv[3:]); B=pathlib.Path('$BUILD/619-scratch/t')/M
def sh(a,cwd,to=300): 
    p=subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,errors='replace',timeout=to); return p.returncode,p.stdout+p.stderr
def one(j):
    n,std=j; q=P[n]; dep,pre=q[:2]; post=q[2] if len(q)>2 else pre.replace('legacy','acme'); extra=q[3] if len(q)>3 else ''
    w=B/f'{n}-{std}'; shutil.rmtree(w,ignore_errors=True)
    for d in('s','post','dep'): (w/d).mkdir(parents=True)
    (w/'dep/d.h').write_text(dep); inc='#include "d.h"\n'; (w/'s/m.cpp').write_text(inc+pre); (w/'post/m.cpp').write_text(inc+post)
    r=dict(name=n,std=std)
    for cc in('clang++-19','g++-14'):
        x=[]
        for d in('s','post'):
            c,o=sh([cc,'-std='+std,'-w','-I'+str(w/'dep'),str(w/d/'m.cpp'),'-o',w/'x'],w); x.append(sh([w/'x'],w)[0] if c==0 else 'NOCOMPILE '+next((l for l in o.splitlines() if 'error' in l),'')[-110:])
        r[cc]=x
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}])); (w/'reloc.txt').write_text('relocate legacy => :: acme\n'+extra)
    for s in S:
        sl='$BUILD/619-scratch/slip-'+s; st='store-'+s; rep=w/f'rep-{s}.json'
        c,o=sh([sl,'plan','-j','1','--db','cdb.json','--store',st],w); plan=next((l.split()[1] for l in o.splitlines() if l.startswith('plan ')),'?')
        c,o=sh([sl,'parse','-j','1','--plan',plan,'--store',st],w); img=['--root',w/'s','--post',w/'post']
        c,o=sh([sl,'declare','--plan',plan,'--store',st,'--from','reloc.txt','--out',s+'.decl','--owned','s','--readonly','dep',*img],w)
        c,o2=sh([sl,'verify','-j','1','--plan',plan,'--store',st,*img,'--declared',s+'.decl','--report',rep],w)
        if rep.exists():
            x=json.loads(rep.read_text()); r[s]=dict(verdict=x['verdict'],byout=bool(x.get('verified_by_outcome')),f=[(g['kind'],g['name'][:110],g.get('cause') or g.get('field')) for g in x['findings']['groups']])
        else: r[s]=dict(verdict='NOREP',byout=False,f=[(o+o2)[-300:]])
        shutil.rmtree(w/st,ignore_errors=True)
    return r
with ThreadPoolExecutor(3) as ex, open(f'$BUILD/619-scratch/{M}.jsonl','w') as out:
    for r in ex.map(one,[(n,s) for n in P if not pick or n in pick for s in('c++20','c++23')]):
        out.write(json.dumps(r)+'\n'); out.flush(); print(r['name'],r['std'],'clang',r['clang++-19'],'gcc',r['g++-14'])
        for s in S: print('    ',s,r[s]['verdict'],'BY-OUTCOME' if r[s]['byout'] else '',r[s]['f'][:5])
