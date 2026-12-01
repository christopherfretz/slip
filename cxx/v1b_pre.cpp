namespace legacy { namespace detail { template <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); } }
  using detail::operator&;
  enum F : unsigned { fx = 1, fy = 3 };
  template <class T> constexpr T bits(T a, T b) { return a & b; }
  struct K { int v; }; }
int main() { return (legacy::bits(1u, 3u) == 1u ? 0 : 1) + int(unsigned(legacy::fx & legacy::fy)) - 1 + legacy::K{}.v; }
