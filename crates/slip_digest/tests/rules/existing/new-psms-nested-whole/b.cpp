namespace acme {
  int g() { return 1; }
  namespace sub {
    int y() { return 2; }
    static int s() { return 4; }
    namespace deep { int d() { return 5; } }
  }
}
namespace modern { int z() { return 3; } }
int u() { return acme::g() + modern::z() + acme::sub::y() + acme::sub::s() + acme::sub::deep::d(); }
