namespace legacy { int g() { return 1; } }
namespace acme {
  int z() { return 3; }
  namespace sub {
    int y() { return 2; }
    static int s() { return 4; }
    namespace deep { int d() { return 5; } }
  }
}
int u() { return legacy::g() + acme::z() + acme::sub::y() + acme::sub::s() + acme::sub::deep::d(); }
