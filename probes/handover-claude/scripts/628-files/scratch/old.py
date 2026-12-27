# a store made by OLD, then NEW on the same store and sources, both modes
import sys,os,json,shutil,subprocess
sys.argv=['f1.py','$BUILD/target/main-ed4c90c1aa/release/slip','$BUILD/628-scratch/oldstore','1']
exec(open('$BUILD/628-scratch/f1.py').read().split("new=[c for c")[0])
OLD=P.SLIP; NEW='$BUILD/628-scratch/slip-f1a'
keep=[None]; realrm=shutil.rmtree
for n in ('indet_elab','vla','vlasize','plain','F_other'):
  for lad in (False,True):
    P.SLIP=OLD; r0=P.go(n,'c++20',lad)
    d=f"{P.OUT}/{n}-c++20-{'l' if lad else 'o'}"
    sh=lambda: {os.path.join(r,f)[len(d):]:os.path.getmtime(os.path.join(r,f)) for r,_,fs in os.walk(d+'/store/shards') if '/verify' in r for f in fs}
    a=sh()
    # the old shards must be complete readings, without section 71
    was=[]
    for k in a:
        j=json.loads(subprocess.run([NEW,'dump',d+k],capture_output=True,text=True).stdout)['sections']
        was.append((j['outcome']['status'],j.get('verdict',{}).get('kind'),'strings' in j))
    assert was and all(o=='ok' and v in ('verified','mismatch') and not t for o,v,t in was),(n,lad,was)
    s=d+'/src'
    p0=open(d+'/final.patch').read()
    args=[NEW,'migrate','run','--from','legacy','--to','acme','-j','1','--db',s+'/compile_commands.json','--owned',s,'--readonly',s+'/dep','--store',d+'/store','--summary',d+'/summary2.json','--relative-to',s,'--patch',d+'/final2.patch','--vfs',d+'/vfs2.json','--declared',d+'/d2.decl']+(['--site-ladders'] if lad else [])
    x=subprocess.run(args,capture_output=True,text=True,env=P.env)
    b=sh(); same=[k for k in a if k in b and a[k]==b[k]]; j=json.load(open(d+'/summary2.json')) if x.returncode==0 else {}
    print(was,n,'lad' if lad else 'ord','rc',x.returncode,'| old',r0.split('run=')[-1],'| old shards',len(a),'after',len(b),'untouched',len(same),'| patch same',p0==(open(d+'/final2.patch').read() if x.returncode==0 else None),'| strings',json.dumps({k:(v if k!='listed' else [y['name'] for y in v]) for k,v in j.get('strings',{}).items()}),x.stderr[-200:])
    print('    ',[l[:150] for l in x.stdout.splitlines() if 'stringised' in l])
