struct B { int v; bool operator==(B) const { return true; } };
namespace n1 { struct D1 : B {}; }
#ifdef ADD
namespace n1 { int operator==(const B&, const D1&) { return 1; } }
#define WANT int
#else
#define WANT bool
#endif
B b; n1::D1 d;
auto r1 = b == d;
template <class T> auto pe(B x, T y) { return x == y; }
auto r2 = pe(b, d);
template <class U, class V> constexpr bool same = false;
template <class U> constexpr bool same<U, U> = true;
static_assert(same<decltype(r1), WANT> && same<decltype(r2), WANT>);
