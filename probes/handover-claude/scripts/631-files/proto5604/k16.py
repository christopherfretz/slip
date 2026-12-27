# the unit where the second parse cost 16 % of peak memory: the line, and instructions and peak with the summary off/on/on/off, three times; and the option
import json,sys,re
sys.path.insert(0,'$BUILD/651-scratch'); import k5604,shlex
def cost(e,lvl,env,extra=[]):
    x=dict(e); x['arguments']=[*e['arguments'][:-1],*extra,e['arguments'][-1]]
    r,k=k5604.run(x,lvl,env,['perf','stat','-x',',','-e','instructions:u','/usr/bin/time','-f','RSS %M'])
    return int(re.search(r'^(\d+),[^,]*,instructions',r.stderr,re.M)[1]),int(re.search(r'RSS (\d+)',r.stderr)[1]),k,r.returncode
for c in('corpus20','corpus'):
    E=[e for e in json.load(open(f'$BUILD/{c}/llvm$BUILD/compile_commands.json')) if e['file'].endswith('/lib/IR/Function.cpp')]; e=E[0]
    if 'arguments' not in e: e['arguments']=shlex.split(e['command'])
    for lvl in(19,22):
        off,on=[],[]
        for _ in range(3):
            for m in(0,1,1,0): i,s,k,rc=cost(e,lvl,{} if m else {'KILN_STARTUP_SUMMARY':'0'}); (on if m else off).append((i,s)); line=k or globals().get('line')
        opt=[cost(e,lvl,{'KILN_STARTUP_SUMMARY':'0'},['-fkiln-static-init-facts'])[:2] for _ in range(4)]
        md=lambda v,j:sorted(x[j] for x in v)[len(v)//2]
        print(c,e['file'],'level',lvl,'rc',rc,line,f'\n  instructions off {md(off,0)/1e9:.3f}G on {100*(md(on,0)/md(off,0)-1):+.2f} % option {100*(md(opt,0)/md(off,0)-1):+.2f} %; peak off {md(off,1)/1024:.1f} MiB on {100*(md(on,1)/md(off,1)-1):+.2f} % option {100*(md(opt,1)/md(off,1)-1):+.2f} %\n  off {off}\n  on {on}\n  opt {opt}',flush=True)
