# p.py [-c g++-13,clang++-19] [-s 17,20,23] [-o "extra options"] [-m engine] name... : probes programs of progs.py
import sys,os,json,subprocess,shutil
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.path.dirname(__file__)); from progs import P
a=sys.argv[1:]; o={'-c':'g++-13,clang++-19','-s':'23','-o':'--closed-world','-m':'engine','-b':'$BUILD/target/799w/debug/slip','-v':''}
while a and a[0] in o: o[a[0]]=a[1]; a=a[2:]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
MO={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','20'],'ordinary':[]}
def val(d,cc,std):
    c=[f for f in os.listdir(d) if f.endswith('.cpp')]
    p=subprocess.run([cc,'-w','-std=c++'+std,'-I',d,*c,'-o',d+'.x'],cwd=d,capture_output=True,text=True)
    return subprocess.run([d+'.x']).returncode if p.returncode==0 else 'no-build:'+p.stderr[:200]
import re
def own(d):
    # rows of kind `indeterminate` in the stored verify shards
    c=[]
    for r,_,fs in os.walk(d+'/st'):
        for f in fs:
            b=open(r+'/'+f,'rb').read()
            c+=[b[m.end()] for m in re.finditer(rb'verify\.findings\.indeterminate',b)]
    return max(c or [0])
def one(j):
    n,cc,s,m=j; d=f'$BUILD/799w-p/w/{n}-{cc}-{s}-{m}'+''.join(c for c in o['-o'] if c.isalnum()); shutil.rmtree(d,ignore_errors=True)
    for f,t in P[n].items():
        p=f'{d}/s/{f}'; os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w').write(t)
    db=[{"directory":d+'/s',"file":d+'/s/'+f,"arguments":["/usr/bin/"+cc,"-std=c++"+s,"-I",d+'/s',"-c",d+'/s/'+f]} for f in sorted(P[n]) if f.endswith('.cpp')]
    json.dump(db,open(d+'/db','w'))
    c=['nice','-n','10',o['-b'],'migrate','run','--db',d+'/db','--from','legacy','--to','acme','--owned',d+'/s','--readonly',d+'/s/dep','--placement-assumptions','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',d+'/s']+MO[m]+o['-o'].split()
    r=subprocess.run(c,capture_output=True,text=True,env=env); out=r.stdout+r.stderr; open(d+'/out','w').write(out)
    q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    t=open(d+'/p').read() if os.path.exists(d+'/p') else ''
    was=val(d+'/s',cc,s); now='-'
    if t: shutil.copytree(d+'/s',d+'/i'); subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d+'/i'); now=val(d+'/i',cc,s)
    L=[f"## {n} {cc} {s} {m}: rc {r.returncode} {q.get('stop_reason')} | {was} -> {now} own {own(d)}"]
    for e in q.get('emitted') or []:
        u=e.get('undecided')
        if u: L.append('  '+e['main'].rsplit('/',1)[-1]+' equal '+str(u.get('equal'))+' accepted '+str(u['accepted'])+' '+str(u['reason'])[:230]); L+=[f"     {x['class']} {x['row']} {x['name'][:70]} {x['file'].rsplit('/',1)[-1]}:{x['line']}{' FURTHER' if x['further_places_may_exist'] else ''} {x['why'] or ''}" for x in u['differing']]
    for e in q.get('unconfirmed') or []: L.append('  unconfirmed '+str(e.get('main','')).rsplit('/',1)[-1]+' verify '+str(e.get('verify'))+': '+str(e.get('reason'))[:260])
    L+=['  > '+l[:260] for l in out.split('\n') if 'released' in l or 'further' in l]
    if o['-v'] or not q: L.append(out[-1500:])
    return '\n'.join(L)
J=[(n,c,s,m) for n in (a or P) for s in o['-s'].split(',') for c in o['-c'].split(',') for m in o['-m'].split(',')]
with ThreadPoolExecutor(5) as e:
    for x in e.map(one,J): print(x,flush=True)
