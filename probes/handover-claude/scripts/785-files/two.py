import subprocess,os,shutil,json,sys
from concurrent.futures import ThreadPoolExecutor
S='$BUILD/785-scratch/two'; W='$BUILD/785-scratch/w584/'; exe=sys.argv[1]; names=sys.argv[2].split(','); stds=sys.argv[3].split(',')
MO={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','20'],'ordinary':[]}
CC={'clang19':'/usr/bin/clang++-19','gcc14':'/usr/bin/g++-14','gcc13':'/usr/bin/g++-13'}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d,s):
    r=[]
    for cc in CC.values():
        p=subprocess.run([cc,'-std='+s,'-w','m.cpp','-o','../x'],cwd=d,capture_output=True)
        r.append(subprocess.run([d+'/../x']).returncode if p.returncode==0 else 'CE')
    return r
def one(a):
    n,s,c,m=a; d=f'{S}/{os.path.basename(exe)}/{n}-{s}-{c}-{m}'; shutil.rmtree(d,ignore_errors=True); shutil.copytree(W+n+'/src',d+'/src')
    json.dump([{"directory":d+'/src',"file":"m.cpp","arguments":[CC[c],"-std="+s,"-c","m.cpp"]}],open(d+'/cdb.json','w'))
    p=subprocess.run([exe,'migrate','run','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',d+'/src','--readonly',d+'/src/dep','--closed-world','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',d+'/src']+MO[m],capture_output=True,text=True,env=env); open(d+'/out','w').write(p.stdout+p.stderr)
    q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    old=val(d+'/src',s); t=open(d+'/p').read() if os.path.exists(d+'/p') else ''; new='nothing'
    if t: subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d+'/src'); new=val(d+'/src',s)
    return f"{n} {s} cmd={c} {m} rc={p.returncode} {q.get('stop_reason')} | {old} -> {new}"
J=[(n,s,c,m) for n in names for s in stds for c in CC for m in MO]
with ThreadPoolExecutor(4) as P:
    for l in P.map(one,J): print(l,flush=True)
