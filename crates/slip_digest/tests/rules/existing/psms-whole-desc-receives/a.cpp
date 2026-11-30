namespace legacy { int g() { return 1; } namespace mid { namespace sub { int q() { return 4; } } } }
namespace acme { int k() { return 5; } namespace mid { int x() { return 8; } namespace sub { int y() { return 2; } } } }
int u() { return legacy::g() + legacy::mid::sub::q() + acme::k() + acme::mid::x() + acme::mid::sub::y(); }
