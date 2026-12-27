# A process that has the token hands it to a child by fork and exits, again and again; the fifo stays open all the time.
# Pool of 1, the token is never returned: every "nobody has it open" is wrong. forms: list once / list until nothing is new
import os,sys,time
SEC=float(sys.argv[1]); p=os.path.join(os.getcwd(),f'fork-{os.getpid()}.fifo'); os.mkfifo(p); me=os.getpid()
stop=p+'.stop'; f=os.open(p,os.O_RDWR|os.O_CLOEXEC); st=os.fstat(f); key=(st.st_dev,st.st_ino); keep=float(sys.argv[2])
if os.fork()==0:
    os.close(f); fd=os.open(p,os.O_RDWR); hops=0
    while not os.path.exists(stop):
        if os.fork(): os._exit(0)
        time.sleep(keep)
    os._exit(0)
time.sleep(.2)
def pids(): return [int(q) for q in os.listdir('/proc') if q.isdigit()]
def has(q):
    try:
        for x in os.listdir(f'/proc/{q}/fd'):
            try: s=os.stat(f'/proc/{q}/fd/{x}')
            except FileNotFoundError: continue
            if (s.st_dev,s.st_ino)==key: return True
    except (FileNotFoundError,ProcessLookupError): pass
    return False
def once(): return not any(has(q) for q in pids() if q!=me)
def closed(limit=.5):
    looked={me}; t=time.time()
    while True:
        new=[q for q in pids() if q not in looked]
        if not new: return True
        for q in new:
            if has(q): return False
            looked.add(q)
        if time.time()-t>limit: return False
for name,fn in(('one listing',once),('two scans',lambda: once() and once()),('until nothing is new',closed)):
    n=w=0; t=time.time()
    while time.time()-t<SEC: n+=1; w+=fn()
    print(f'fork every {keep*1e3} ms, {name}: tries {n}, wrongly "nobody" {w}',flush=True)
open(stop,'w').close(); time.sleep(.3); os.close(f); os.unlink(p); os.unlink(stop)
