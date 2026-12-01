namespace legacy { int g() { return 1; } }
namespace other { int q() { return 4; } }
namespace acme { int z() { return 3; } namespace sub { int y() { return 2; } } }
int u() { return legacy::g() + other::q() + acme::z() + acme::sub::y(); }
