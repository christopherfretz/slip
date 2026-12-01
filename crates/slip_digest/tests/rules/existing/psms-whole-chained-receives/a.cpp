namespace old { int f() { return 1; } }
namespace mid_ns { int g() { return 2; } namespace sub { int q() { return 4; } } }
namespace acme { int z() { return 3; } namespace sub { int y() { return 5; } } }
int u() { return old::f() + mid_ns::g() + mid_ns::sub::q() + acme::z() + acme::sub::y(); }
