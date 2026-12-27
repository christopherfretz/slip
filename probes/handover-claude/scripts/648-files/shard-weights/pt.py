"""pt.py <out.jsonl>: each test of the two split binaries, and the other image binaries whole, in a process with one test thread, 4 at once; CPU of the process tree and of g++ alone."""
import glob,shutil,sys,os,re,subprocess,json,threading,queue
S='$BUILD/648-scratch/'
E={}
for l in open(S+'head-build.log'):
    m=re.match(r'\s+Executable (?:tests/(\S+)\.rs|unittests (\S+)) \((\S+)\)',l)
    if m and m[1]: E.setdefault(m[1],m[3])
crate={'relocate_blocks':'slip_refactor','relocate_refusals':'slip_refactor'}
W=[(b,None) for b in('verify','relocate_refusals','verify_wrong_images','verify_job','gstr','relocate_blocks')]
for b in('relocate_render_verify','migrate_run'):
    o=subprocess.run([E[b],'--list'],capture_output=True,text=True,cwd='$BUILD/wt/648s2/crates/slip_cli').stdout
    W+=[(b,l[:-6]) for l in o.splitlines() if l.endswith(': test')]
q=queue.Queue(); [q.put((i,w)) for i,w in enumerate(W)]
lk=threading.Lock(); out=open(sys.argv[1],'w')
def sec(t):
    m=re.match(r'(\d+)m([\d.]+)s$',t); return int(m[1])*60+float(m[2])
def go():
    while True:
        try: i,(b,t)=q.get_nowait()
        except queue.Empty: return
        d=f'$BUILD/wt/648s2/crates/{crate.get(b,"slip_cli")}'; g=f'{S}pt/l/{i}.d/log'; os.makedirs(g[:-4],exist_ok=True)
        for v in('13','14'): shutil.copy(f'{S}pt/bin/g++-{v}',g[:-4])
        for x in glob.glob(g+'.*'): os.remove(x)
        env=dict(os.environ,RUST_TEST_THREADS='1',CARGO_MANIFEST_DIR=d,PATH=g[:-3]+':'+os.environ['PATH'])
        with open(f'{S}pt/l/{i}.o','w') as f: p=subprocess.Popen(['nice','-n','10',E[b],*(['--exact',t] if t else [])],cwd=d,env=env,stdout=f,stderr=subprocess.STDOUT)
        _,st,r=os.wait4(p.pid,0); p.returncode=st
        G=[sum(map(sec,open(x).read().split('\n')[1].split())) for x in glob.glob(g+'.*')]
        with lk: out.write(json.dumps(dict(b=b,t=t,rc=st,cpu=round(r.ru_utime+r.ru_stime,2),gcc=round(sum(G),2),n=len(G)))+'\n'); out.flush()
T=[threading.Thread(target=go) for _ in range(4)]; [t.start() for t in T]; [t.join() for t in T]
print('done')
