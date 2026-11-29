namespace acme { inline namespace v1 { int x() { return 0; } } }
namespace legacy {
  inline namespace v1 {
    struct C { int f(); };
    int C::f() { return 1; }
  }
}
