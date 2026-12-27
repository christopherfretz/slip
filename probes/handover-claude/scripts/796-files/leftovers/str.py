# str.py <slip> <stds> <libs 13,14> <names,|all>: programs with <string>; ordinary, ladders, engine; [compiler word, default g++-<lib> = level 22, clang++-19 = level 19]; g++ of the same library gives the values
from concurrent.futures import ThreadPoolExecutor
import subprocess,os,json,shutil,sys,glob
EXE=sys.argv[1]; S=sys.argv[2].split(','); L=sys.argv[3].split(','); N=sys.argv[4]; CC=sys.argv[5] if len(sys.argv)>5 else 'g++'
HERE=os.path.dirname(os.path.abspath(__file__)); W='$BUILD/f7/lo/'+os.path.basename(EXE)+'-'+CC; env=dict(os.environ,SLIP_HARNESS='1')
P=json.load(open(HERE+'/progs.json'))
MODES=(('ordinary',[]),('ladders',['--site-ladders','--judge-rounds','20']),('engine',['--judged-control','--judge-rounds','20']))
def inc(v): return ['--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/'+v]
def rows(d):
    out={}
    for f in sorted(glob.glob(d+'/st/shards/*/verify*/*.shard')):
        r=subprocess.run([EXE,'dump',f],capture_output=True)
        if r.returncode: continue
        x=json.loads(r.stdout)['sections']; v=x.get('verdict') or {}
        for w in (x.get('causes') or {}).get('not_waived') or []: k=(w['rule'],w['kind'],w['cause'],w['keys']); out[k]=out.get(k,0)+1
    return out
def one(a):
    n,s,v,m,fl=a; t=P[n]
    d=f'{W}/{n}-{s}-{v}-{m}'; shutil.rmtree(d,ignore_errors=True); r=d+'/s'; os.makedirs(r); 
    if '//--main\n' in t:
        os.makedirs(d+'/dep'); a,b=t.split('//--main\n'); open(d+'/dep/d.h','w').write('#pragma once\n'+a); t='#include "../dep/d.h"\n'+b
    open(r+'/m.cpp','w').write(t)
    json.dump([dict(directory=r,file=r+'/m.cpp',arguments=[CC if '-' in CC else 'g++-'+v,'-std=c++'+s,*inc(v),'-c',r+'/m.cpp','-o','x.o'])],open(d+'/cdb.json','w')); open(d+'/policy','w').write('')
    def val(p):
        q=subprocess.run(['g++-'+v,'-std=c++'+s,'-w',p,'-o',d+'/a'],capture_output=True,text=True)
        return str(subprocess.run([d+'/a']).returncode) if q.returncode==0 else 'ERR '+q.stderr[:200]
    o=subprocess.run([EXE,'migrate','run','--closed-world','--db',d+'/cdb.json','--policy',d+'/policy','--from','legacy','--to','acme','--owned',r,'--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',r,*(['--readonly',d+'/dep'] if os.path.exists(d+'/dep') else []),*fl],capture_output=True,text=True,env=env)
    open(d+'/out','w').write(o.stdout+o.stderr); p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; img='nothing'
    if p: os.makedirs(d+'/i'); shutil.copy(r+'/m.cpp',d+'/i/m.cpp'); subprocess.run(['patch','-s',d+'/i/m.cpp'],input=p,text=True); img=val(d+'/i/m.cpp')
    q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    return (f"{n:12} c++{s} lib{v} {m:8} rc{o.returncode} {q.get('stop_reason')} | {val(r+'/m.cpp')} -> {img} | {rows(d)}")
J=[(n,s,v,m,fl) for n in P if N=='all' or n in N.split(',') for s in S for v in L for m,fl in MODES]
with ThreadPoolExecutor(6) as ex:
    for x in ex.map(one,J): print(x,flush=True)
