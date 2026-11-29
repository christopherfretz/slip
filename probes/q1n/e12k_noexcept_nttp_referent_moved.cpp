namespace lib { struct X {};
#ifdef B
int make(X) noexcept;
#endif
}
template <class T> char make(T);
lib::X x;
template <int N> struct W { static constexpr bool v = true; };
template <class T> void g(T) noexcept(W<sizeof(make(x))>::v);
namespace lib { int make(X) noexcept; }
bool u = noexcept(g(1));
template <class T> void g(T) noexcept(W<sizeof(make(x))>::v) {}
