"""kind 16 (and what ordinary mode's gate does with a finding in a derived unit only): a call found by argument-dependent lookup, C++17.
Gained: `sys` moves into `msys`, where the argument's class already lives, and a better overload enters the associated namespace."""
P={}; R=('llvm::sys','llvm::msys')
def one(n,src,pol=None,rule=R,std='c++17',**k): P[n]=(rule,{'m.cpp':src+'int main() { return g(); }\n','STD':std,**({'POLICY':pol} if pol else {}),**k})
def G(a,b): return 'namespace llvm { namespace msys { struct E { int v; }; %s } namespace sys { %s } }\n'%(a,b)
F=G('template<class T> inline int f(const T&) { return 7; }','inline int f(const msys::E&) { return 50; }')
one('f_plain',F+'int g() { return f(llvm::msys::E{}); }\n')
one('f_tmpl',F+'template<class T> int h(T x) { return f(x); }\nint g() { return h(llvm::msys::E{}); }\n')
one('f_tmpl_method',F+'template<class T> struct O { T x; int h() { return f(x); } };\nint g() { return O<llvm::msys::E>{}.h(); }\n')
one('f_glambda',F+'int g() { return [](auto x) { return f(x); }(llvm::msys::E{}); }\n')
one('f_tmpl_dmi',F+'template<class T> struct O { T x; int v = f(x); };\nint g() { return O<llvm::msys::E>{}.v; }\n')
one('f_tmpl_defarg',F+'template<class T> int h(T x, int v = f(T{})) { return v; }\nint g() { return h(llvm::msys::E{}); }\n')
one('f_tmpl_var',F+'template<class T> int vv = f(T{});\nint g() { return vv<llvm::msys::E>; }\n')
one('f_tmpl_static',F+'template<class T> struct O { static int v; }; template<class T> int O<T>::v = f(T{});\nint g() { return O<llvm::msys::E>::v; }\n')
one('f_tmpl_decltype',G('template<class T> inline char f(const T&) { return 0; }','inline int f(const msys::E&) { return 0; }')+'template<class T> int h(T x) { return sizeof(decltype(f(x))) == 1 ? 7 : 50; }\nint g() { return h(llvm::msys::E{}); }\n')
one('f_tmpl_expl_inst',F+'template<class T> int h(T x) { return f(x); }\ntemplate int h(llvm::msys::E);\nint g() { return h(llvm::msys::E{}); }\n')
O=G('template<class T> inline bool operator==(const T&, const T&) { return true; }','inline bool operator==(const msys::E&, const msys::E&) { return false; }')
one('op_tmpl',O+'template<class T> int h(T x) { return x == x ? 7 : 50; }\nint g() { return h(llvm::msys::E{}); }\n')
BE='struct R { };\ninline int q[1] = {%d};\n'
R3='namespace llvm { namespace msys { struct R { }; inline int q7[1] = {7}; template<class T> inline int* begin(T&) { return q7; } template<class T> inline int* end(T&) { return q7 + 1; } } namespace sys { inline int q5[1] = {50}; inline int* begin(msys::R&) { return q5; } inline int* end(msys::R&) { return q5 + 1; } } }\n'
one('range_plain',R3+'int g() { llvm::msys::R r; for (int i : r) return i; return 0; }\n')
one('range_tmpl',R3+'template<class T> int h(T r) { for (int i : r) return i; return 0; }\nint g() { return h(llvm::msys::R{}); }\n')
one('range_glambda',R3+'int g() { return [](auto r) { for (int i : r) return i; return 0; }(llvm::msys::R{}); }\n')
