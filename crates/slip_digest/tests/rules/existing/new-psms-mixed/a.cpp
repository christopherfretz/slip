namespace legacy { int g() { return 1; } }
namespace acme {
  int y() { return 2; }
  static int s() { return 3; }
  namespace { int h() { return 4; } }
  int z() { return 5; }
}
int u() { return legacy::g() + acme::y() + acme::s() + acme::h() + acme::z(); }
