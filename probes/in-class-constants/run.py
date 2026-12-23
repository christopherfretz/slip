import os,subprocess,re,json
from concurrent.futures import ThreadPoolExecutor
from forms import A
D=os.path.dirname(os.path.abspath(__file__)); os.makedirs(D+'/x',exist_ok=True); CC=['g++-13','g++-14','clang++-19']
READ='int rd();\nint a=rd();\nint rd(){ return int(*&%s::m); }\nint main(){ return a*10+int(%s::m); }\n'
src={}
for n,p,t,i,fl in A:
    assert n not in src and '\t' not in p+i; q=i.replace('sizeof(T)','sizeof(int)').replace('alignof(T)','alignof(int)').replace('N<T>','N<int>').replace('vt<T>','vt<int>').replace('(T,int)','(int,int)').replace('T()','int()')
    src[n]={'template':f'{p}template<class T> struct X{{ static const {t} m={i}; }};\ntemplate<class T> const {t} X<T>::m;\n'+READ%('X<int>','X<int>'),
            'nodef':f'{p}template<class T> struct X{{ static const {t} m={i}; }};\nint main(){{ return 30+int(X<int>::m); }}\n',
            'plain':f'{p}struct X{{ static const {t} m={q}; }};\nconst {t} X::m;\n'+READ%('X','X'),
            'outside':f'{p}template<class T> struct X{{ static const {t} m; }};\ntemplate<class T> const {t} X<T>::m={i};\n'+READ%('X<int>','X<int>')}
    for k,x in src[n].items(): open(f'{D}/src/{n}.{k}.cpp','w').write(x)
def one(j):
    n,k,cc,s,o=j; exe=f'{D}/x/{n}-{k}-{cc}-{s}{o}'
    c=subprocess.run(['nice','-n','10',cc,'-std=c++'+s,'-w',o,'-o',exe,f'{D}/src/{n}.{k}.cpp'],capture_output=True,text=True)
    if c.returncode: return 'link-error' if 'undefined reference' in c.stderr or 'multiple definition' in c.stderr else 'rejected',(re.findall(r'error: (.*)',c.stderr) or [c.stderr[-200:]])[0]
    try: r=subprocess.run([exe],timeout=20).returncode
    except subprocess.TimeoutExpired: r=-99
    g='guard' in subprocess.run(['nm','-C',exe],capture_output=True,text=True).stdout; os.remove(exe)
    a,m=divmod(r,10)
    return ('folded' if m>0 and (a==m or k=='nodef') else 'started' if m>0 and a==0 else f'exit{r}'),f'exit {r}'+(' guard' if g else '')
jobs=[(n,k,cc,s,o) for n in src for k in('template','nodef','plain','outside') for cc in CC for s in('17','20','23') for o in(('-O0','-O2') if k=='template' else ('-O0',))]
with ThreadPoolExecutor(6) as ex: R=list(zip(jobs,ex.map(one,jobs)))
F={n:(fl,t,i,p) for n,p,t,i,fl in A}
with open(D+'/results.tsv','w') as f:
    f.write('form\tcontext\tcompiler\tstandard\toptimization\tresult\tdetail\n')
    for j,r in R: f.write('\t'.join(j+(r[0],r[1].replace('\t',' ')))+'\n')
d={j:r[0] for j,r in R}
L={'folded':'F','started':'R','rejected':'E','link-error':'L'}
with open(D+'/table.tsv','w') as f:
    f.write('form\tfunction_call\tbuiltin_call\tfloating_point\trejected_shift\tother_undefined\tpast_a_limit\tinitializer\tfunction\t'+'\t'.join(f'{k}:{c}(17/20/23)' for k in('template','template-O2','nodef','plain','outside') for c in CC)+'\n')
    for n in src:
        fl,t,i,p=F[n]; row=[n]+['yes' if x in fl else 'no' for x in 'cbfsol']+[f'{t} m={i}',p.replace('\n',' ')]
        for k,o in(('template','-O0'),('template','-O2'),('nodef','-O0'),('plain','-O0'),('outside','-O0')):
            for c in CC: row.append(''.join(L.get(d[n,k,c,s,o],'?'+d[n,k,c,s,o]) for s in('17','20','23')))
        f.write('\t'.join(row)+'\n')
