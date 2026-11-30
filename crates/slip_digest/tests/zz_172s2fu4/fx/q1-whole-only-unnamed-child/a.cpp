namespace legacy { int g() { return 1; } }
namespace acme { int z() { return 3; } namespace sub { namespace { int h() { return 2; } } } }
int u() { return legacy::g() + acme::z() + acme::sub::h(); }
