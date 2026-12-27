import random,subprocess,pathlib,sys,collections
from concurrent.futures import ThreadPoolExecutor
W=pathlib.Path('$BUILD/631-scratch/anc/w'); W.mkdir(exist_ok=True)
H='''#pragma once
extern "C" int printf(const char*,...); inline int n=0; inline int next(){return ++n;}
template<class T> struct D{using type=T;}; template<bool,class T=int> struct eif{}; template<class T> struct eif<true,T>{using type=T;};
struct Any{ template<class T> Any(T){} };
template<int I> struct K { static const int m; }; template<int I> const int K<I>::m = next();
template<int I> struct M { static int m; }; template<int I> int M<I>::m = next();
template<int I> struct N { static inline int m = next(); };
template<int I> int vt = next();
template<int I> struct Dt { int v; Dt():v(next()){} ~Dt(){} }; template<int I> struct R { static Dt<I> d; }; template<int I> Dt<I> R<I>::d;
template<int I,class T> typename eif<(K<sizeof(D<T>)*0+I>::m,sizeof(T)>99)>::type hit(T); template<int I> int hit(Any);
'''
E2={'K':'K<%d>::m','M':'M<%d>::m','N':'N<%d>::m','V':'vt<%d>','R':'R<%d>::d.v'}
def ref(rng,k,i,u,form=None):
    e=E2[k]%i
    fs=['int f%d(){return %s;}'%(u,e),'inline int g%d(){return %s;}'%(u,e),'struct S%d{ int h(){return %s;} };'%(u,e),'namespace q{ int f%d(){return %s;} }'%(u,e),'extern "C" { static int s%d(){return %s;} }'%(u,e)]
    if k=='K': fs+=['static_assert(sizeof(hit<%d>(1))==4);'%i,'struct T%d{ static_assert(sizeof(hit<%d>(1))==4); };'%(u,i),'using U%d=decltype(hit<%d>(1));'%(u,i),'int j%d(decltype(hit<%d>(1)));'%(u,i),'enum { e%d=sizeof(hit<%d>(1)) };'%(u,i),'namespace q{ namespace r{ static_assert(sizeof(hit<%d>(1))==4); } }'%i]
    return rng.choice(fs)
def filler(rng,u): return rng.choice(['static_assert(true);','using F%d=int;'%u,'int fd%d();'%u,'inline int fw%d(){return next();}'%u,'struct FS%d{int q;};'%u,'namespace q{ using ::next; }','namespace z%d{ int y(); }'%u,'extern int ex%d;'%u,'template<class T> struct TT%d{ static int t; };'%u,'typedef long L%d;'%u])
def ordv(j,k): return {'int':'int o%d=next();','static':'static int o%d=next();','ns':'namespace o{ int o%d=next(); } using o::o%d;','smem':'struct Z%d{ static int z; }; int Z%d::z=next(); static int& o%d=Z%d::z;','inl':'struct Z%d{ static inline int z=next(); }; static int& o%d=Z%d::z;'}[k].replace('%d',str(j))
def make(rng,sig):
    ov,refs=sig; out=[]; u=[0]
    def U(): u[0]+=1; return u[0]
    seen=[]
    for g in range(len(ov)+1):
        here=[r for r in refs if r[0]==g]
        for r in here:
            for _ in range(rng.randint(0,2)): out.append(filler(rng,U()))
            out.append(ref(rng,r[1],r[2],U())); seen.append(r)
            if rng.random()<.4: x=rng.choice(seen); out.append(ref(rng,x[1],x[2],U()))
        for _ in range(rng.randint(0,1)): out.append(filler(rng,U()))
        if g<len(ov): out.append(ordv(g,ov[g]))
    names=['o%d'%j for j in range(len(ov))]+[E2[k]%i for _,k,i in refs]
    main='int main(){printf("'+' '.join('%d' for _ in names)+'\\n",'+','.join(names)+');}'
    # shared-header form: cut the text into up to three headers
    cut=sorted(rng.sample(range(len(out)+1),min(2,len(out))) ) if rng.random()<.5 else []
    return out,main,cut
def write(d,p):
    out,main,cut=p; d.mkdir(parents=True,exist_ok=True); (d/'base.h').write_text(H)
    parts=[]; a=0
    for c in cut+[len(out)]: parts.append(out[a:c]); a=c
    m='#include "base.h"\n'
    for i,x in enumerate(parts[:-1]): (d/f'h{i}.h').write_text('#pragma once\n#include "base.h"\n'+'\n'.join(x)+'\n'); m+=f'#include "h{i}.h"\n'
    (d/'m.cpp').write_text(m+'\n'.join(parts[-1])+'\n'+main+'\n')
def run(d):
    o={}
    for cc in('clang++-19','g++-14'):
        for s in('17','20','23'):
            r=subprocess.run([cc,'-w','-std=c++'+s,str(d/'m.cpp'),'-o',str(d/'x')],capture_output=True,text=True)
            o[cc,s]=subprocess.run([str(d/'x')],capture_output=True,text=True).stdout.strip() if r.returncode==0 else 'ERR '+[l for l in r.stderr.splitlines() if 'error' in l][0][:160]
    return o
def sig(rng):
    ov=[rng.choice(['int','static','ns','smem','inl']) for _ in range(rng.randint(1,3))]; n=rng.randint(1,4)
    refs=[(g,rng.choice('KMNVR'),i) for i,g in enumerate(sorted(rng.randint(0,len(ov)) for _ in range(n)))]
    return ov,refs
def one(seed):
    rng=random.Random(seed); s=sig(rng); r=[]
    for v in range(3):
        d=W/f'{seed}-{v}'; write(d,make(rng,s)); r.append(run(d))
    return seed,s,r
if __name__=='__main__':
    a,b=int(sys.argv[1]),int(sys.argv[2]); c=collections.Counter()
    with ThreadPoolExecutor(4) as x:
        for seed,s,r in x.map(one,range(a,b)):
            err=any(v.startswith('ERR') for q in r for v in q.values())
            if err: c['err']+=1; print('ERR',seed,s,[v for q in r for v in q.values() if v.startswith('ERR')][:1])
            for k in r[0]:
                c[k,'same' if r[0][k]==r[1][k]==r[2][k] else 'DIFF']+=1
                if not r[0][k]==r[1][k]==r[2][k]: print('DIFF',seed,k,s,[q[k] for q in r],flush=True)
    print(dict(c))
