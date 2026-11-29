
namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> struct W { T a{}; bool c = (a == a); };
W<lib::A> w1;
template <class T> bool lam(T a) { return [&] { return a == a; }(); }
bool l1 = lam(lib::A{});
auto g = [](auto x) { return x == x; };
bool g1 = g(lib::A{});
template <class T> struct V { static inline bool b = T{} == T{}; };
bool v1 = V<lib::A>::b;
template <class T> bool vt = T{} == T{};
bool vt1 = vt<lib::A>;
template <class T> bool d(T a, bool b = T{} == T{}) { return b; }
bool d1 = d(lib::A{});
template <class T> struct O { template <class U> bool m(T t, U u) { return t == u; } };
bool o1 = O<lib::A>{}.m(lib::A{}, lib::A{});
template <class T> bool lc(T t) { struct L { static bool k(T a) { return a == a; } }; return L::k(t); }
bool lc1 = lc(lib::A{});
template <class T> bool rw(T a, T b) { return a != b; }
bool rw1 = rw(lib::A{}, lib::A{});
template <class T> bool ei(T a) { return a == a; }
template bool ei<lib::A>(lib::A);
template <class T> bool en(T a) { return a == a; }
bool en1 = en(lib::e1);
template <class T> struct CI { bool c; CI(T a) : c(a == a) {} };
CI<lib::A> ci1{lib::A{}};
