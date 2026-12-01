namespace legacy {
namespace detail {
template <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }
}
using detail::operator|;
enum F : unsigned { fx = 1, fy = 2 };
struct K { int v; };
}
