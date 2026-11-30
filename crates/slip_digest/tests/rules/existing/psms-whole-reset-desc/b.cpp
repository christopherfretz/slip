namespace acme { int g() { return 1; } namespace mid { int x() { return 8; } namespace sub { int h() { return 6; } int y() { return 2; } } } }
namespace modern { int k() { return 5; } }
int u() { return acme::g() + acme::mid::sub::h() + modern::k() + acme::mid::x() + acme::mid::sub::y(); }
