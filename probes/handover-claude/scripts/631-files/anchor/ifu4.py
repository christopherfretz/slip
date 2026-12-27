H='''inline int n=0; inline int next(){return ++n;}
template<int I> struct N { static inline int m = next(); };
template<int I> inline int* vt = &N<I>::m;
template<int I> int* fp(){ return &N<I>::m; }
template<int I> constexpr int* cfp(){ return &N<I>::m; }
template<int I> inline int* wt = cfp<I>();
template<int I> inline int (*zt)() = +[]{ return N<I>::m; };
template<int I> inline int* const ct = &N<I>::m;
'''
L='namespace legacy{ struct E{int v;}; }\n'; P={}
M='int main(){ return N<1>::m*16+N<2>::m; }'
f='inline int f(){ return N<2>::m; }\n'
for k,x in(('vt','vt<1>'),('wt','wt<1>'),('ct','ct<1>'),('zt','zt<1>')):
    t='int (*%s)()' if k=='zt' else 'int* %s'
    D={'defarg':'int w(%s=%s);\n'%(t%'x',x),'nsdmi':'struct S{ %s=%s; };\n'%(t%'h',x),'none':''}
    h='inline auto h(){ return %s; }\n'%x
    for d,s in D.items(): P[f'cc_{k}_{d}']=(H,L+s+h+f+M,L.replace('legacy','acme')+s+f+h+M)
    A='int a=next();\n'; M2='int main(){ return a*16+N<1>::m; }'
    P[f'cc_{k}_cross']=(H,L+D['defarg']+A+M2,L.replace('legacy','acme')+A+D['defarg']+M2)
