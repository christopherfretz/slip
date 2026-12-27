namespace llvm::msys { namespace newdtor { struct E { }; template<class T> char f(const T&, long); template<class T> char f(const T&, unsigned); } }
struct Z { int k = 0; ~Z() { } };
struct M { int v; template<class U = llvm::msys::newdtor::E, class V = decltype(f(U{}, 0))> M() : v(7) { } template<class... A> M(A...) : v(50) { } M(const M&) = default; };
inline int u0() { M m; return m.v; }
namespace llvm::msys { namespace newdtor { template<class T> char f(const T&, int); } }
inline int u4() { M m; return m.v; }
namespace llvm::sys { namespace newdtor { char f(msys::newdtor::E&&, long); inline int other() { return 1; } } }
int u1() { struct L { M m; Z z; L() = default; ~L() = default; }; L *l = new L; return l->m.v; }
int main() { return u1(); }
