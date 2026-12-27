"""dependent.py <dependent binary> <compile_commands.json> <targets.toml> <target> <corpus root, holds src/ and build/> [-j n] [-o lines file] [-v]
Templates of owned code that no unit of the database instantiates, and how many of them hold an unqualified dependent call.
Units: every unit of the database whose file is owned by the target (pass the database of a run to get exactly its units)."""
import json,sys,os,shlex,subprocess,tomllib,collections,argparse
from concurrent.futures import ThreadPoolExecutor
A=argparse.ArgumentParser(); [A.add_argument(x) for x in('tool','db','targets','target','root')]; A.add_argument('-j',type=int,default=8); A.add_argument('-o'); A.add_argument('-v',action='store_true'); A.add_argument('-n','--namespace',default='llvm'); A=A.parse_args()
T=tomllib.load(open(A.targets,'rb'))[A.target]; R=os.path.realpath(A.root)
own=[f'{R}/{x}' for x in T['owned']+T.get('generated',[])]; ro=[f'{R}/{x}' for x in T.get('readonly',[])]
under=lambda f,l:any(f==x or f.startswith(x+'/') for x in l)
owned=lambda f:under(f,own) and not under(f,ro)
D=json.load(open(A.db)); U=[]
for e in D:
    f=os.path.realpath(os.path.join(e['directory'],e['file']))
    if f.endswith(('.cpp','.cc','.cxx')) and owned(f): U.append((f,e['directory'],e.get('arguments') or shlex.split(e['command'])))
E={k:v for k,v in os.environ.items() if k!='MAKEFLAGS'}
def run(u):
    a=[]; k=0; w=u[2]
    while k<len(w):
        if w[k] in('-o','-MF','-MT','-MQ'): k+=2; continue
        if w[k] not in('-MD','-MMD'): a.append(w[k])
        k+=1
    q=subprocess.run([A.tool,*a],cwd=u[1],capture_output=True,text=True,env=E); return u[0],q.stdout.splitlines(),q.stderr[-300:]
P={}; N={}; L={}; I=collections.defaultdict(set); bad=[]
with ThreadPoolExecutor(A.j) as x:
    for f,ls,err in x.map(run,U):
        if not ls or ls[-1]!='OK': bad.append((f,err)); continue
        for l in ls[:-1]:
            t=l.split('\t'); k=t[1]
            if t[0]=='I': I[k].add(f); L[k]=t[2]
            elif owned(t[1].rsplit(':',3)[0]): P[k]=(int(t[3]),int(t[4]),int(t[5]),t[6]); N[k]=t[2]
print(f'{A.target}: units {len(U)}, failed {len(bad)}, owned files with a template {len({k.rsplit(":",3)[0] for k in P})}')
for b in bad[:5]: print('  failed',b)
def table(label,ks):
    un=[k for k in ks if k not in I]; row=lambda s:(len(s),sum(P[k][0]>0 for k in s),sum(P[k][1]>0 for k in s),sum(P[k][2]>0 for k in s),sum(any(P[k][:3]) for k in s),sum(P[k][0] for k in s))
    print(f'{label}\n  {"":18}templates | with a named call | operator | range-for | any of the three | named calls in all')
    print('  all               '+' | '.join(map(str,row(ks)))); print('  never instantiated '+' | '.join(map(str,row(un)))); return un
inside=[k for k in P if N[k].startswith(A.namespace+'::')]; other=[k for k in P if not N[k].startswith(A.namespace+'::')]
un=table(f'in {A.namespace}::',inside); un+=table('elsewhere in owned files',other)
c=collections.Counter(n for k in un for n in P[k][3].split() if P[k][0] and not n.startswith(('operator','unary','range-for'))); print('named calls in templates never instantiated, by callee (templates):',c.most_common(40))
if A.o: open(A.o,'w').write(''.join('\t'.join((k.replace(R+'/',''),N[k],str(len(I.get(k,()))),*map(str,P[k])))+'\n' for k in sorted(P)))
if A.v:
    for k in sorted(un):
        if P[k][0]: print('  ',k.replace(R+'/',''),N[k],P[k][3])
lost=[k for k in I if k not in P and owned(k.rsplit(':',3)[0])]; lost=[(k,L[k]) for k in lost if '(anonymous class)' not in L[k]]; print('check: instantiated patterns that are not in the list (without lambdas in templates):',len(lost),lost[:8])
