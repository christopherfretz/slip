"""sweep.py <label> <slip-probe> <rows,comma> [headers|all]: count of the guard's hits (PROBE784) per header; rows as hd.py (22-13-20 = g++ 13 word, libstdc++ 13, C++20). env J"""
import sys,os,json,subprocess,shutil
src=open('$BUILD/774r/hd.py').read().split("label,S,row,hs=")[0]; exec(src)
from concurrent.futures import ThreadPoolExecutor
label,S,rows=sys.argv[1:4]; hs=ALL if len(sys.argv)<5 or sys.argv[4]=='all' else sys.argv[4].split(',')
O=f'$BUILD/784r/sw/{label}'; os.makedirs(O,exist_ok=True)
def one(a):
    row,h=a; d=f'{O}/{row}-{h}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/s')
    open(d+'/s/a.cpp','w').write(f'#include <{h}>\nint main() {{ return 0; }}\n')
    json.dump([dict(directory=d,file=d+'/s/a.cpp',arguments=argv(row)+['-c',d+'/s/a.cpp'])],open(d+'/c.json','w'))
    p=subprocess.run([*argv(row,False),'-fsyntax-only',d+'/s/a.cpp'],cwd=d,capture_output=True,text=True)
    if p.returncode: shutil.rmtree(d); return row,h,'does not compile',0,{},''
    e=dict(env,PROBE784=d+'/probe',PROBE784_TAG='x')
    p=subprocess.run(['nice','-n','10',S,'parse','-j','1','--db','c.json','--store',d+'/v','--owned',d+'/s'],cwd=d,env=e,capture_output=True,text=True,errors='replace')
    try: L=open(d+'/probe').read().strip().split('\n')
    except Exception: L=[]
    t=L[-1].split('\t') if L else ['','0','0','?']
    shutil.rmtree(d)
    return row,h,'ok' if p.returncode==0 and L else 'ERR '+(p.stderr or p.stdout)[-200:],int(t[2]),t[3],len(L)
work=[(r,h) for r in rows.split(',') for h in hs]
tot={}
with ThreadPoolExecutor(int(os.environ.get('J','4'))) as ex, open(f'{O}/all.jsonl','a') as f:
    for x in ex.map(one,work):
        f.write(json.dumps(x)+'\n'); f.flush(); t=tot.setdefault(x[0],{}); k=x[2] if x[2]!='ok' else str(x[4]); t.setdefault(k,[]).append(x[1])
for r in tot:
    for k,v in tot[r].items(): print(r,len(v),k[:160],'' if k=='{}' else ' '.join(v))
