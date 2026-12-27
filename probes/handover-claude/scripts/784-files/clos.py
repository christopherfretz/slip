"""names that reach the guard, one parse per file of the C++23 closure on libstdc++ 13 (level 22)"""
import json,subprocess,os,concurrent.futures as F,shutil,collections
C='$BUILD/corpus13gp/llvm'; want=collections.Counter(json.load(open('$BUILD/784r/cnt/closure-files.json')))
L=[]
for e in json.load(open('$BUILD/755-scratch/db13gp-closure-all.json')):
    if want[e['file']]>0: want[e['file']]-=1; L.append(e)
print('files wanted without a command:',list(want.elements())[:5],flush=True)
d='$BUILD/784r/cnt/one-closure'; os.makedirs(d,exist_ok=True)
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def one(i):
    e=L[i]; w=f'{d}/{i}'; shutil.rmtree(w,ignore_errors=True); os.makedirs(w); json.dump([e],open(w+'/c.json','w')); b=e['file'][len(C)+1:]
    p=subprocess.run(['nice','-n','10','$BUILD/784r/slip-probe4','parse','-j','1','--db','c.json','--store',w+'/v','--owned',C+'/src/llvm'],cwd=w,env=dict(env,PROBE784=w+'/probe',PROBE784_TAG=b),capture_output=True,text=True,errors='replace')
    r=open(w+'/probe').read().rstrip('\n').split('\t') if os.path.exists(w+'/probe') else None
    shutil.rmtree(w+'/v',ignore_errors=True)
    return b,p.returncode,r,(p.stdout+p.stderr)[-260:].replace('\n',' ')
with F.ThreadPoolExecutor(3) as x: R=list(x.map(one,range(len(L))))
print('closure files',len(R),'counted',sum(r[2] is not None for r in R),'names',sum(int(r[2][2]) for r in R if r[2]),'with a hit',sum(bool(r[2]) and r[2][3]!='{}' for r in R))
for r in R:
    if r[2] is None or r[2][3]!='{}': print('  ',r)
