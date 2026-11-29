namespace acme { int x() { return 0; } }
namespace acme {
  namespace detail {
    struct C { int f(); };
  }
  int detail::C::f() { return 1; }
}
