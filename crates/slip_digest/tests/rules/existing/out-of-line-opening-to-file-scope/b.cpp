int helper() { return 10; }
namespace acme { int x() { return 0; } }
namespace acme {
  int helper() { return 20; }
  struct C { int f(); };
}
int acme::C::f() { return helper(); }
