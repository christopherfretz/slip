namespace acme { int g() { return 1; } namespace sub { int y() { return 2; } } }
namespace modern { int z() { return 3; } namespace sub { inline namespace v1 { int q() { return 4; } } } }
int u() { return acme::g() + modern::z() + acme::sub::y() + modern::sub::q(); }
