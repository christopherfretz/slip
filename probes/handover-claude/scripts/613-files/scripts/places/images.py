D='namespace z { inline int q(){return 0;} }\nnamespace llvm { constexpr int f(){return 7;} }\nnamespace other { constexpr int f(){return 50;} }\ntemplate<int N> struct I { static constexpr int v = N; };\n'
B='{ using namespace @; return 7; }'
F={
 'plain':'int g() { using namespace @; return 7; }',
 'bound':'int g() { char a[([] '+B+'())]; return sizeof a; }',
 'bound_ns':'char a[([] '+B+'())]; int g() { return sizeof a; }',
 'alignas_':'int g() { alignas([] { using namespace @; return 8; }()) int a = 7; return a; }',
 'case_':'int g() { switch (7) { case [] '+B+'(): return 7; } return 0; }',
 'enum_':'enum E { e = [] '+B+'() }; int g() { return e; }',
 'local_enum':'int g() { enum E { e = [] '+B+'() }; return e; }',
 'bitfield':'struct S { int b : [] '+B+'(); }; int g() { return sizeof(S) + 3; }',
 'sassert':'static_assert([] '+B+'() == 7); int g() { return 7; }',
 'local_sassert':'int g() { static_assert([] '+B+'() == 7); return 7; }',
 'noexcept_':'int g() noexcept([] '+B+'() == 7) { return 7; }',
 'targ':'int g() { return I<[] '+B+'()>::v; }',
 'cast':'int g() { return sizeof(char[([] '+B+'())]); }',
 'decltype_':'int g() { decltype([] '+B+'()) x = 7; return x; }',
 'sizeof_':'int g() { return sizeof([] '+B+'()) + 3; }',
 'constvar':'int g() { constexpr int c = [] '+B+'(); return c; }',
}
P={}
for k,t in F.items():
    pre=D+t.replace('@','llvm')+'\nint main(){return g();}\n'; post=pre.replace('using namespace llvm','using namespace other').replace('namespace z','namespace zz')
    P['x_'+k]=('relocate z => :: zz',pre,post,('UsingDirectiveDecl',))
USE={}
P={}
def add(k,pre,post): P[k]=('relocate z => :: zz','namespace z { inline int q(){return 0;} }\n'+D2+pre+'\nint main(){return g();}\n','namespace zz { inline int q(){return 0;} }\n'+D2+post+'\nint main(){return g();}\n',('UsingDirectiveDecl',))
D2='namespace llvm { constexpr int f(){return 7;} }\nnamespace other { constexpr int f(){return 7;} }\n'
T={'samevalue_plain':'int g() { char a[N::f()]; return sizeof a; }',
 'samevalue_lambda':'int g() { char a[([] { return N::f(); }())]; return sizeof a; }',
 'samevalue_dir':'int g() { char a[([] { using namespace N; return f(); }())]; return sizeof a; }',
 'udecl':'int g() { char a[([] { using N::f; return 7; }())]; return sizeof a; }',
 'alias':'int g() { char a[([] { namespace A = N; return 7; }())]; return sizeof a; }',
 'new_':'int g() { delete[] new char[([] { using namespace N; return 7; }())]; return 7; }',
 'pattern':'template<class T> int t(T) { char a[([] { using namespace N; return 7; }())]; return sizeof a; } int g() { return t(1); }',
 'param':'int h(char (&a)[([] { using namespace N; return 7; }())]) { return sizeof a; } int g() { char a[7]; return h(a); }'}
for k,t in T.items(): add(k,t.replace('N::','llvm::').replace('namespace N','namespace llvm').replace('= N;','= llvm;'),t.replace('N::','other::').replace('namespace N','namespace other').replace('= N;','= other;'))
P={}
STD='c++20'
T2={
 # sizeof of something found through the directive, bound deduced
 'sizeof_ref':('namespace N { struct T { char c[SZ]; }; }','int g() { char a[([] { using namespace N; return sizeof(T); }())] = {}; auto (&r)[7] = a; return sizeof r; }',7,7),
 'sizeof_deduced':('namespace N { struct T { char c[SZ]; }; }','template<int M> int h(char (&)[M]) { return M; } int g() { char a[([] { using namespace N; return sizeof(T); }())] = {}; return h(a); }',7,7),
 'sizeof_deduced_diff':('namespace N { struct T { char c[SZ]; }; }','template<int M> int h(char (&)[M]) { return M; } int g() { char a[([] { using namespace N; return sizeof(T); }())] = {}; return h(a); }',7,50),
 'overload_deduced':('namespace N { constexpr int k(long) { return SZ; } }','constexpr int k(...) { return 1; } template<int M> int h(char (&)[M]) { return M; } int g() { char a[([] { using namespace N; return k(1); }())] = {}; auto (&r)[7] = a; return h(r); }',7,7),
 'targ_array':('namespace N { constexpr int k(int) { return SZ; } }','template<class T> struct Z; template<int M> struct Z<char[M]> { static constexpr int v = M; }; int g() { return Z<char[([] { using namespace N; return k(1); }())]>::v; }',7,7),
 'targ_array_unused':('namespace N { constexpr int k(int) { return SZ; } }','template<class T> struct Z; template<int M> struct Z<char[M]> { static constexpr int v = M; }; int g() { return Z<char[([] { using namespace N; return 7; }())]>::v; }',7,7),
 'loser':('namespace N { constexpr int k(LS) { return 50; } }','constexpr int k(int) { return 7; } int g() { char a[([] { using namespace N; return k(1); }())]; return sizeof a; }','long','char'),
 # clang++-19 gives 7 and 7, g++-14 gives 7 and 50
 'gcc_differs':('struct X { explicit constexpr X() {} }; struct Y {}; struct U {}; namespace N { constexpr int k(PT, int) { return 9; } }','constexpr int k(Y, int) { return 7; } int g() { char a[([](auto x) { using namespace N; if constexpr (requires { k({}, x); }) return 7; else return 50; }(0))]; return sizeof a; }','U*, U','X'),
}
for k,(d,t,a,b) in T2.items():
    q=lambda n,v: d.replace('N {',n+' {').replace('SZ',str(v)).replace('LS',str(v)).replace('PT',str(v))
    def cm(n,v): return q(n,v)
    parts=[x for x in d.split('namespace N')]
    com=parts[0]; ns='namespace N'+parts[1]
    f=lambda s,n: s.replace('namespace N',f'namespace {n}')
    r=lambda s,v: s.replace('SZ',str(v)).replace('LS',str(v)).replace('PT, int',('int, U' if v!='X' else 'X, int'))
    base=com+'\n'+f(r(ns,a),'llvm')+'\n'+f(r(ns,b),'other')+'\n'
    mk=lambda n,z: 'namespace %s { inline int q(){return 0;} }\n'%z+base+f(t,n)+'\nint main(){return g();}\n'
    P[k]=('relocate z => :: zz',mk('llvm','z'),mk('other','zz'),('UsingDirectiveDecl',))
