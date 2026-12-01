namespace acme { enum F : unsigned { fx = 1, fy = 2 }; namespace detail { constexpr F operator|(F, F) { return F(0); } }
  using detail::operator|; }
namespace legacy { struct H { int v = int(unsigned(acme::fx | acme::fy)); }; static_assert(unsigned(acme::fx | acme::fy) == 0); }
namespace acme { struct K { int v; }; }
int main() { return legacy::H{}.v + acme::K{}.v; }
