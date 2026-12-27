import subprocess,os,json,shutil,sys
from concurrent.futures import ThreadPoolExecutor
W=os.getcwd()+'/w-'+os.environ['TAG']; EXE=os.environ['EXE']
from progs2 import *
CC=('clang++-19','clang++-22','g++-13','g++-14')
def vals(r,std,t):
    o=[]
    for c in CC:
        x=f'{r}/../x-{t}-{c}'; f=sorted('own/'+n for n in os.listdir(r+'/own') if n.endswith('.cpp'))
        q=subprocess.run([c,f'-std=c++{std}','-Idep','-Iown',*f,'-o',x],cwd=r,capture_output=True); o.append(str(subprocess.run([x]).returncode) if q.returncode==0 else 'ERR')
    return '/'.join(o)
def one(a):
    n,std,mn=a; d=f'{W}/{n.replace(" ","_").replace(",","").replace(":","")}-{std}-{mn}'; shutil.rmtree(d,ignore_errors=True); r=d+'/src'; os.makedirs(r+'/own'); os.makedirs(r+'/dep')
    F=dict(C[n][0]); F['own/zz.cpp']='namespace legacy { int zz_other() { return 0; } }\n'
    for p,t in F.items(): open(r+'/'+p,'w').write(t)
    json.dump([{'directory':r,'file':p,'arguments':['clang++-19',f'-std=c++{std}','-Idep','-Iown','-c',p,'-o',p+'.o']} for p in F if p.endswith('.cpp')],open(d+'/cdb.json','w'))
    M={'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40'],'ordinary':[]}
    o=subprocess.run([EXE,'migrate','run','--closed-world','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r+'/own','--readonly',r+'/dep','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',r]+M[mn],cwd=d,capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'))
    open(d+'/err','w').write(o.stdout+o.stderr)
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; t='-'; fs=[]
    if p:
        fs=sorted({l.split()[1].split('/')[-1] for l in p.splitlines() if l.startswith('+++ ')}); shutil.copytree(r,d+'/post'); subprocess.run(['patch','-p0','-s'],cwd=d+'/post',input=p,text=True); t=vals(d+'/post',std,'post')
    main=[f for f in fs if f!='zz.cpp']
    k='MOVES' if main else ('NOTHING of it' if fs else 'NO PATCH')
    e=''
    if not main: e=' | '+next((l for l in (o.stderr+o.stdout).splitlines() if 'unit_unknown' in l or 'error' in l.lower()),'')[:230]
    return f"{n:42} {std} {mn:9} exit {o.returncode} {k:14} {','.join(fs):22} {vals(r,std,'pre')} -> {t}{e}"
ONLY=sys.argv[3].split(',') if len(sys.argv)>3 else [n[:2] for n in C]; stds=[int(x) for x in sys.argv[1].split(',')]; modes=sys.argv[2].split(',')
with ThreadPoolExecutor(5) as e:
    for x in e.map(one,[(n,s,m) for n in C if n[:2] in ONLY for s in stds for m in modes]): print(x,flush=True)
