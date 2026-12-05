namespace mid_ns { int f() { return 1; } }
namespace acme { int g() { return 2; } namespace sub { int q() { return 4; } int y() { return 5; } } }
namespace modern { int z() { return 3; } }
int u() { return mid_ns::f() + acme::g() + acme::sub::q() + modern::z() + acme::sub::y(); }
