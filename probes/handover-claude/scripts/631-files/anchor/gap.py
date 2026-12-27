import sys; sys.argv=['x']; from anc import H,run; import pathlib
from concurrent.futures import ThreadPoolExecutor
r=lambda e,u:'inline int w%d(){ return %s; }\n'%(u,e)
R=r('vt<1>',1); M='int main(){printf("%%d %%d %%d\\n",a,b,vt<1>);}'.replace('%%','%'); T={}
def cr(k,v): T['cross_'+k]=('int b=next();\n'+R+v+'\n'+'int c=next();\n'+M,'int b=next();\n'+v+'\n'+R+'int c=next();\n'+M)
cr('constinit','constinit int a=5;' ); cr('constexpr_fn','constexpr int five(){return 5;} int a=five();'); cr('literal','int a=5;'); cr('constexpr','constexpr int a=5;'); cr('uninit','int a;')
cr('literal_dtor','struct Dd{ int v; constexpr Dd(int x):v(x){} ~Dd(){ next(); } operator int()const{return v;} }; Dd a_(5); int& a=a_.v;')
cr('ctor_static','struct Cc{ int v; constexpr Cc(int x):v(x){} }; Cc a_(5); int& a=a_.v;')
cr('constinit_ref','int k0=0; constinit int& a=k0;'); cr('dynamic','int a=next();'); cr('extern_decl','extern int a; '); cr('thread_local','thread_local int a=next();'); cr('inline_dyn','inline int a=next();'); cr('unused_const','const int a=5;')
cr('reads','int a=vt<1>*0+5;')
for k in ('extern_decl',): T[k and 'cross_'+k]=tuple(x+'\nint a=7;' for x in T['cross_'+k])
R2=r('vt<2>',2); M2='int main(){printf("%d %d %d %d\\n",a,b,vt<1>,vt<2>);}'
T['swap_refs']=('int a=next();\n'+R+R2+'int b=next();\n'+M2,'int a=next();\n'+R2+R+'int b=next();\n'+M2)
T['swap_reads']=('int a=next();\nint b=vt<1>*0+vt<2>*0;\n'+M2,'int a=next();\nint b=vt<2>*0+vt<1>*0;\n'+M2)
def go(n):
    o=[]
    for s,src in zip(('pre','post'),T[n]):
        d=pathlib.Path('g')/f'{n}-{s}'; d.mkdir(parents=True,exist_ok=True); (d/'base.h').write_text(H); (d/'m.cpp').write_text('#include "base.h"\n'+src); o.append(run(d))
    return n,o
with ThreadPoolExecutor(4) as x:
    for n,(p,q) in x.map(go,T): print(f'{n:20}',' | '.join(f"{c[:3]}: "+' ; '.join(f"{p[c,s][:60]} -> {q[c,s][:60]}{' *' if p[c,s]!=q[c,s] else ''}" for s in('17','20','23')) for c in('clang++-19','g++-14')))
