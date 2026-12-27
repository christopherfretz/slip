import json,subprocess,resource,pathlib,shutil,shlex
db=json.load(open('$BUILD/job76/real/w-C4/compile_commands.json'))[::60]
for e in db:
    a=e.pop('arguments',None) or shlex.split(e.pop('command')); e['arguments']=['-std=c++20' if x.startswith('-std=') else x for x in a]
r=pathlib.Path('$BUILD/616-scratch/cpu2'); r.mkdir(exist_ok=True); (r/'cdb').write_text(json.dumps(db))
def sh(a):
    b=resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime; p=subprocess.run([str(x) for x in a],capture_output=True,text=True); return p,resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime-b
for i in range(7):
    for b in ('slip-main','slip-head-rel'):
        st=r/'st'; shutil.rmtree(st,ignore_errors=True); S='$BUILD/616-scratch/'+b
        p,t=sh([S,'parse','-j','4','--db',r/'cdb','--store',st]); plan=next(l[5:].strip() for l in p.stdout.splitlines() if l.startswith('plan '))
        v,u=sh([S,'verify','-j','4','--plan',plan,'--store',st,'--report',r/'rep']); n=sum(f.stat().st_size for f in st.rglob('*') if f.is_file())
        print(b,len(db),'commands parse',round(t,1),'verify',round(u,1),'user s; store bytes',n,flush=True)
shutil.rmtree(r)
