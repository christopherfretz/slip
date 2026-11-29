import subprocess, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from muts2 import M
W='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186'
only=sys.argv[1:]
for name, f, reps in M:
    if only and not any(name.startswith(o) for o in only): continue
    path=os.path.join(W,f); s=open(path).read(); ok=True
    for old,new in reps:
        if s.count(old)!=1: print(f"{name}: SKIP pattern count={s.count(old)} for {old[:60]!r}", flush=True); ok=False; break
        s=s.replace(old,new)
    if not ok: continue
    open(path,'w').write(s)
    try:
        cmd=f"cd {W} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1; export SLIP_TEST_ROOT=/build/slip-helper/rev186b-test; cargo test -p slip_digest --lib --test claims 2>&1"
        r=subprocess.run(['bash','-c',cmd],capture_output=True,text=True,timeout=1800); out=r.stdout
    finally:
        subprocess.run(['git','-C',W,'checkout','--',f])
    failed=[l.split()[1] for l in out.splitlines() if l.startswith('test ') and l.endswith('FAILED')]
    comp='error[' in out or 'could not compile' in out
    killed137 = 'killed' in out and 'capped-run' in out
    print(f"{name}: {'COMPILE ERROR' if comp else ('KILLED by '+', '.join(failed) if failed else ('NONZERO '+str(r.returncode) if r.returncode else 'SURVIVED'))}{' [capped-run kill]' if killed137 else ''}", flush=True)
    if comp: print(out[-1500:], flush=True)
print("ALLDONE", flush=True)
