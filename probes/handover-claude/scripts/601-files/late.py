import os,subprocess,select,sys,time,random
p=os.path.join(os.getcwd(),'late.fifo')
if os.path.exists(p): os.unlink(p)
os.mkfifo(p); fd=os.open(p,os.O_RDWR|os.O_NONBLOCK)
env={'PATH':os.environ['PATH']}  # no MAKEFLAGS: the shared pool is not reachable
lost=0;N=1000
for i in range(N):
    c=subprocess.Popen(['./late',p],stdout=subprocess.PIPE,env=env)
    c.stdout.readline(); os.write(fd,b'+'); c.wait(); c.stdout.close()
    try: assert os.read(fd,9)==b'+'
    except BlockingIOError: lost+=1
print('late byte lost',lost,'of',N)
os.unlink(p)
