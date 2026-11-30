namespace acme { int g() { return 1; } namespace sub { int y() { return 2; } int q() { return 4; } } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::sub::q() + modern::z() + acme::sub::y(); }
