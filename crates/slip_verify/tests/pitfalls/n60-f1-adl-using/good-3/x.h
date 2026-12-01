namespace acme {
namespace detail {
template <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }
}

} namespace legacy { 
using ::acme::detail::operator|;
enum F : unsigned { fx = 1, fy = 2 };
struct K { int v; };
} namespace acme { 

}
