namespace acme { int x() { return 0; } }
namespace legacy {
  namespace detail {
    struct C { int f(); };
    int C::f() { return 1; }
  }
}
