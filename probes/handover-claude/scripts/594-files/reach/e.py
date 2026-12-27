import json,os,pathlib,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$NOTES/594-files'); from progs_reach import P
slip='$BUILD/scratch/inj/slip-eng'
def one(j):
    n,std=j; F=P[n]; d=pathlib.Path(f'e/{n}-{std}').resolve(); shutil.rmtree(d,ignore_errors=True); s=d/'src'; s.mkdir(parents=True)
    for f,t in F.items(): (s/f).write_text(t)
    cpp=sorted(f for f in F if f.endswith('.cpp')); c=s/'compile_commands.json'; c.write_text(json.dumps([{"directory":str(s),"file":str(s/f),"arguments":["/usr/bin/clang++-19",f"-std=c++{std}",f"-I{s}","-c",str(s/f)]} for f in cpp]))
    p=subprocess.run([slip,'migrate','run','--from','legacy','--to','acme','-j','1','--db',c,'--owned',s,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--relative-to',s,'--judged-control','--judge-rounds','40'],capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'),timeout=600)
    S=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}; z=S.get('stayer_census') or {}
    o=[]
    for x,ps in ((s,None),(d/'im',(d/'p'))):
        if ps is not None:
            if not ps.exists() or not ps.read_text(): o.append('-'); continue
            shutil.copytree(s,x); subprocess.run(['patch','-p0','-s','-d',str(x)],input=ps.read_text(),text=True)
        for cc in('clang++-19','g++-14'):
            q=subprocess.run([cc,f'-std=c++{std}','-w',f'-I{x}',*[str(x/f) for f in cpp],'-o',str(d/'x')],capture_output=True); o.append('REJ' if q.returncode else subprocess.run([str(d/'x')]).returncode)
    return n,std,p.returncode,S.get('stop_reason'),'movers',z.get('movers'),'stayers',z.get('stayers'),'unattributed',S.get('judge_unattributed'),'rounds',S.get('judge_rounds'),o
with ThreadPoolExecutor(4) as x:
    for r in x.map(one,[(n,std) for n in('both-read-k','class','class-chain-use') for std in('20','23')]): print(*r,flush=True)
