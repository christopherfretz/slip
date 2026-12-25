namespace z { void g(); }
namespace o { struct any { any(...); }; void f(const any &, ...); }
namespace n {
struct Q { friend void o::f(const o::any &, ...); };
void f(Q);
template <class T> void t(T x) { f(x); }
}
void h() { n::t(n::Q()); }
