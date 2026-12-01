namespace acme { namespace detail { template <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); } }
  using detail::operator&; }
namespace legacy { enum F : unsigned { fx = 1, fy = 3 };
  template <class T> constexpr T both(T a, T b) { return a & b; } }
namespace acme { struct K { int v; }; }
int pick(legacy::F) { return 0; } int pick(unsigned) { return 1; }
int main() { return legacy::both(1u, 3u) == 1u ? pick(legacy::both(legacy::fx, legacy::fy)) + acme::K{}.v : 2; }
