namespace acme { int x() { return 0; } }
namespace acme {
  namespace detail { int f(); }
  int detail::f() { return 1; }
}
