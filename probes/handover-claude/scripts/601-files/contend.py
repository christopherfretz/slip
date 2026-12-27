# usage: contend.py <slip> <label>. Private fifo in the working directory; MAKEFLAGS only for the child.
import os,sys,time,subprocess as S,multiprocessing as M,signal,shutil,statistics as st
slip=os.path.abspath(sys.argv[1]); label=sys.argv[2]; here=os.getcwd(); SEC=float(os.environ.get('SEC','8')); HOLD=float(os.environ.get('HOLD','.01')); TOK=2
src=os.path.join(here,'src'); N=6000
if not os.path.exists(src):
    os.mkdir(src)
    for i in range(N): open(f'{src}/a{i}.cpp','w').write(f'int f{i}() {{ return {i}; }}\n')
    open(f'{src}/cdb.json','w').write('['+','.join(f'{{"directory":"{src}","file":"a{i}.cpp","command":"clang++ -std=c++17 -c a{i}.cpp"}}' for i in range(N))+']')
def client(p,t0,t1,q):
    fd=os.open(p,os.O_RDWR); n=0
    while time.monotonic()<t1:
        b=os.read(fd,1); g=time.monotonic(); time.sleep(HOLD); os.write(fd,b); n+= t0<=g<t1
    q.put(n)
def one(nclients,nslips,tag):
    d=os.path.join(here,f'run-{label}-{tag}'); shutil.rmtree(d,ignore_errors=True); os.mkdir(d); p=f'{d}/fifo'; os.mkfifo(p); h=os.open(p,os.O_RDWR); os.write(h,b'+'*TOK)
    env=dict(os.environ); [env.pop(k,None) for k in('MAKEFLAGS','CARGO_MAKEFLAGS','MFLAGS')]
    env.update(MAKEFLAGS=f'-j --jobserver-auth=fifo:{p}',LD_PRELOAD=f'{here}/shim.so',SHARE_FIFO=p,SHARE_LOG=f'{d}/log')
    ps=[S.Popen([slip,'parse','--db','cdb.json','--store',f'{d}/store{i}','-j4'],cwd=src,env=env,stdout=S.DEVNULL,stderr=open(f'{d}/err{i}','w')) for i in range(nslips)]
    lim=time.time()+60
    while not os.path.exists(f'{d}/log') or len(set(l.split()[2] for l in open(f'{d}/log') if l.count(' ')==2))<nslips:
        assert time.time()<lim and all(x.poll() is None for x in ps), open(f'{d}/err0').read()[:500]
        time.sleep(.02)
    q=M.Queue(); t0=time.monotonic()+.5; t1=t0+SEC
    cs=[M.Process(target=client,args=(p,t0,t1,q)) for _ in range(nclients)]; [c.start() for c in cs]
    while time.monotonic()<t1: time.sleep(.05)
    alive=[x.poll() is None for x in ps]; [x.send_signal(signal.SIGTERM) for x in ps if x.poll() is None]; [x.wait() for x in ps]
    won=[q.get() for _ in cs]; [c.join() for c in cs]
    ev=[l.split() for l in open(f'{d}/log')]; per=[]
    for x in ps:
        r=[int(t) for k,t,i in ev if k=='r' and int(i)==x.pid]; w=[int(t) for k,t,i in ev if k=='w' and int(i)==x.pid]
        inw=[(t,b) for t,b in zip(r,w) if t0*1e9<=t<t1*1e9]; per.append((len(inw),round(st.mean((b-t)/1e6 for t,b in inw),1) if inw else None))
    m=st.mean(won) if won else None
    print(f'{label:7} {tag:14} slip won {[a for a,_ in per]} mean hold ms {[b for _,b in per]}  clients {sorted(won)} mean {m}  ratio {per[0][0]/m if m else None}  slip alive {alive}',flush=True)
    os.close(h); shutil.rmtree(d)
for c in(1,4,8): one(c,1,f'vs{c}')
one(0,2,'two-slips')
