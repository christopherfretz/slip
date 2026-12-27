"""kind 6, C++17, the attempts made equal: two uses in one unit whose conditions come out differently (f grows between them), exchanged in the post-image."""
P={}
H='''namespace e { struct E { }; }
template<bool C> struct en { }; template<> struct en<true> { using t = int; };
struct M { int v; template<class U = e::E, typename en<sizeof(f(U{}, 0)) == 1>::t = 0> M() : v(7) { } template<class U = e::E, typename en<sizeof(f(U{}, 0)) != 1>::t = 0> M() : v(50) { } M(const M&) = default; };
namespace e { template<class T> char f(const T&, ...); }
'''
F2='namespace e { template<class T> int f(const T&, long); }\n'; F3='namespace e { char f(const E&, int); }\n'
def k(n,cls,wrap='int %s() { struct L { %s }; L l; return l.m.v; }\n'):
    u1,u2=wrap%('u1',cls),wrap%('u2',cls)
    P[n]=dict(pre=H+u1+F2+u2+F3+'int g() { return u1(); }\nint main() { return g(); }\n',post=H+F2+u1+F3+u2+'int g() { return u1(); }\nint main() { return g(); }\n',std='c++17')
k('expl_local','M m; L() = default;'); k('impl_local','M m;'); k('written_local','M m; L() { }')
P['expl_ns']=dict(pre=H+'struct L1 { M m; L1() = default; }; int u1() { L1 l; return l.m.v; }\n'+F2+'struct L2 { M m; L2() = default; }; int u2() { L2 l; return l.m.v; }\n'+F3+'int g() { return u1(); }\nint main() { return g(); }\n',
 post=H+F2+'struct L1 { M m; L1() = default; }; int u1() { L1 l; return l.m.v; }\n'+F3+'struct L2 { M m; L2() = default; }; int u2() { L2 l; return l.m.v; }\nint g() { return u1(); }\nint main() { return g(); }\n',std='c++17')

# the same with the condition in a constant, so that the chosen specialisation's written names do not depend on where it was formed
_o=H
H2='''namespace e { struct E { }; }
template<bool C> struct en { }; template<> struct en<true> { using t = int; };
struct M { int v; template<class U = e::E, class V = typename en<sizeof(f(U{}, 0)) == 1>::t, V = 0> M() : v(7) { } template<class U = e::E, class V = typename en<sizeof(f(U{}, 0)) != 1>::t, V = 0, int = 0> M() : v(50) { } M(const M&) = default; };
namespace e { template<class T> char f(const T&, ...); }
'''
for n in list(P): c=P[n]; P[n+'_b']={**c,'pre':c['pre'].replace(_o,H2),'post':c['post'].replace(_o,H2)}

# the two users exchange places: the same attempts are made, with the same outcomes and the same f; only WHICH user made which differs
def x(n,cls,wrap='int %s() { struct L { %s }; L l; return l.m.v; }\n',h=H,mk=None):
    u=mk or (lambda f:wrap%(f,cls)); m='int g() { return u1(); }\nint main() { return g(); }\n'
    P['x_'+n]=dict(pre=h+u('u1')+F2+u('u2')+m,post=h+u('u2')+F2+u('u1')+m,rule='',std='c++17')
x('expl_local','M m; L() = default;'); x('impl_local','M m;'); x('written_local','M m; L() { }')
x('expl_lambda','M m; L() = default;','int %s() { return [] { struct L { %s }; L l; return l.m.v; }(); }\n')
x('expl_local_base','L() = default;','int %s() { struct L : M { %s }; L l; return l.v; }\n')
x('expl_ns','',mk=lambda f:'struct L%s { M m; L%s() = default; };\nint %s() { L%s l; return l.m.v; }\n'%(f,f,f,f))
x('written_use','',mk=lambda f:'int %s() { M m; return m.v; }\n'%f)
HC=H.replace('M(const M&) = default; };','M(int x) : v(x) { } M(const M&) = default; template<class U, typename en<sizeof(f(e::E{}, 0, (U*)0)) == 1>::t = 0> M(U&) : v(7) { } template<class U, typename en<sizeof(f(e::E{}, 0, (U*)0)) != 1>::t = 0> M(U&) : v(50) { } template<class U, typename en<sizeof(f(e::E{}, 0, (U*)0)) == 1>::t = 0> M& operator=(U&) { v = 7; return *this; } template<class U, typename en<sizeof(f(e::E{}, 0, (U*)0)) != 1>::t = 0> M& operator=(U&) { v = 50; return *this; } };')+'namespace e { template<class T> char f(const T&, ...); }\n'
_F2=F2; F2=F2+'namespace e { template<class T> int f(const T&, long, void*); }\n'
x('copy_expl_local','M m; L() : m(1) { } L(L&) = default;','int %s() { struct L { %s }; L l; L c(l); return c.m.v; }\n',h=HC)
x('assign_expl_local','M m; L() : m(1) { } L& operator=(L&) = default;','int %s() { struct L { %s }; L l, c; c = l; return c.m.v; }\n',h=HC)
