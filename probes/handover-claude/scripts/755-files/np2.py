import json,subprocess,os,shutil,sys
src=open('$BUILD/755-scratch/acc.py').read(); J=src.split("J='''")[1].split("'''")[0]
S={'s3e':'$BUILD/755-scratch/slip-s3e','np':'$BUILD/755-scratch/slip-steps'}
b=sys.argv[1]; std=sys.argv[2] if len(sys.argv)>2 else 'c++17'
extra=''.join(f'struct Un{i} {{ int v = {i}; }};\ninline int un{i}() {{ Un{i} u; return u.v; }}\n' for i in range(6))
F={'dep/d.h':'#pragma once\nnamespace acme { }\n','own/j.h':J,'own/a.cpp':'#include "own/j.h"\nnamespace legacy {\n'+extra+'}\nusing namespace legacy;\nint main() { Ref r; json::Value v(r); json::Value w(json::Opt<int>{4}); return v.k * 10 + w.k + un0(); }\n'}
d=f'$BUILD/755-scratch/w/np/{b}-{std}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
for f,t in F.items(): open(d+'/'+f,'w').write(t)
json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
r=subprocess.run([S[b],'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,'--judged-control','--judge-rounds','40'],cwd=d,env=env,capture_output=True,text=True)
print([l for l in r.stderr.splitlines() if 'T755' in l][:6])
q=json.load(open(d+'/q')); print(b,std,q.get('stop_reason'),'patch',os.path.getsize(d+'/p') if os.path.exists(d+'/p') else 0)
def find(o,k):
  if isinstance(o,dict):
    if k in o: yield o[k]
    for v in o.values(): yield from find(v,k)
  elif isinstance(o,list):
    for v in o: yield from find(v,k)
print(open(d+'/p').read() if os.path.exists(d+'/p') else '')
for s in find(q,'stays'):
  for x in s: print(' stay',len(x['units']),sorted({u['reason'] for u in x['units']}),[u['name'] for u in x['units']],'files',x['files']); print('   rows',[(y['reason'],y['evidence'].get('kind'),y['evidence'].get('name','')[:40] if isinstance(y['evidence'],dict) else y['evidence']) for r in x['unpublished']['readers'] for y in r['rows']][:4])
for s in find(q,'refused_stay'): print(' refused stay',str(s)[:600])
