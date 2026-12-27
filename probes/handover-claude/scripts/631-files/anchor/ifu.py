import itertools
T='''struct Tag{ friend constexpr int flag(Tag); };
template<int I> struct Inj{ int v=I; friend constexpr int flag(Tag){return 1;} };
template<int> struct K{};
template<class X,class=K<1>> struct Def{ static constexpr int v=0; };
template<class X> struct Def<X,K<flag(X{})>>{ static constexpr int v=1; };
template<class X> int rd(){ return Def<X>::v; }
inline int obj=3;
'''
KIND=dict(constexpr=('constexpr int',''),const_=('const int',''),plain=('int',''),constinit_=('__constinit int',''),ref=('const int&',''),auto_=('auto',''))
V=lambda t:'template<int I> inline %s vt=Inj<I>{}.v;\n'%t
N=lambda t:'template<int I> struct N{ static inline %s m=Inj<I>{}.v; };\n'%t
O=lambda t:'template<int I> struct N{ static %s m; };\ntemplate<int I> %s N<I>::m=Inj<I>{}.v;\n'%(t,t)
SHAPE=dict(defarg='int w(int x=%s);\n',nsdmi='struct S{ int h=%s; };\n',memdefarg='struct S{ int w(int x=%s); };\n',tdefarg='template<class U> int w(U,int x=%s);\n',tnsdmi='template<class U> struct S{ int h=%s; };\n')
READ=dict(now=('int k=Def<Tag>::v;\n','k'),end=('int r(){ return rd<Tag>(); }\n','r()'))
L='namespace legacy{ struct E{int v;}; }\n'; P={}
def add(n,dep,a,b,m): P[n]=(dep,L+a+b+m,L.replace('legacy','acme')+b+a+m)
for (kn,(t,_)),(hn,h),(sn,s),(rn,(r,e)) in itertools.product(KIND.items(),(('V',V),('N',N),('O',O)),SHAPE.items(),READ.items()):
    if hn=='O' and kn in('constexpr','auto_'): continue
    if hn=='O' and sn not in('defarg','nsdmi'): continue
    if hn=='N' and kn=='auto_' : continue
    x='vt<1>' if hn=='V' else 'N<1>::m'
    if kn=='ref': t='const int&'
    add(f'ifu_{kn}_{hn}_{sn}_{rn}',T+h(t),s%x,r,'int main(){ return 7+43*%s; }'%e)
P={n:q for n,q in P.items() if 'constinit' not in n}
SHAPE2=dict(body='inline int w(){ return %s; }\n',defarg_used='int w(int x=%s){return 0;} int z=w();\n')
for kn in('constexpr','const_','plain'):
    for hn,h,x in(('V',V,'vt<1>'),('N',N,'N<1>::m')):
        for sn,s in SHAPE2.items():
            for rn,(r,e) in READ.items(): add(f'ifu_{kn}_{hn}_{sn}_{rn}',T+h(KIND[kn][0]),s%x,r,'int main(){ return 7+43*%s; }'%e)
