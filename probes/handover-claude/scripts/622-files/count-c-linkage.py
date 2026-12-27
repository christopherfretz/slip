#!/usr/bin/env python3
"""count-c-linkage.py <slip> <compile_commands.json> <root namespace> <out> <path substring>...
Functions and variables with C language linkage whose name is under the root, from the front end's
records (`slip units --key-fields`, parent `c_linkage`). At most 24 units a process, 4 processes."""
import sys,json,subprocess,os,concurrent.futures as cf
slip,db,root,out,subs=sys.argv[1],sys.argv[2],sys.argv[3],sys.argv[4],sys.argv[5:]
os.makedirs(out,exist_ok=True)
files=sorted({os.path.normpath(os.path.join(x['directory'],x['file'])) for x in json.load(open(db))})
files=[f for f in files if any(s in f for s in subs)]
r=subprocess.run([slip,'plan','--db',db,'--store',out+'/store'],capture_output=True,text=True)
plan=next(l.split()[1] for l in r.stdout.splitlines() if l.startswith('plan '))
def run(i):
    part=files[i:i+24]; a=[]
    for f in part: a+=['--only',f]
    q=subprocess.run([slip,'units','--plan',plan,'--store',out+'/store','--key-fields']+a,capture_output=True,text=True)
    if q.returncode: print('batch',i,'rc',q.returncode,q.stderr[-300:],flush=True)
    L=[l for l in q.stdout.splitlines()]
    return len(L),[l for l in L if len(l.split())>5 and l.split()[4]=='c_linkage']
n=0;U=set()
with cf.ThreadPoolExecutor(4) as ex:
    for k,L in ex.map(run,range(0,len(files),24)): n+=k; U|=set(L)
open(out+'/c_linkage.txt','w').write('\n'.join(sorted(U))+'\n')
name=lambda l:l.split(' ',6)[6]
ids={}
for l in U: ids.setdefault(l.split()[0],l)
inroot=[l for l in ids.values() if (root+'::') in name(l).split('(')[0]]
print('units parsed',len(files),'lines',n,'C linkage units',len(ids),'under the root',len(inroot))
for l in sorted(inroot,key=name): print('  ',l.split()[1],l.split()[3],name(l))
