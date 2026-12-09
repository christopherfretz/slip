namespace acme { inline int unrelated() { return 0; } }
namespace kit {
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class T, bool = is_empty<T>::value || sizeof(pick((T *)0)) == 1> struct H { int h; };
}
namespace acme::v2 {
struct X { int v; };
char pick(const void *);
int a1(X x) { kit::H<0, X> h{x.v}; return h.h; }
int a2(X x) { kit::H<0, X> h{x.v + 1}; return h.h; }
char pick(void *);
int b1(X x) { kit::H<1, X> h{x.v + 2}; return h.h; }
char pick(X *);
int b2(X x) { kit::H<1, X> h{x.v + 3}; return h.h; }
int c(X x) { kit::H<2, X> h{x.v + 4}; return h.h; }
}
int main() { acme::v2::X x{3}; return acme::v2::a1(x) + acme::v2::a2(x) + acme::v2::b1(x) + acme::v2::b2(x) + acme::v2::c(x); }
