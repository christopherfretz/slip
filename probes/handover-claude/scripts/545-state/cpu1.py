import sys,resource,subprocess as sp
T=sys.argv[3]; N=int(sys.argv[4])
def c(): r=resource.getrusage(resource.RUSAGE_CHILDREN); return r.ru_utime+r.ru_stime
P=[('main',sys.argv[1],'$BUILD/wt/545-base/crates/slip_cli'),('head',sys.argv[2],'$BUILD/wt/545/crates/slip_cli')]; o={'main':[],'head':[]}
for _ in range(N):
    for n,b,d in P:
        a=c(); r=sp.run([b,'--test-threads='+T],cwd=d,capture_output=True); assert r.returncode==0; o[n].append(round(c()-a,2))
for n in o: print(T,n,o[n],'min',min(o[n]))
print('min ratio',round(min(o['head'])/min(o['main']),3))
