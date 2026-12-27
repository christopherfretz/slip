# nmcheck.py <run dir> <out dir> <cdb>: compile lib/Support + lib/Demangle before and after (clang++-19, -O0) and compare the symbols
import json,sys,subprocess,os,shlex,collections
from concurrent.futures import ThreadPoolExecutor
R,O,C=sys.argv[1:4]; os.makedirs(O+'/old',exist_ok=True); os.makedirs(O+'/new',exist_ok=True)
js=[]
for e in json.load(open(C)):
  f=e['file']
  if '/llvm/lib/Support/' not in f and '/llvm/lib/Demangle/' not in f: continue
  a=shlex.split(e['command']); o=a.index('-o'); del a[o:o+2]; a=[x for x in a if x not in('-O3','-Wall','-Wextra')]
  for k,x in(('old',[]),('new',['-ivfsoverlay',R+'/vfs.json'])): js.append((e['directory'],a+['-O0','-w']+x+['-o',f"{O}/{k}/{f.split('/lib/')[1].replace('/','_')}.o"]))
def run(j):
  r=subprocess.run(['nice','-n','10']+j[1],cwd=j[0],capture_output=True,text=True); return (j[1][-1],r.returncode,r.stderr[:300])
with ThreadPoolExecutor(4) as p: rs=list(p.map(run,js))
print('compiled',len(rs),'failed',[r for r in rs if r[1]][:5],flush=True)
S={}
for k in('old','new'):
  D,U=set(),collections.defaultdict(set)
  for o in sorted(os.listdir(O+'/'+k)):
    for l in subprocess.run(['nm','-P',O+'/'+k+'/'+o],capture_output=True,text=True).stdout.splitlines():
      n,t=l.split()[:2]
      if t in'Uw': U[n].add(o)
      elif t.isupper() or t in 'uvw': D.add(n)
  S[k]=(D,{n:v for n,v in U.items() if n not in D})
dm=lambda L:subprocess.run(['c++filt'],input='\n'.join(L),capture_output=True,text=True).stdout.splitlines()
def named(L): L=sorted(L); return dict(zip(L,dm(L)))
o,n=(named(S[k][1]) for k in('old','new'))
print('defined',len(S['old'][0]),len(S['new'][0]),'unresolved',len(o),len(n))
nz=lambda s:s.replace('mason::','llvm::')
ov=set(map(nz,o.values()))
for m,s in n.items():
  if nz(s) not in ov: print('NEW UNRESOLVED',s[:220],sorted(S['new'][1][m])[:4])
# two symbols for one entity: definitions that are equal but for the namespace
by=collections.defaultdict(set)
for m,s in named(S['new'][0]).items(): by[nz(s)].add(s)
two=[v for v in by.values() if len(v)>1]; print('two symbols for one name:',len(two)); [print('  ',sorted(v)) for v in two[:20]]
