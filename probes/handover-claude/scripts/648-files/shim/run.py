#!/usr/bin/python3 -IS
"""run.py <bin> <test> <loc> <exe> args...: the clang image as asked, then the g++ images beside it; log one JSON line."""
import sys,os,subprocess,json,time
CFG=dict(l.split('=',1) for l in open('$BUILD/648-scratch/shim/cfg').read().split())
BIN,TEST,LOC,EXE=sys.argv[1:5]; A=sys.argv[5:]; R={}
def go(x):
    t=time.time()
    try: p=subprocess.run([x,*A],stdin=subprocess.DEVNULL,capture_output=True,timeout=60)
    except subprocess.TimeoutExpired: return dict(rc='timeout'),None
    return dict(rc=p.returncode,out=p.stdout.decode(errors='replace')[:400],err=p.stderr.decode(errors='replace')[:400],wall=round(time.time()-t,3)),p
R['clang'],p=go(EXE); K={}
for l in open(EXE+'.slipshim'):
    g,k=json.loads(l); K[g]=k
for g in K:
    if os.path.exists(EXE+'.'+g): R[g],_=go(EXE+'.'+g); R[g]['keep']=K[g]; R[g]['differs']=any(R[g].get(f)!=R['clang'].get(f) for f in('rc','out'))
with open(CFG['log'],'a') as f: f.write(json.dumps(dict(kind='run',bin=BIN,test=TEST,loc=LOC,exe=EXE,**R))+'\n')
sys.stdout.buffer.write(p.stdout); sys.stdout.flush(); sys.stderr.buffer.write(p.stderr); sys.stderr.flush()
if p.returncode<0:
    import signal; signal.signal(-p.returncode,signal.SIG_DFL) if -p.returncode not in(9,19) else None; os.kill(os.getpid(),-p.returncode)
sys.exit(p.returncode)
