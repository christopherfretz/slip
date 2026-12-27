"""tw.py <slip> <std,std> [prefix...]: verify each program; rule selected per program"""
import sys,json,subprocess,pathlib,shutil,os
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$BUILD/696-scratch'); import progs
B=os.path.abspath(sys.argv[1]); tag=os.path.basename(B); stds=sys.argv[2].split(','); pre=sys.argv[3:] or ['']
CC=os.environ.get('CC_','clang++-19,g++-13,g++-14').split(',')
def one(n,std):
    q=progs.P[n]; q=(q[0],q[1])+((q[2],) if len(q)>2 and isinstance(q[2],str) else ())
    w=pathlib.Path('$BUILD/696-scratch/tw')/(tag+std+n.replace('/','_')); shutil.rmtree(w,ignore_errors=True)
    for d in('s','post','dep'): (w/d).mkdir(parents=True)
    dep,p=q[:2]; post=q[2] if len(q)>2 else p.replace('legacy','acme')
    (w/'dep/d.h').write_text(dep); (w/'s/m.cpp').write_text('#include "d.h"\n'+p); (w/'post/m.cpp').write_text('#include "d.h"\n'+post)
    o2=progs.B2.get(n); ex=[]
    if o2: (w/'b.cpp').write_text(o2); ex=['b.cpp']
    v=[];err=''
    OPT=os.environ.get('OPT','-O1')
    for c in CC:
        t=[]
        for d in('s','post'):
            r=subprocess.run([c,'-std=c++'+std,'-w',OPT,'-Idep',d+'/m.cpp',*ex,'-o',d+'/x'],cwd=w,capture_output=True,text=True)
            if r.returncode and not err: err=next((l for l in r.stderr.splitlines() if 'error' in l or 'undefined' in l),r.stderr[:200])
            t.append('NB' if r.returncode else subprocess.run([w/d/'x']).returncode)
        v.append(f'{t[0]}>{t[1]}')
    sh=lambda *a: subprocess.run([B,*a],cwd=w,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std=c++'+std,'-I'+str(w/'dep'),'-c','m.cpp']}])); (w/'rule').write_text('relocate legacy => :: acme\n')
    o=sh('parse','-j','1','--db','cdb.json','--store','st'); pl=[l.split()[1] for l in o.stdout.splitlines() if l.startswith('plan ')]
    if not pl: return n,std,v,'NOPARSE '+(o.stderr[-300:]),err
    pl=pl[0]
    D=sh('declare','--plan',pl,'--store','st','--from','rule','--out','d.decl','--owned','s','--readonly','dep','--root','s','--post','post')
    o=sh('verify','-j','1','--plan',pl,'--store','st','--root','s','--post','post','--declared','d.decl','--report','r.json')
    (w/'out.txt').write_text(o.stdout+o.stderr)
    if not (w/'r.json').exists(): return n,std,v,'NOREP '+(D.stderr+o.stderr)[-300:],err
    r=json.loads((w/'r.json').read_text()); f=[(g['kind'],g['name'][:90]) for g in r['findings']['groups']]
    one=[(x['side'][5:],x['name']) for x in (r.get('one_sided_derived') or {}).get('listed',[])]
    return n,std,v,r['verdict']+(' by_outcome' if r.get('verified_by_outcome') else '')+f' {f} | one: {one}',err
jobs=[(n,s) for n in progs.P if any(n.startswith(p) for p in pre) for s in stds]
with ThreadPoolExecutor(8) as ex:
    for r in ex.map(lambda a: one(*a),jobs): print(r[0],r[1],' '.join(r[2]),r[3],('ERR '+r[4]) if r[4] else '',flush=True)
