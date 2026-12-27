"""mig.py <slip> <std,std> <mode,mode> [prefix...]: migrate each program legacy->acme; compile/run before and after; PUBLISHED or refusal"""
import sys,json,subprocess,pathlib,shutil,os,re
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$BUILD/696-scratch'); import progs
B=os.path.abspath(sys.argv[1]); tag=os.path.basename(B); stds=sys.argv[2].split(','); modes=sys.argv[3].split(','); pre=sys.argv[4:] or ['']
FL={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}
CC=['clang++-19','g++-13','g++-14']; OPT=os.environ.get('OPT','-O1')
def one(n,std,mode):
    q=progs.P[n]; w=pathlib.Path('$BUILD/696-scratch/mig')/(tag+std+mode+n.replace('/','_')); shutil.rmtree(w,ignore_errors=True)
    (w/'src/dep').mkdir(parents=True)
    (w/'src/dep/d.h').write_text(q[0]); m=w/'src/m.cpp'; m.write_text('#include "dep/d.h"\n'+q[1]); (w/'policy').write_text('')
    o2=progs.B2.get(n); ex=[]
    if o2: (w/'b.cpp').write_text(o2); ex=[str(w/'b.cpp')]
    msg=[]
    def val(c,o):
        r=subprocess.run([c,'-w',OPT,'-std=c++'+std,'-I'+str(w/'src'),str(m),*ex,'-o',str(w/o)],capture_output=True,text=True)
        if r.returncode: msg.append(c+': '+next((l for l in r.stderr.splitlines() if 'error' in l or 'undefined' in l),r.stderr[:200]).replace(str(w)+'/','')); return 'NB'
        return subprocess.run([str(w/o)]).returncode
    a=[val(c,'pre') for c in CC]
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'src'),'file':str(m),'arguments':['clang++-19','-std=c++'+std,'-I'+str(w/'src'),'-c',str(m)]}]))
    r=subprocess.run([B,'migrate','run','--from','legacy','--to','acme','-j','1',*FL[mode],'--db',str(w/'cdb.json'),'--owned',str(w/'src'),'--readonly',str(w/'src/dep'),'--store',str(w/'store'),'--policy',str(w/'policy'),'--patch',str(w/'patch'),'--vfs',str(w/'v.json'),'--summary',str(w/'s.json'),'--relative-to',str(w/'src')],capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
    (w/'out.txt').write_text(r.stdout+r.stderr)
    try: stop=str(json.loads((w/'s.json').read_text()).get('stop_reason'))
    except Exception: stop='NOSUMMARY '+(r.stdout+r.stderr)[-160:]
    if not((w/'patch').exists() and (w/'patch').read_text().strip()): return n,std,mode,' '.join(f'{x}>-' for x in a),'refused '+stop,msg
    q=subprocess.run(['patch','-p0','-s','-d',str(w/'src'),'-i',str(w/'patch')],capture_output=True,text=True)
    msg.append('AFTER'); b=[val(c,'post') for c in CC]
    if msg==['AFTER']: msg=[]
    return n,std,mode,' '.join(f'{x}>{y}' for x,y in zip(a,b)),'PUBLISHED '+stop+('' if q.returncode==0 else ' PATCHFAIL'),msg
jobs=[(n,s,m) for n in progs.P if any(n.startswith(p) for p in pre) for s in stds for m in modes]
with ThreadPoolExecutor(8) as ex:
    for r in ex.map(lambda a: one(*a),jobs): print(*r[:5],*(['| '+' | '.join(r[5])] if r[5] else []),flush=True)
