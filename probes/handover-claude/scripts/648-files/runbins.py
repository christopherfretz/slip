#!/usr/bin/python3
"""runbins.py <tag> <gcc list or -> <keep 0|1> <binary[:filter]...>: run test binaries one after another, 4 threads, nice 10; CPU and wall per binary."""
import sys,os,re,subprocess,time,json,resource
tag,g,keep=sys.argv[1:4]; S='$BUILD/648-scratch/'
E={}
for l in open(S+'build.log'):
    m=re.match(r'\s+Executable (tests/(\S+)\.rs|unittests (\S+)) \((\S+)\)',l)
    if m:
        p=m[4]; crate=None
        n=m[2]
        if n: E.setdefault(n,[]).append(p)
crates=['slip_apply','slip_cli','slip_digest','slip_kiln','slip_refactor','slip_script']; order=[]
c=-1
for l in open(S+'build.log'):
    m=re.match(r'\s+Executable (?:tests/(\S+)\.rs|unittests (\S+)) \((\S+)\)',l)
    if not m: continue
    if m[2] and 'src/lib.rs' in m[2]: c+=1
    order.append((crates[max(c,0)],m[1] or 'lib',m[3]))
open(S+'shim/cfg','w').write(f"log={S}log/{tag}.jsonl\ngcc={'' if g=='-' else g}\nkeep={keep}\n")
env=dict(os.environ,RUST_TEST_THREADS='4')
for b in sys.argv[4:]:
    b,_,f=b.partition(':'); cr,_,n=b.rpartition('/')
    hit=[x for x in order if x[1]==n and (not cr or x[0]==cr)]
    if len(hit)!=1: print('??',b,hit); continue
    cr,n,p=hit[0]; r0=resource.getrusage(resource.RUSAGE_CHILDREN); t=time.time(); os.makedirs(S+'log/out',exist_ok=True)
    env['CARGO_MANIFEST_DIR']='$BUILD/wt/648g/crates/'+cr
    with open(f'{S}log/out/{tag}.{cr}.{n}','w') as o: rc=subprocess.run(['nice','-n','10',p,*f.split()],cwd='$BUILD/wt/648g/crates/'+cr,env=env,stdout=o,stderr=subprocess.STDOUT).returncode
    r=resource.getrusage(resource.RUSAGE_CHILDREN)
    last=[l for l in open(f'{S}log/out/{tag}.{cr}.{n}',errors='replace') if l.startswith('test result')]
    d=dict(tag=tag,bin=cr+'/'+n,rc=rc,wall=round(time.time()-t,1),cpu=round(r.ru_utime+r.ru_stime-r0.ru_utime-r0.ru_stime,1),res=(last or ['?'])[-1].strip())
    print(json.dumps(d),flush=True); open(S+'log/bins.jsonl','a').write(json.dumps(d)+'\n')
