#!/usr/bin/env python3
"""p.py [-b bin] [-s 17,20,23] [-m ordinary,ladders,judged] [-o outdir] case...|dir
Cases: python dict CASES in cases.py beside this file: name -> {files:{path:text}, frm, to, policy, stds}.
Each case: build+run before (clang++-19, g++-14), run slip, apply the patch, build+run after."""
import sys,os,json,subprocess,shutil,argparse
sys.dont_write_bytecode=True
here=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,here)
from cases import CASES
ap=argparse.ArgumentParser(); ap.add_argument('-b',default='$BUILD/target/main-f9d31c0efc/release/slip'); ap.add_argument('-s'); ap.add_argument('-m',default='ordinary')
ap.add_argument('-o',default='$BUILD/625-scratch/p'); ap.add_argument('-v',action='store_true'); ap.add_argument('case',nargs='*'); a=ap.parse_args()
MODE={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','10'],'judged':['--judged-control']}
CC=['clang++-19','g++-14']
def value(src,tus,std):
    out=[]
    for cc in CC:
        r=subprocess.run([cc,'-std=c++'+std,'-w','-I'+src,'-o',src+'/../prog']+[src+'/'+t for t in tus],capture_output=True,text=True)
        if r.returncode: out.append('NOBUILD '+next((l for l in r.stderr.splitlines() if 'error' in l),'?').split('/')[-1][:110]); continue
        out.append(str(subprocess.run([src+'/../prog']).returncode))
    return out[0] if out[0]==out[1] else ' | '.join(out)
def run(name,c,std,mode):
    w=f'{a.o}/{name}-{std}-{mode}'
    if os.path.exists(w): shutil.rmtree(w)
    os.makedirs(w); src=w+'/src'
    for f,t in c['files'].items():
        os.makedirs(os.path.dirname(f'{src}/{f}'),exist_ok=True); open(f'{src}/{f}','w').write(t)
    os.makedirs(src+'/dep',exist_ok=True)
    for l,t in c.get('links',{}).items(): os.symlink(t,f'{src}/{l}')
    tus=[f for f in c['files'] if f.endswith('.cpp')]
    json.dump([{'directory':src,'file':f'{src}/{t}','arguments':['clang++-19','-std=c++'+std,'-I'+src,'-c',f'{src}/{t}']} for t in tus],open(w+'/compile_commands.json','w'))
    before=value(src,tus,std)
    pol=[]
    if c.get('policy'): open(w+'/policy','w').write(c['policy']); pol=['--policy',w+'/policy']
    cmd=[a.b,'migrate','run','--from',c.get('frm','legacy'),'--to',c.get('to','acme'),'-j','1','--db',w+'/compile_commands.json','--owned',src,'--readonly',src+'/dep','--store',w+'/store','--summary',w+'/s.json','--relative-to',src,'--patch',w+'/p.patch','--vfs',w+'/v.json','--declared',w+'/d.decl','--closed-world']+pol+MODE[mode]+c.get('opts',[])
    r=subprocess.run(cmd,capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'))
    open(w+'/log','w').write(' '.join(cmd)+'\n'+r.stdout+r.stderr)
    try: s=json.load(open(w+'/s.json'))
    except Exception: s={}
    patch=open(w+'/p.patch').read() if os.path.exists(w+'/p.patch') else ''
    verdict=None
    after='-'
    if patch.strip():
        shutil.copytree(src,w+'/img/src',symlinks=True); p=subprocess.run(['patch','-s','-p0','-d',w+'/img/src','-i',w+'/p.patch'],capture_output=True,text=True)
        after=value(w+'/img/src',tus,std) if p.returncode==0 else 'PATCH '+p.stdout[:80]
        q=subprocess.run([a.b,'parse','--db',w+'/compile_commands.json','--store',w+'/vst','--owned',src,'--readonly',src+'/dep','-j','1'],capture_output=True,text=True)
        pl=next((l[5:] for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
        subprocess.run([a.b,'verify','--plan',pl,'--store',w+'/vst','--declared',w+'/d.decl','--root',src,'--post',w+'/img/src','-j','1','--findings','20','--report',w+'/r.json'],capture_output=True,text=True)
        try:
            R=json.load(open(w+'/r.json')); st=[e['name'] for x in R['agreement']['stale'] for e in x['entities']]
            verdict=R['verdict']+(f' stale {st}' if st else '')
        except Exception as e: verdict=repr(e)
    fr=[(f.get('cause'),f.get('first_failed_round')) for f in s.get('frozen_observers') or []]
    pins=[x.get('pins_added') for x in s.get('rounds',[])]
    ref=[x.get('sites_by_reason') for x in s.get('rounds',[])]
    flag='' if after in('-',before) else '  <<<<<< WRONG'
    print(f"{name} c++{std} {mode}: exit {r.returncode} stop {s.get('stop_reason')} verdict {verdict} before {before} after {after} pins {pins} frozen {fr}{flag}")
    if r.returncode: print('   ERR',[l for l in (r.stdout+r.stderr).splitlines() if 'unit_unknown' in l or 'error:' in l.lower()][:2])
    if a.v: print('   refused',ref)
    for l in patch.splitlines():
        if l[:1] in '+' and l[:3]!='+++': print('   ',l)
names=a.case or list(CASES)
for n in names:
    ms=[k for k in CASES if k==n or (n.endswith('*') and k.startswith(n[:-1]))]
    for k in ms:
        for std in (a.s.split(',') if a.s else CASES[k].get('stds',['20'])):
            for m in a.m.split(','): run(k,CASES[k],std,m)
