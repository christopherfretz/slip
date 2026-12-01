namespace acme {
  int g() { return 1; }
  int y() { return 2; }
  static int s() { return 3; }
  namespace { int h() { return 4; } }
}
namespace modern { int z() { return 5; } }
int u() { return acme::g() + acme::y() + acme::s() + acme::h() + modern::z(); }
