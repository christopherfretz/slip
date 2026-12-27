"""hand.py <name of p/> <std> <mode ord|lad> [dep-sub old new]: run migrate run on a copy"""
import sys,os,subprocess,json,shutil,re
name,std,mode=sys.argv[1:4]
S=os.environ.get('SLIP','$BUILD/target/472f/debug/slip')
d=f'$BUILD/631r/h/{name}-{std}-{mode}'; 
if os.path.isdir(d): shutil.rmtree(d)
shutil.copytree(f'$BUILD/631r/p/{name}/pre',d+'/src',ignore=shutil.ignore_patterns('a.out'))
if len(sys.argv)>4:
    f=d+'/src/dep/d.h'; t=open(f).read(); assert sys.argv[4] in t; open(f,'w').write(t.replace(sys.argv[4],sys.argv[5]))
units=[f for f in os.listdir(d+'/src') if f.endswith('.cpp')]
json.dump([dict(directory=d+'/src',file=d+'/src/'+u,command=f'clang++-19 -std={std} -c {u}') for u in units],open(d+'/cdb.json','w'))
a=[S,'migrate','run','-j','1','--from','legacy','--to','acme','--db',d+'/cdb.json','--owned',d+'/src','--store',d+'/store','--summary',d+'/s.json','--patch',d+'/p.patch']
if os.path.isdir(d+'/src/dep'): a+=['--readonly',d+'/src/dep']
if mode=='lad': a+=['--site-ladders','--judge-rounds','10']
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
r=subprocess.run(a,capture_output=True,text=True,env=env)
print(r.returncode,r.stdout[-900:],r.stderr[-1500:]); s=json.load(open(d+'/s.json'))
print(s['stop_reason'],s.get('startup_order',{}).get('state'),json.dumps(s.get('not_accepted'))[:1500]); print(open(d+'/p.patch').read()[:1500])
