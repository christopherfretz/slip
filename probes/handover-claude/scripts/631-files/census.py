import importlib,json,pathlib,subprocess,sys,shutil,os
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$BUILD/619-scratch'); M=sys.argv[1]; P=importlib.import_module(M).P; B=pathlib.Path('$BUILD/631-scratch/cen')/M; sl='$BUILD/target/631/release/slip'
def sh(a,cwd,env): p=subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,errors='replace',env=env,timeout=300); return p.stdout+p.stderr
def one(j):
    n,std=j; q=P[n]; dep,pre=q[:2]; post=q[2] if len(q)>2 else pre.replace('legacy','acme')
    w=B/f'{n}-{std}'; shutil.rmtree(w,ignore_errors=True)
    for d in('s','post','dep'): (w/d).mkdir(parents=True)
    (w/'dep/d.h').write_text(dep); inc='#include "d.h"\n'; (w/'s/m.cpp').write_text(inc+pre); (w/'post/m.cpp').write_text(inc+post)
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}])); (w/'reloc.txt').write_text('relocate legacy => :: acme\n')
    e=dict(os.environ,SLIP_E1_CENSUS=str(w/'census.jsonl')); o=sh([sl,'plan','-j','1','--db','cdb.json','--store','st'],w,e); plan=next((l.split()[1] for l in o.splitlines() if l.startswith('plan ')),'?')
    sh([sl,'parse','-j','1','--plan',plan,'--store','st'],w,e); img=['--root',w/'s','--post',w/'post']
    sh([sl,'declare','--plan',plan,'--store','st','--from','reloc.txt','--out','d.decl','--owned','s','--readonly','dep',*img],w,e)
    o=sh([sl,'verify','-j','1','--plan',plan,'--store','st',*img,'--declared','d.decl','--report','rep.json'],w,e)
    v=json.loads((w/'rep.json').read_text())['verdict'] if (w/'rep.json').exists() else o[-300:]
    c=[json.loads(l) for l in (w/'census.jsonl').read_text().splitlines()] if (w/'census.jsonl').exists() else None
    return n,std,v,c
with ThreadPoolExecutor(5) as x:
    for n,std,v,c in x.map(one,[(n,s) for n in P for s in('c++17','c++20','c++23')]):
        print(n,std,v,'NO CENSUS' if c is None else ' '.join((f"E1 pre {len(r['pre'])} post {len(r['post'])} changed {r['changed']} {r['pre']} {r['post']}" if r['row']=='e1' else f"derived {r['only_pre']}/{r['only_post']}") for r in c))
