namespace legacy { enum F : unsigned { fx = 1, fy = 2 }; namespace detail { constexpr F operator|(F, F) { return F(0); } }
  using detail::operator|; struct H { int v = int(unsigned(fx | fy)); }; static_assert(unsigned(fx | fy) == 0); struct K { int v; }; }
int main() { return legacy::H{}.v + legacy::K{}.v; }
