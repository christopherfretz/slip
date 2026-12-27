import sys,os,subprocess,json,shutil,pathlib
from concurrent.futures import ThreadPoolExecutor
sys.path[:0]=['$BUILD/619-scratch/res']; import importlib; P=importlib.import_module(sys.argv[1]).P
W=pathlib.Path('$BUILD/619-scratch/probe3/sv-'+sys.argv[1]); K='$BUILD/target/619t/kilnpp/release/kiln++'
CC=('clang++-19','g++-13','g++-14')
def sh(c,d,t=60):
    p=subprocess.run(['nice','-n','10','timeout',str(t),*c],cwd=d,capture_output=True,text=True,errors='replace'); return p.returncode,p.stdout,p.stderr
def one(j):
    n,(dep,pre)=j; d=W/n.replace('/','_'); shutil.rmtree(d,ignore_errors=True); d.mkdir(parents=True); (d/'d.h').write_text(dep); r=dict(name=n,val={},rec={})
    for v,t in(('b',pre),('a',pre.replace('legacy','acme'))):
        (d/f'{v}.cpp').write_text('#include "d.h"\n'+t)
        for s in('20','23'):
            for c in CC:
                x=sh([c,'-std=c++'+s,'-w',f'{v}.cpp','-o','x'],d)
                r['val'].setdefault(c+'/'+s,[]).append(sh(['./x'],d)[0] if not x[0] else 'NB '+next((l.split('error: ')[-1] for l in x[2].splitlines() if 'error' in l),'')[:90])
            for l in('19','22'):
                x=sh([K,'-std=c++'+s,'-fclang-compat='+l,'-w','-fsyntax-only','-fkiln-written-ref-keys','-fkiln-dump-written-refs',f'{v}.cpp'],d)
                r['rec'][v+s+'/'+l]=[y.replace('legacy','acme') for y in x[1].splitlines() if 'key=sat:' in y or 'spec=K<int>' in y or 'key=class:K' in y] if not x[0] else ['NB '+x[2][:200]]
    shutil.rmtree(d); return r
with ThreadPoolExecutor(6) as ex, open('$BUILD/619-scratch/probe3/'+sys.argv[1]+'.jsonl','w') as f:
    for r in ex.map(one,P.items()): f.write(json.dumps(r)+'\n'); f.flush()
print('SV DONE',len(P))
