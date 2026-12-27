# does "count, scan, count, scan, count" let a refill through while a token is in use? private fifo.
import os,time,multiprocessing as M,fcntl,termios,array,random,sys
p=os.path.join(os.getcwd(),'churn.fifo')
if os.path.exists(p): os.unlink(p)
os.mkfifo(p); hold=os.open(p,os.O_RDWR); os.write(hold,b'+'); st=os.fstat(hold); me=os.getpid()
def count():
    a=array.array('i',[0]); fcntl.ioctl(hold,termios.FIONREAD,a); return a[0]
def scan():
    seen=False
    for q in os.listdir('/proc'):
        if not q.isdigit() or int(q) in(me,): continue
        try:
            for f in os.listdir(f'/proc/{q}/fd'):
                s=os.stat(f'/proc/{q}/fd/{f}')
                if (s.st_dev,s.st_ino)==(st.st_dev,st.st_ino): return False
        except FileNotFoundError: pass   # vanished or closed: looked at below as "changed"
        except OSError: pass
    return True
def client(own,work,end):
    os.close(hold)
    while time.time()<end:
        fd=os.open(p,os.O_RDWR); b=os.read(fd,1); time.sleep(own*random.uniform(.5,1.5)); os.write(fd,b); os.close(fd); time.sleep(work*random.uniform(.5,1.5))
for n,own,work in((2,.005,.005),(4,.005,.02),(2,.05,.05)):
    end=time.time()+14; cs=[M.Process(target=client,args=(own,work,end)) for _ in range(n)]
    for c in cs:c.start()
    time.sleep(.2); res={}
    t0=time.time(); scan(); one=time.time()-t0
    for looks in(1,2,5):
        t=time.time(); tries=passed=0
        while time.time()-t<4:
            tries+=1; ok=count()==0
            for _ in range(looks):
                ok=ok and scan() and count()==0
                if not ok: break
            passed+=ok
        res[looks]=(passed,tries)
    print(f'{n} clients own {own*1e3:.0f} ms, away {work*1e3:.0f} ms, one scan {one*1e3:.0f} ms: wrongly allowed by looks',res,flush=True)
    for c in cs:c.join()
os.unlink(p)
