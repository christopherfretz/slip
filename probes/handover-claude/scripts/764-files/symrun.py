# symrun.py <run dir> <out> [jobs]: compiles every unit before and after with clang++-19 -O0 and keeps the nm lines
import json,os,shlex,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
R,O=sys.argv[1:3]; J=int(sys.argv[3]) if len(sys.argv)>3 else 4; CC=sys.argv[4] if len(sys.argv)>4 else 'clang++-19'
os.makedirs(O,exist_ok=True); db=json.load(open(R+'/compile_commands.json')) if os.path.exists(R+'/compile_commands.json') else json.load(open(sys.argv[5]))
def one(a):
    i,e=a; w=e.get('arguments') or shlex.split(e['command']); w=[CC]+w[1:]; o=[]; k=0
    while k<len(w):
        if w[k] in('-o','-MF','-MT','-MQ'): k+=2; continue
        if w[k] in('-c','-MD','-MMD') or w[k].startswith(('-O','-g')) or w[k].startswith('-W'): k+=1; continue
        o.append(w[k]); k+=1
    for t in('pre','post'):
        f=f'{O}/{i}.{t}'
        if os.path.exists(f): continue
        x=o+['-w','-O0','-c','-o',f+'.o']+(['-ivfsoverlay',R+'/vfs.json'] if t=='post' else [])
        r=subprocess.run(x,cwd=e['directory'],capture_output=True,text=True)
        if r.returncode: open(f+'.err','w').write(r.stderr); print('FAIL',i,t,e['file'],r.stderr[:200],flush=True); continue
        n=subprocess.run(['llvm-nm-19','-P',f+'.o'],capture_output=True,text=True).stdout
        open(f,'w').write(''.join(' '.join(l.split()[:2])+'\n' for l in n.splitlines())); os.remove(f+'.o')
with ThreadPoolExecutor(J) as p: list(p.map(one,enumerate(db)))
json.dump([e['file'] for e in db],open(O+'/files.json','w')); print('done',len(db))
