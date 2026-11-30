int helper() { return 10; }
namespace acme { int x() { return 0; } }
namespace legacy {
  int helper() { return 20; }
  struct C { int f(); };
  int C::f() { return helper(); }
}
