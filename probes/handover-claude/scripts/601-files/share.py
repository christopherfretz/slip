import os,select,time,multiprocessing as M,fcntl
p=os.path.join(os.getcwd(),'share.fifo')
def client(kind,q,end):
    fd=os.open(p,os.O_RDWR|(0 if kind=='block' else os.O_NONBLOCK)); n=0
    po=select.poll(); po.register(fd,select.POLLIN)
    while time.time()<end:
        if kind=='timed':
            try: b=os.read(fd,1)
            except BlockingIOError: time.sleep(.01); continue
        elif kind=='poll':
            if not po.poll(200): continue
            try: b=os.read(fd,1)
            except BlockingIOError: continue
        else: b=os.read(fd,1)
        time.sleep(.005); os.write(fd,b); n+=1
    q.put((kind,n))
for kind in ('block','poll','timed'):
    if os.path.exists(p): os.unlink(p)
    os.mkfifo(p); k=os.open(p,os.O_RDWR); os.write(k,b'++')
    q=M.Queue(); end=time.time()+6
    ps=[M.Process(target=client,args=('block',q,end)) for _ in range(8)]
    me=M.Process(target=client,args=(kind,q,end))
    for x in ps+[me]: x.start()
    r=[q.get() for _ in range(9)]
    for x in ps+[me]: x.join()
    tot=sum(n for _,n in r); mine=[n for kk,n in r if kk==kind]
    print(kind,'subject(s)',mine if kind!='block' else '(all alike) '+str(sorted(mine)),'total',tot,flush=True)
    os.close(k); os.unlink(p)
