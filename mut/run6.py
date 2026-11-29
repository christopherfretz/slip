import subprocess, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from muts3 import M as M3
from muts4 import M as M4
from muts5 import M as M5
from muts6 import M as M6
M = M3 + M4 + M5 + M6
W='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186d'
only=sys.argv[1:]
for entry in M:
    name, f, reps, extra = entry[:4]
    more = entry[4] if len(entry) > 4 else []
    if only and not any(name.startswith(o) for o in only): continue
    edits=[(f,reps)]+list(more)
    ok=True; staged={}
    for ff, rr in edits:
        path=os.path.join(W,ff); s=staged.get(ff) or open(path).read()
        for old,new in rr:
            if s.count(old)!=1: print(f"{name}: SKIP pattern count={s.count(old)} in {ff} for {old[:70]!r}", flush=True); ok=False; break
            s=s.replace(old,new)
        if not ok: break
        staged[ff]=s
    if not ok: continue
    for ff,s in staged.items(): open(os.path.join(W,ff),'w').write(s)
    tests=' '.join(['--lib','--test claims']+[f'--test {t}' for t in extra])
    try:
        cmd=f"cd {W} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1; export SLIP_TEST_ROOT=/build/slip-helper/zz-186d; cargo test --no-fail-fast -p slip_digest {tests} 2>&1"
        r=subprocess.run(['bash','-c',cmd],capture_output=True,text=True,timeout=2400); out=r.stdout
    finally:
        import time
        for attempt in range(10):
            for ff in staged: subprocess.run(['git','-C',W,'checkout','--',ff])
            if subprocess.run(['git','-C',W,'diff','--quiet']).returncode == 0: break
            time.sleep(3)
        else:
            print('RESTORE FAILED', flush=True); sys.exit(1)
    failed=[l.split()[1] for l in out.splitlines() if l.startswith('test ') and l.endswith('FAILED')]
    comp='error[' in out or 'could not compile' in out
    print(f"{name}: {'COMPILE ERROR' if comp else ('KILLED by '+', '.join(failed) if failed else ('NONZERO '+str(r.returncode) if r.returncode else 'SURVIVED'))}", flush=True)
    if comp: print(out[-2500:], flush=True)
print("ALLDONE", flush=True)
