#!/usr/bin/python3
"""cmpbins.py <out.jsonl> <bin...>: base (648g) and head (648s2) of each test binary in turn, 4 threads, nice 10."""
import sys,os,re,subprocess,time,json,resource,glob
S='$BUILD/648-scratch/'
def exes(log):
    E={};c=None
    for l in open(log):
        m=re.match(r'\s+Executable (?:tests/(\S+)\.rs|unittests (\S+)) \((\S+)\)',l)
        if m and m[1]: E.setdefault(m[1],m[3])
    return E
B,H=exes(S+'base-build2.log'),exes(S+'head-build.log')
crate={'image':'slip_apply','wp390_lines':'slip_apply','header':'slip_script','relocate_blocks':'slip_refactor','relocate_refusals':'slip_refactor','relocate_render':'slip_refactor'}
for b in sys.argv[2:]:
    for side,E,wt in (('base',B,'648g'),('head',H,'648s2')):
        if b not in E: continue
        cr=crate.get(b,'slip_cli'); d=f'$BUILD/wt/{wt}/crates/{cr}'
        env=dict(os.environ,RUST_TEST_THREADS='4',CARGO_MANIFEST_DIR=d)
        r0=resource.getrusage(resource.RUSAGE_CHILDREN);t=time.time()
        with open(f'{S}log/cmp.{side}.{b}','w') as o: rc=subprocess.run(['nice','-n','10',E[b]],cwd=d,env=env,stdout=o,stderr=subprocess.STDOUT).returncode
        r=resource.getrusage(resource.RUSAGE_CHILDREN)
        res=[l for l in open(f'{S}log/cmp.{side}.{b}',errors='replace') if l.startswith('test result')]
        j=dict(bin=b,side=side,rc=rc,wall=round(time.time()-t,1),cpu=round(r.ru_utime+r.ru_stime-r0.ru_utime-r0.ru_stime,1),load=os.getloadavg()[0],res=(res or ['?'])[-1].strip())
        open(sys.argv[1],'a').write(json.dumps(j)+'\n')
