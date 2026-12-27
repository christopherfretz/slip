# refill by draining first. Private fifo in the working directory. usage: churn2.py <form> <seconds per pattern>
#  given   : drain, scan /proc once, FIONREAD == 0 -> write the full number
#  twice   : the same with two scans
#  watched : inotify IN_OPEN on the fifo before the drain; look at every process, list again until no process is new;
#            FIONREAD == 0 and nobody opened the fifo meanwhile -> write the full number
#  notake  : as watched, but nothing is taken: look, count, then nobody opened the fifo up to here -> write the difference
# Clients never lose a token, so the full number is right only if the drain itself took all of them.
import os,sys,time,ctypes,struct,multiprocessing as M,fcntl,termios,array,random
form=sys.argv[1]; SEC=float(sys.argv[2]); libc=ctypes.CDLL(None,use_errno=True); me=os.getpid()
def pids(): return [int(q) for q in os.listdir('/proc') if q.isdigit()]
def has(q,key):
    try:
        for f in os.listdir(f'/proc/{q}/fd'):
            try: s=os.stat(f'/proc/{q}/fd/{f}')
            except FileNotFoundError: continue
            if (s.st_dev,s.st_ino)==key: return True
    except (FileNotFoundError,ProcessLookupError): pass
    return False
def clean(key):                       # nobody but us has the fifo open
    if form not in('watched','notake'):
        return all(not any(has(q,key) for q in pids() if q!=me) for _ in range(2 if form=='twice' else 1))
    looked={me}
    while True:
        new=[q for q in pids() if q not in looked]
        if not new: return True
        for q in new:
            if has(q,key): return False
            looked.add(q)
def client(p,own,away,end):
    while time.time()<end:
        fd=os.open(p,os.O_RDWR); b=os.read(fd,1); time.sleep(own*random.uniform(.5,1.5)); os.write(fd,b); os.close(fd); time.sleep(away*random.uniform(.5,1.5))
for n,own,away,tok in((2,.005,.005,1),(4,.005,.02,1),(2,.05,.05,1),(4,.005,.005,2)):
    p=os.path.join(os.getcwd(),f'churn-{form}-{me}.fifo'); os.mkfifo(p); f=os.open(p,os.O_RDWR|os.O_NONBLOCK|os.O_CLOEXEC); os.write(f,b'+'*tok); st=os.fstat(f); key=(st.st_dev,st.st_ino)
    ino=libc.inotify_init1(os.O_NONBLOCK|os.O_CLOEXEC); assert ino>=0 and libc.inotify_add_watch(ino,p.encode(),0x20)>=0
    def opened():
        try: return bool(os.read(ino,65536))
        except BlockingIOError: return False
    os.close(os.open(p,os.O_RDWR)); assert opened() and not opened(), 'inotify does not see an open'
    def count(): a=array.array('i',[0]); fcntl.ioctl(f,termios.FIONREAD,a); return a[0]
    end=time.time()+SEC; os.set_inheritable(f,False)
    def child(): os.close(f); os.close(ino); client(p,own,away,end)
    cs=[M.Process(target=child) for _ in range(n)]; [c.start() for c in cs]; time.sleep(.2)
    tries=short=wrong=right=0
    while time.time()<end-.3:
        while opened(): pass
        tries+=1; got=b''
        if form=='notake':
            ok=clean(key); got=b'+'*count(); ok=ok and not opened()
        else:
            try: got=os.read(f,64)
            except BlockingIOError: pass
            ok=clean(key) and count()==0 and not(form=='watched' and opened())
        short+=len(got)<tok
        if ok: wrong+=len(got)<tok; right+=len(got)==tok
        if got and form!='notake': os.write(f,got)
    [c.join() for c in cs]
    alone=0
    for _ in range(100):
        while opened(): pass
        alone+= not(clean(key) and count()==tok and not opened()) if form=='notake' else 0
    if form=='notake': print(f'alone: refused {alone} of 100',flush=True)
    assert count()==tok
    print(f'{form:8} {n} clients, pool {tok}, own {own*1e3:.0f} ms away {away*1e3:.0f} ms: tries {tries}, a token was out in {short}; wrongly allowed {wrong}, rightly allowed {right}',flush=True)
    os.close(f); os.close(ino); os.unlink(p)
