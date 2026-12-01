namespace acme { namespace detail { template <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); } }
  using detail::operator&;
  enum F : unsigned { fx = 1, fy = 3 }; }
namespace legacy { template <class T> constexpr T bits(T a, T b) { return a & b; } }
namespace acme { struct K { int v; }; }
int main() { return (legacy::bits(1u, 3u) == 1u ? 0 : 1) + int(unsigned(acme::fx & acme::fy)) - 1 + acme::K{}.v; }
