"""run.py <output.jsonl> <programs.jsonl...> [--only REGEX] : values and answers of `slip verify` for each program under each column.

SLIP      the slip binary built with both patches (needed)
COLUMNS   comma list of columns, default all; see COLUMN below for the switch of each
DBCC      compiler named in the command, default g++-13
GCC       gcc install directory for clang and for the front end, default /usr/lib/gcc/x86_64-linux-gnu/13
VALUES    comma list of compilers whose program is run, default g++-13,clang++-19
JOBS      programs at a time, default 8

Prints each answer that differs from the stored one, and a count per column."""
import collections as C,json,os,re,shutil,subprocess,sys,tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
COLUMN={'none':'0','outcome':'co','stop':'cos','later-text':'cosl','later':'cotl','later-and-or':'cotlm'}
E=os.environ; COLS=E.get('COLUMNS',','.join(COLUMN)).split(','); DBCC=E.get('DBCC','g++-13'); VAL=E.get('VALUES','g++-13,clang++-19').split(',')
GD='--gcc-install-dir='+E.get('GCC','/usr/lib/gcc/x86_64-linux-gnu/13')
def sh(c,cwd,env=None):
    p=subprocess.run(list(map(str,c)),cwd=cwd,capture_output=True,text=True,errors='replace',env=env); return p.returncode,p.stdout+p.stderr
def value(w,side,cc,std):
    x=w/f'{side}.{Path(cc).name}'; rc,_=sh([cc,*([GD] if 'clang' in cc else []),'-std='+std,'-w','-I',w/'dep',w/side/'m.cpp','-o',x],w)
    return None if rc else sh([x],w)[0]
def answer(w,col):
    env=dict(E,ZZ_MUT=COLUMN[col],SLIP_HARNESS='1'); S=E['SLIP']; st=['--store','st-'+col]
    q=re.search(r'^plan (\S+)',sh([S,'parse','-j','1','--db','cdb.json',*st,'--owned','before','--readonly','dep'],w,env)[1],re.M)
    if not q: return 'no plan'
    sh([S,'declare','-j','1','--plan',q[1],'--from','rule','--out',col+'.decl','--owned','before','--readonly','dep',*st,'--root','before','--post','after'],w,env)
    o=sh([S,'verify','-j','1','--plan',q[1],'--declared',col+'.decl','--root','before','--post','after',*st,'--report',col+'.json','--findings','1000'],w,env)
    try: x=json.loads((w/(col+'.json')).read_text())
    except OSError: return 'no report: '+o[1][-200:]
    if x['verdict']=='verified': return 'strict'
    by=x.get('verified_by_outcome'); by={q['observer'] for q in by} if isinstance(by,list) else set(); nv=x.get('not_verified') or []
    return 'by_outcome' if nv and all(q['observer'] in by for q in nv) else 'refused'
def one(j):
    p,std=j; w=Path(tempfile.mkdtemp())
    for d in('before','after','dep'): (w/d).mkdir()
    inc='#include "d.h"\n' if p['dep'] else ''
    (w/'dep/d.h').write_text(p['dep']); (w/'before/m.cpp').write_text(inc+p['before']); (w/'after/m.cpp').write_text(inc+p['after'])
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'before'),'file':'m.cpp','arguments':[DBCC,GD,'-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}]))
    (w/'rule').write_text('relocate legacy => :: acme\nenumerate\n')
    r=dict(set=p['set'],name=p['name'],std=std,values={c:[value(w,s,c,std) for s in('before','after')] for c in VAL if c},answers={c:answer(w,c) for c in COLS})
    r['stored']=p['answers'].get(std,{}); shutil.rmtree(w); return r
A=sys.argv[1:]; only='.'
if '--only' in A: i=A.index('--only'); only=A[i+1]; del A[i:i+2]
J=[(p,s) for f in A[1:] for l in open(f) for p in [json.loads(l)] if re.search(only,p['name']) for s in p['values']]
T=C.defaultdict(C.Counter); diff=0
with ThreadPoolExecutor(int(E.get('JOBS','8'))) as ex,open(A[0],'w') as out:
    for r in ex.map(one,J):
        out.write(json.dumps(r)+'\n'); wrong=any(a!=b for a,b in r['values'].values())
        for c,a in r['answers'].items():
            T[c]['wrong' if wrong else 'right',a]+=1
            if r['stored'].get(c,a)!=a: diff+=1; print('differs from the stored answer:',r['set'],r['name'],r['std'],c,r['stored'][c],'->',a)
print(len(J),'runs,',diff,'answers differ from the stored ones')
for c in COLS: print(f'{c:13}',', '.join(f'{k[0]} {k[1]} {n}' for k,n in sorted(T[c].items())))
