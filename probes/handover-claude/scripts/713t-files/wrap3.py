#!/usr/bin/python3
# throwaway, stands in place of target/debug/slip while the 19 tests run: OLD (the base without the comparison) answers the test, so that it
# goes through all its programs; since 17:0x NEW answers the test and OLD runs beside, so FAILED = an assertion that turns, and both results are kept in runs/<tag>/ for values.py
import json,os,shutil,subprocess,sys,uuid
NEW=os.path.realpath(sys.argv[0])+'.real'; OLD='$BUILD/713t-scratch/slip.old'; O='$BUILD/713t-scratch/runs/'; a=sys.argv[1:]
if a[:2]!=['migrate','run']: os.execv(NEW,[NEW]+a)
def opt(b,k): return b[b.index(k)+1] if k in b else None
def read(b,k): f=opt(b,k); return open(f,errors='replace').read() if f and os.path.exists(f) else ''
src=opt(a,'--relative-to') or opt(a,'--owned'); d=O+os.path.basename(os.path.dirname(os.path.abspath(src)))+'.'+uuid.uuid4().hex[:6]
shutil.copytree(src,d+'/src',symlinks=True); db=opt(a,'--db')
if db and not os.path.exists(db): db=db.split('=',1)[1]
if db: shutil.copy(db,d+'/db.json')
b=list(a)
for k in ('--store','--summary','--patch','--vfs','--declared','--rounds-dir'):
    if k in b: b[b.index(k)+1]=b[b.index(k)+1].rstrip('/')+'.new'
if not db and not os.path.exists(opt(b,'--store')): shutil.copytree(opt(a,'--store'),opt(b,'--store'))  # --plan: the plan is in the store
for k,f in (('--summary','summary'),('--patch','patch')):
    if k not in b: b+=[k,d+'/'+f+'.new']
if opt(b,'--rounds-dir'): os.makedirs(opt(b,'--rounds-dir'),exist_ok=True)
n=subprocess.run([OLD]+b,stdin=subprocess.DEVNULL,capture_output=True)
r=subprocess.run([NEW]+a,stderr=subprocess.PIPE)
side=lambda p,c:dict(rc=p.returncode,patch=read(c,'--patch'),summary=read(c,'--summary'),err=p.stderr.decode('utf8','replace')[-1500:])
json.dump(dict(argv=a,src=os.path.abspath(src),new=side(r,a),old=side(n,b),answer='new'),open(d+'/run.json','w'))
sys.stderr.buffer.write(r.stderr); sys.stderr.flush(); sys.exit(r.returncode if r.returncode>=0 else 128-r.returncode)
