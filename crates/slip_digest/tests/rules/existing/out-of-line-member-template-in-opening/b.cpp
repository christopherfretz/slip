namespace acme { int x() { return 0; } }
namespace acme {
  struct C { template <class U> int m(U u); };
  template <class U> int C::m(U u) { return static_cast<int>(u) + 1; }
}
int use_m() { acme::C c; return c.m(1); }
