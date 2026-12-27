import subprocess,os,json,shutil
B={'main':'$BUILD/764-scratch/slip-main-daaebf90b6','445':'$BUILD/target/609j/release/slip'}
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
R='$BUILD/765-scratch/w/c++17-%s/v'
def vals(d,s):
    o=[]
    for c in('clang++-19','g++-13','g++-14'):
        r=subprocess.run([c,'-w','-std='+s,'-I'+d,d+'/own/a.cpp','-o',d+'/x'],capture_output=True); o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
SRC={}
W='$BUILD/765-scratch/w/c++20-h-d1_runtime/main-ordinary/'
H=open(W+'dep/d.h').read(); A=open('$BUILD/765-scratch/w/c++20-h-d1_runtime/main-engine/own/a.cpp').read()
SRC['as sent']=(H,A)
H1=H.replace("(n = sizeof(T) == 4 ? 7 : 50)","(n = 50)")
A1="\n".join(l for l in A.split("\n") if not l.startswith("int *b"))
SRC['one initializer']=(H1,A1)
SRC['one initializer, control']=(H1.replace('int hit(const KS<int> &); }','int other(const KS<int> &); }'),A1)
assert H1!=H and A1!=A
for s in('c++17','c++20','c++23'):
  for n,(h,a) in SRC.items():
    for b,x in B.items():
      for m in M:
        if b=='445' and s!='c++20': continue
        d=f"$BUILD/scratch/t765g/w2/{s}-{n.replace(' ','').replace(',','')}-{b}-{m}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
        open(d+'/dep/d.h','w').write(h); open(d+'/own/a.cpp','w').write(a)
        json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+s,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/c.json','w'))
        v=vals(d,s)
        r=subprocess.run([x,'migrate','run','--db',d+'/c.json','--from','legacy','--to','acme','--owned',d+'/own','--readonly',d+'/dep','--closed-world','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',d,*M[m]],env=env,capture_output=True,text=True)
        st=json.load(open(d+'/q')).get('stop_reason') if os.path.exists(d+'/q') else r.stderr[-120:]
        w=None
        if os.path.exists(d+'/p') and os.path.getsize(d+'/p'): subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d,check=True); w=vals(d,s)
        print(s,n,b,m,st,v,'->',w,'' if w is None else 'WRONG' if w!=v else 'same',flush=True)
