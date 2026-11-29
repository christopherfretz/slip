namespace std {
template <class T> struct tuple_size;
template <unsigned long I, class T> struct tuple_element;
}
namespace lib {
struct P { int a; long b; };
template <unsigned long I> constexpr auto get(const P& p) { if constexpr (I == 0) return p.a; else return p.b; }
#ifdef B
template <unsigned long I> constexpr auto get(P&& p) { if constexpr (I == 0) return 100; else return 200L; }
#endif
}
template <> struct std::tuple_size<lib::P> { static constexpr unsigned long value = 2; };
template <> struct std::tuple_element<0, lib::P> { using type = int; };
template <> struct std::tuple_element<1, lib::P> { using type = long; };
constexpr lib::P make(int i) { return lib::P{i, 2}; }
template <class T> struct C {
  static constexpr int f(T t, int i) { auto [v, w] = make(i); return v + sizeof(t); }
};
#ifdef PROOF
#ifdef B
static_assert(C<int>::f(1, 1) == 104);
#else
static_assert(C<int>::f(1, 1) == 5);
#endif
#endif
int u = C<int>::f(1, 1);
