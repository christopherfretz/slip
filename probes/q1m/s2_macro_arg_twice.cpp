namespace lib { struct X {};
#ifdef B
int make(X);
#endif
}
template <class T> char make(T);
lib::X x;
template <int N> struct W { static constexpr bool v = (N == 4); };
template <int N> int ft() { return N; }
#define M(e) template <class T> requires (W<sizeof(e)>::v) int h(T); namespace lib { int make(X); } template int ft<sizeof(e)>();
M(make(x))
template <class T> char h(T);
#ifdef PROOF
#ifdef B
static_assert(sizeof(h(1)) == 4);
#else
static_assert(sizeof(h(1)) == 1);
#endif
#endif
int u = sizeof(h(1));
template <class T> requires (W<sizeof(make(x))>::v) int h(T) { return 0; }
