"""slice.py <slip-probe> <corpus dir name>: guard hits over the 156 files of the library slice (parse only)"""
import json,sys,subprocess,os,collections,shutil
S,c=sys.argv[1:3]; d=f'$BUILD/784r/slice-{c}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d)
L=[e for e in json.load(open(f'$BUILD/{c}/llvm$BUILD/compile_commands.json')) if '/lib/Support/' in e['file']]
json.dump(L,open(d+'/c.json','w'))
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env.update(SLIP_HARNESS='1',PROBE784=d+'/probe',PROBE784_TAG=c)
p=subprocess.run(['nice','-n','10',S,'parse','-j','4','--db','c.json','--store',d+'/v','--owned',f'$BUILD/{c}/llvm/src/llvm'],cwd=d,env=env,capture_output=True,text=True,errors='replace')
R=[l.split('\t') for l in open(d+'/probe')]
print(c,'files',len(L),'rc',p.returncode,'counted',len(R),'names',sum(int(r[2]) for r in R),collections.Counter(r[3].strip() for r in R),p.stderr[-200:])
shutil.rmtree(d+'/v',ignore_errors=True)
