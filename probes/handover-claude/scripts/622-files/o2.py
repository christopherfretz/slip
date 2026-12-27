"""o2.py <tag> [glob]: builds every published image of p622.py's runs at -O2 with g++-14 and clang++-19 and prints each that differs."""
import sys,json,os,subprocess,fnmatch,concurrent.futures as cf
S='$BUILD/622-scratch/'; tag=sys.argv[1]; g=sys.argv[2] if len(sys.argv)>2 else '*'
def val(src,tus,std,cc,out):
    exe=f'{out}/o2-{cc}'
    r=subprocess.run([cc,'-w','-O2','-std=c++'+std,'-I'+src,'-o',exe]+[src+'/'+t for t in tus],capture_output=True,text=True)
    if r.returncode: return 'NO'
    n=subprocess.run([exe]).returncode; os.unlink(exe); return n
def one(d):
    w=f"{S}p-{tag}/{d['case']}-{d['std']}-{d['mode']}"; tus=[f for f in os.listdir(w+'/src') if f.endswith('.cpp')]; os.makedirs(w+'/o2',exist_ok=True)
    return d,[[val(w+x,tus,d['std'],cc,w+'/o2') for x in ('/src','/img/src')] for cc in ('clang++-19','g++-14')]
L=[d for d in map(json.loads,open(S+tag+'.jsonl')) if d['after'] and fnmatch.fnmatch(d['case'],g)]
bad=0
with cf.ThreadPoolExecutor(5) as ex:
    for d,v in ex.map(one,L):
        if any(a!=b for a,b in v): bad+=1; print(d['case'],d['std'],d['mode'],'clang',*v[0],'g++14',*v[1],'O0',d['state'])
print(tag,'published',len(L),'differ at -O2',bad)
