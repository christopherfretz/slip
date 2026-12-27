# usage: mut.py <src tree> <copy> [names...] : each mutant: replace, build+run, restore. Private fifos only (MAKEFLAGS unset for tests).
import subprocess,sys,os,shutil,re
src,dst=sys.argv[1:3]; want=sys.argv[3:]
J='crates/slip_exec/src/jobserver.rs'; S='crates/slip_exec/src/signals.rs'; X='xtask/src/main.rs'; T='xtask/src/transform.rs'
exec(open('$BUILD/601-scratch/mutants.py').read())
subprocess.run(['rsync','-a','--delete','--exclude','/kiln','--exclude','/.git','--exclude','/target',src+'/',dst+'/'],check=True)
if not os.path.islink(dst+'/kiln'): os.symlink(src+'/kiln',dst+'/kiln')
env=dict(os.environ,CARGO_TARGET_DIR='$BUILD/target/601/mut')
def go(cmd):
    b=subprocess.run(['cargo','test','--no-run',*cmd[0]],cwd=dst,env=env,capture_output=True,text=True)
    if b.returncode: return 'BUILD '+'\n'.join(l for l in b.stderr.splitlines() if l.startswith('error'))[:600]
    exe=[l.split('(')[1].rstrip(')') for l in b.stderr.splitlines() if 'Executable' in l]
    e={k:v for k,v in env.items() if 'MAKEFLAGS' not in k}; e['RUST_TEST_THREADS']='6'
    out=''
    for x in exe:
        x=x if x.startswith('/') else dst+'/'+x
        r=subprocess.run([x,*cmd[1]],cwd=dst+'/'+cmd[2],env=e,capture_output=True,text=True,timeout=400)
        t=r.stdout+r.stderr
        out+='rc %d failed: %s\n'%(r.returncode,sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M))))
        out+=''.join('     '+l.strip()+'\n' for l in re.findall(r"^(?:assertion.*|.*left: .*|.*right: .*|.*hangs.*|.*timed out.*)$",t,re.M)[:8])
    return out
for name,(edits,cmd) in M.items():
    if want and name not in want: continue
    for f,a,b in edits:
        s=open(f'{src}/{f}').read() if name!='zz' else ''
    done=set()
    for f,a,b in edits:
        s=open(f'{dst}/{f}').read(); assert s.count(a)==1,(name,s.count(a),a); open(f'{dst}/{f}','w').write(s.replace(a,b)); done.add(f)
    try: print('##',name,'\n  ',go(cmd),flush=True)
    except subprocess.TimeoutExpired: print('##',name,'TIMEOUT',flush=True)
    for f in done: shutil.copy(f'{src}/{f}',f'{dst}/{f}'); os.utime(f'{dst}/{f}')
