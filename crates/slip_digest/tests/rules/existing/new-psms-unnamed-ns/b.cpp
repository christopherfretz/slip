namespace acme {
  int g() { return 1; }
  namespace { int helper() { return 2; } }
}
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::helper() + modern::z(); }
