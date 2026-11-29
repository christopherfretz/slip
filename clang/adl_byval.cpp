struct B { int v; };
namespace n1 { struct D1 : B {}; }
bool operator==(B, B) { return true; }
#ifdef ADD_N1
namespace n1 { int operator==(const D1&, const D1&) { return 1; } }
#endif
template <class T> auto pe(T x) { return x == x; }
auto r1 = pe(n1::D1{});
n1::D1 d;
auto r2 = d == d;
template <class T, class U> constexpr bool same = false;
template <class T> constexpr bool same<T, T> = true;
#ifdef ADD_N1
static_assert(same<decltype(r1), int> && same<decltype(r2), int>);
#else
static_assert(same<decltype(r1), bool> && same<decltype(r2), bool>);
#endif
