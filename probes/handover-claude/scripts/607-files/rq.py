"""question 2: C++17, the gained overload chosen in a unit that is INDETERMINATE for another reason in both images: the only row is `indeterminate`."""
from r16 import F,G,R3
P={}; R=('llvm::sys','llvm::msys')
def one(n,src,pol=None,rule=R,std='c++17',**k): P[n]=(rule,{'m.cpp':src+'int main() { return g(); }\n','STD':std,**({'POLICY':pol} if pol else {}),**k})
C='f(llvm::msys::E{})'
one('vla',F+'int g() { int n = 1; int a[n]; a[0] = 0; return a[0] + %s; }\n'%C)
one('vla_param',F+'inline int k(int n, int a[n]) { return a[0] + %s; }\nint g() { int z[1] = {0}; return k(1, z); }\n'%C)
one('noexcept_out','namespace llvm { namespace msys { struct E { int v; }; template<class T> inline int f(const T&) { return 7; } } namespace sys { inline int f(const msys::E&) { return 50; } } }\nstruct L { int v = %s; L(); };\ninline L::L() = default;\nint g() { return L{}.v; }\n'%C)
one('ctor_out',F+'struct M { int v; M() : v(f(llvm::msys::E{})) { } };\nstruct L { M m; L(); };\ninline L::L() = default;\nint g() { return L{}.m.v; }\n')
one('local_def_in_tmpl',F+'template<class T> int h() { struct L { int v = f(T{}); L() = default; }; return L{}.v; }\nint g() { return h<llvm::msys::E>(); }\n')
one('local_dmi_in_tmpl',F+'template<class T> int h() { struct L { int v = f(T{}); }; return L{}.v; }\nint g() { return h<llvm::msys::E>(); }\n')
one('local_dtor',F+'template<class T> int h() { int r = 0; { struct L { int& r; ~L() { r = f(T{}); } } l{r}; } return r; }\nint g() { return h<llvm::msys::E>(); }\n')
