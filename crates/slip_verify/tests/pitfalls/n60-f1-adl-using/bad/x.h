namespace acme {
namespace detail {
template <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }
}
using detail::operator|;

} namespace legacy { 
enum F : unsigned { fx = 1, fy = 2 };
} namespace acme { 

struct K { int v; };
}
