import itertools
T='''struct Tag{ friend constexpr int flag(Tag); };
template<int I> struct Inj{ int v=I; friend constexpr int flag(Tag){return 1;} };
'''
WR=dict(direct=('','Inj<I>{}.v'),call=('template<int I> constexpr int mk(){ return Inj<I>{}.v; }\n','mk<I>()'),size=('','int(sizeof(Inj<I>))'),member=('template<int I> struct Out{ struct In{ int v=I; friend constexpr int flag(Tag){return 1;} }; };\n','typename Out<I>::In{}.v'),base=('template<int I> struct Der:Inj<I>{};\n','int(sizeof(Der<I>))'))
VAR=dict(V=('template<int I> inline %s vt=%s;\n','vt<1>'),N=('template<int I> struct N{ static inline %s m=%s; };\n','N<1>::m'),O=('template<int I> struct N{ static %s m; };\ntemplate<int I> %s N<I>::m=%s;\n','N<1>::m'))
SH=dict(defarg='int w(int x=%s);\n',nsdmi='struct S{ int h=%s; };\n',memdefarg='struct S{ int w(int x=%s); };\n',tdefarg='template<class U> int w(U,int x=%s);\n',tnsdmi='template<class U> struct S{ int h=%s; };\n',
 tmem='template<class U> struct S{ int w(int x=%s); };\n',lam='inline void w(){ auto l=[](int x=%s){}; (void)l; }\n',genlam='inline void w(){ auto l=[](auto,int x=%s){}; (void)l; }\n',local='inline void w(){ struct S{ int h=%s; }; }\n',nested='struct S{ struct R{ int h=%s; }; int k(int x=%s); };\n',arg='int w(int x=[](int y=%s){return 1;}());\n')
T+='''template<int> struct K{};
template<class X,class=K<1>> struct Def{ static constexpr int v=0; };
template<class X> struct Def<X,K<flag(X{})>>{ static constexpr int v=1; };
'''
RD='int k=Def<Tag>::v;\n'
OLD='extern int late; inline int look(){return late;} int early=look(); int late=flag(Tag{});\n'
E='int main(){ return 7+43*k; }'
L='namespace legacy{ struct E{int v;}; }\n'; P={}
def add(n,dep,pre,post): P[n]=(dep,L+pre,L.replace('legacy','acme')+post)
def prog(kn,vn,sn,wn):
    d,e=WR[wn]; v,x=VAR[vn]; t=(kn,e) if v.count('%s')==2 else (kn,kn,e); s=SH[sn].replace('%s',x)
    end=E; return T+d+v%t,s,end
for (k,kn),vn,sn in itertools.product((('plain','int'),('const','const int')),VAR,SH):
    D,s,end=prog(kn,vn,sn,'direct'); add(f'iu_{k}_{vn}_{sn}',D,s+RD+end,RD+s+end)
for (k,kn),wn in itertools.product((('plain','int'),('const','const int')),list(WR)[1:]):
    D,s,end=prog(kn,'V','defarg',wn); add(f'iu_{k}_V_defarg_{wn}',D,s+RD+end,RD+s+end)
# right: the naming moves across a function only; and no declaration of the friend elsewhere
D,s,end=prog('int','V','defarg','direct'); F='inline int f0(){ return 0; }\n'
add('iu_right_gap',D,RD+s+F+end,RD+F+s+end)
H='template<int I> struct Inj{ int v=I; friend constexpr int flag(const Inj&){return 1;} };\ntemplate<int I> inline int vt=Inj<I>{}.v;\n'
a='extern int late; inline int look(){return late;} int early=look(); int late=flag(Inj<1>{});\n'; m='int main(){ return early==1?7:50; }'
add('iu_right_hidden',H,s+a+m,a+s+m)
