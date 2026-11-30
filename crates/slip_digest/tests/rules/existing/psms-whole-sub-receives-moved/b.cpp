namespace acme { int g() { return 1; } namespace sub { int q() { return 4; } int y() { return 2; } } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::sub::q() + modern::z() + acme::sub::y(); }
