namespace legacy { int g() { return 1; } }
namespace acme {
  namespace { int helper() { return 2; } }
  int z() { return 3; }
}
int u() { return legacy::g() + acme::helper() + acme::z(); }
