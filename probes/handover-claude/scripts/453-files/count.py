# how many names of external linkage a real unit's object has (lower bound of the record: OnUse names not used are absent)
import json,shlex,subprocess as sp,os,re,statistics as st
from concurrent.futures import ThreadPoolExecutor
db=[c for c in json.load(open('$BUILD/corpus/llvm$BUILD/compile_commands.json')) if re.search(r'/llvm/lib/(Support|IR|Analysis)/[^/]*\.cpp$',c['file'])]
db=db[::max(1,len(db)//24)][:24]
def one(ic):
  i,c=ic; a=c.get('arguments') or shlex.split(c['command']); k=a.index('-o'); o=f'$BUILD/453/count/{i}.o'; a[k+1]=o
  a=[x for x in a if not x.startswith('-O') and x!='-g']; a[0]='clang++-19'
  r=sp.run(a+['-w'],cwd=c['directory'],capture_output=True,text=True)
  if r.returncode: return (c['file'],None,r.stderr[:150])
  n={l.split()[-1] for l in sp.run(['nm','--defined-only','--extern-only',o],capture_output=True,text=True).stdout.splitlines() if l}
  return (c['file'],n,'')
with ThreadPoolExecutor(6) as ex: R=list(ex.map(one,enumerate(db)))
ok=[r for r in R if r[1] is not None]; print('units',len(R),'compiled',len(ok)); 
for r in R:
  if r[1] is None: print('FAILED',r[0].split('/llvm/')[-1],r[2])
s=[len(r[1]) for r in ok]
if s: print('names per unit: min',min(s),'median',st.median(s),'max',max(s),'sum',sum(s),'distinct',len(set().union(*[r[1] for r in ok])),'with N4llvm',len({n for r in ok for n in r[1] if '4llvm' in n}))
