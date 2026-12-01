namespace legacy { int g() { return 1; } }
namespace legacy2 { int h() { return 6; } }
namespace acme { int k() { return 5; } namespace mid { int x() { return 8; } namespace sub { int y() { return 2; } } } }
int u() { return legacy::g() + legacy2::h() + acme::k() + acme::mid::x() + acme::mid::sub::y(); }
