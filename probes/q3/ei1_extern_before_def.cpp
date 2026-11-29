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
template <class T> int h(T t);
extern template int h<int>(int);
template <class T> int h(T t) { auto [v, w] = make(t); return v; }
int u = h(1);
