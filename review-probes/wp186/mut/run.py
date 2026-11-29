import subprocess, sys, os
sys.path.insert(0, os.path.dirname(__file__))
from muts import M
W='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186'
only = sys.argv[1:] 
for name, f, old, new in M:
    if only and not any(name.startswith(o) for o in only): continue
    path=os.path.normpath(os.path.join(W,f))
    s=open(path).read()
    if s.count(old)!=1:
        print(f"{name}: SKIP pattern count={s.count(old)}", flush=True); continue
    open(path,'w').write(s.replace(old,new))
    tests = ['-p','slip_digest','--test','claims']
    cmd = f"cd {W} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1; cargo test {' '.join(tests)} 2>&1"
    r=subprocess.run(['bash','-c',cmd],capture_output=True,text=True,timeout=1500)
    out=r.stdout
    failed=[l.split()[1] for l in out.splitlines() if l.startswith('test ') and l.endswith('FAILED')]
    comp = 'error[' in out or 'could not compile' in out
    if 'R4' in name or 'R5' in name:
        cmd2 = f"cd {W} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1; cargo test -p slip_verify --test claims 2>&1"
        r2=subprocess.run(['bash','-c',cmd2],capture_output=True,text=True,timeout=1500)
        failed += ['verify:'+l.split()[1] for l in r2.stdout.splitlines() if l.startswith('test ') and l.endswith('FAILED')]
    subprocess.run(['git','-C',W,'checkout','--',os.path.relpath(path,W)])
    print(f"{name}: {'COMPILE ERROR' if comp else ('KILLED by '+', '.join(failed) if failed else 'SURVIVED')}", flush=True)
    if comp: print(out[-1500:])
