namespace legacy { int g() { return 1; } }
namespace acme { int z() { return 3; } namespace sub { int y() { return 2; } inline namespace v1 { int q() { return 4; } } } }
int u() { return legacy::g() + acme::z() + acme::sub::y() + acme::sub::q(); }
