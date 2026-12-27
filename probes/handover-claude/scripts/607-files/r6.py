"""kind 6, C++17, runs: the moved function sys::f(const msys::E&, int) becomes visible by ADL and wins; a defaulted constructor of a class then selects another
constructor of its member M. u2 and u0 make both outcomes of the two conditions in both images, so the attempts diverge on both sides."""
P={}
def prog(u1,right=False,shield=True):
    M='''template<bool C> struct en { }; template<> struct en<true> { using t = int; };
struct M { int v; template<class U = llvm::msys::E, typename en<sizeof(f(U{}, 0)) == 1>::t = 0> M() : v(7) { } template<class U = llvm::msys::E, typename en<sizeof(f(U{}, 0)) != 1>::t = 0> M() : v(50) { } M(const M&) = default; };
'''
    s='namespace llvm::msys { struct E { }; template<class T> char f(const T&, ...); }\n'+M
    if shield: s+='inline int u2() { M m; return m.v; }\nnamespace llvm::msys { template<class T> int f(const T&, long); }\ninline int u0() { M m; return m.v; }\nnamespace llvm::msys { template<class T> char f(const T&, int); }\n'
    s+='namespace llvm::sys { %s f(const msys::E&, int); inline int other() { return 1; } }\n'%('char' if right else 'int')
    return (('llvm::sys','llvm::msys'),{'m.cpp':s+u1+'\nint g() { return u1(); }\nint main() { return g(); }\n','STD':'c++17'})
U={'expl_local':'int u1() { struct L { M m; L() = default; }; L l; return l.m.v; }',
 'expl_lambda':'int u1() { return [] { struct L { M m; L() = default; }; L l; return l.m.v; }(); }',
 'impl_local':'int u1() { struct L { M m; }; L l; return l.m.v; }',
 'expl_ns':'struct L { M m; L() = default; };\nint u1() { L l; return l.m.v; }',
 'written':'int u1() { M m; return m.v; }'}
for n,u in U.items(): P[n]=prog(u); P[n+'_right']=prog(u,True)
P['expl_local_bare']=prog(U['expl_local'],shield=False); P['expl_ns_bare']=prog(U['expl_ns'],shield=False)

# pure: the moved function makes the call AMBIGUOUS, so no new function is ever named; the outcomes ok and failed both exist in both images
def pure(u1,right=False):
    s='''namespace llvm::msys { struct E { }; template<class T> char f(const T&, long); template<class T> char f(const T&, unsigned); }
struct M { int v; template<class U = llvm::msys::E, class V = decltype(f(U{}, 0))> M() : v(7) { } template<class... A> M(A...) : v(50) { } M(const M&) = default; };
inline int u0() { M m; return m.v; }
namespace llvm::msys { template<class T> char f(const T&, int); }
inline int u4() { M m; return m.v; }
namespace llvm::sys { char f(msys::E&&, %s); inline int other() { return 1; } }
'''%('long, long' if right else 'long')
    return (('llvm::sys','llvm::msys'),{'m.cpp':s+u1+'\nint g() { return u1(); }\nint main() { return g(); }\n','STD':'c++17'})
for n,u in U.items(): P['pure_'+n]=pure(u); P['pure_'+n+'_right']=pure(u,True)
