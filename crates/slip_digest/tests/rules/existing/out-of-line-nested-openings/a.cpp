namespace acme { namespace detail { int x() { return 0; } } }
namespace legacy {
  namespace detail {
    struct C { int f(); int g(); };
    int C::f() { return 1; }
  }
  int detail::C::g() { return 2; }
}
