"""slice2.py <corpus dir>: one parse per file, says why a file has no count"""
import json,sys,subprocess,os,concurrent.futures as F,shutil,re
c=sys.argv[1]; L=json.load(open(f'$BUILD/784r/slice-{c}/c.json')); d=f'$BUILD/784r/cnt/one-{c}'; os.makedirs(d,exist_ok=True)
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def one(i):
    e=L[i]; w=f'{d}/{i}'; shutil.rmtree(w,ignore_errors=True); os.makedirs(w); json.dump([e],open(w+'/c.json','w')); b=os.path.basename(e['file'])
    p=subprocess.run(['nice','-n','10','$BUILD/784r/slip-probe4','parse','-j','1','--db','c.json','--store',w+'/v','--owned',f'$BUILD/{c}/llvm/src/llvm'],cwd=w,env=dict(env,PROBE784=w+'/probe',PROBE784_TAG=b),capture_output=True,text=True,errors='replace')
    r=open(w+'/probe').read().rstrip('\n').split('\t') if os.path.exists(w+'/probe') else None
    shutil.rmtree(w+'/v',ignore_errors=True)
    return b,p.returncode,r,p.stderr[-260:].replace('\n',' ')
with F.ThreadPoolExecutor(3) as x: R=list(x.map(one,range(len(L))))
print(c,'files',len(R),'counted',sum(r[2] is not None for r in R),'names',sum(int(r[2][2]) for r in R if r[2]),'with a hit',sum(bool(r[2]) and r[2][3]!='{}' for r in R))
for r in R:
    if r[2] is None: print('  not counted:',r[0],'rc',r[1],r[3])
